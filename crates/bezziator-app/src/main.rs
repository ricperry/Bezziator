// SPDX-License-Identifier: GPL-3.0-or-later
//! Native GTK adapter; Session owns all source geometry, drawing and history.
mod accessibility;
mod compatibility;
mod file_io;
mod files;
mod frame_timing;
mod pointer_capture;
mod quadratics;
mod reference;
mod responsive;
mod shell;
mod theme;
mod view;
use bezziator_core::*;
use bezziator_session::{
    ConnectionAction, DrawingMethod, DrawingPhase, ExtrusionKind, HandleUtility, NodeModeRecovery,
    PartitionAction, PathEdit, PatternTarget, RefinementKind, SelectionCommand, Session,
    UtilityAxis, UtilityKind, UtilityReference, UtilitySettings, VisibilityCommand,
    editing::{
        self, AnchorMoveConstraint, Axis, EditSettings, Falloff, HandleMoveConstraint, Motion,
        Numeric, NumericFields, Pivot,
    },
};
use bezziator_svg::{SVG_NS, SvgDocument};
use gtk::{cairo, gdk, gio, glib, prelude::*};
use sha2::{Digest, Sha256};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    path::PathBuf,
    rc::Rc,
};
#[derive(Clone, Copy, Debug, PartialEq)]
enum Tool {
    Select,
    Pen,
}
#[derive(Clone, Copy, Debug)]
enum Kind {
    Move,
    Offset,
    Reshape,
    Rotate,
    Scale,
}
#[derive(Clone, Copy, Debug)]
struct MoveBasis {
    origin: (f64, f64),
    base: (f64, f64),
    linear: [f64; 4],
    precision: f64,
}
#[derive(Clone, Debug)]
struct Modal {
    kind: Kind,
    start: (f64, f64),
    numeric: NumericFields,
    handle_constraint: HandleMoveConstraint,
    anchor_constraint: AnchorMoveConstraint,
    axis: Option<char>,
    drag: bool,
    invalid: bool,
    last: (f64, f64),
    rebase_pointer: bool,
    raw: (f64, f64),
    move_basis: Option<MoveBasis>,
    angle: f64,
    /// Scale factor, or the signed distance baseline for Offset.
    factor: f64,
}
impl Modal {
    /// Accumulate logical displacement within a constant linear-map/precision epoch.
    /// Absolute origins/pan never enter vector subtraction; an exact closed pointer
    /// path therefore returns exactly to its captured document delta.
    fn move_delta(
        &mut self,
        point: (f64, f64),
        linear: [f64; 4],
        precision: f64,
    ) -> Result<(f64, f64)> {
        let mut basis = self.move_basis.unwrap_or(MoveBasis {
            origin: self.last,
            base: self.raw,
            linear,
            precision,
        });
        if basis.linear != linear || basis.precision != precision {
            basis = MoveBasis {
                origin: self.last,
                base: self.raw,
                linear,
                precision,
            };
        }
        let dx = (point.0 - basis.origin.0) * precision;
        let dy = (point.1 - basis.origin.1) * precision;
        let raw = (
            basis.base.0 + linear[0] * dx + linear[2] * dy,
            basis.base.1 + linear[1] * dx + linear[3] * dy,
        );
        finite(&[raw.0, raw.1])?;
        self.move_basis = Some(basis);
        Ok(raw)
    }
    fn rebase_move(&mut self, point: (f64, f64)) {
        if let Some(basis) = self.move_basis.as_mut() {
            basis.origin = point;
            basis.base = self.raw;
        }
    }
    /// Returning from Settings has no current canvas pointer origin yet.
    fn rebase_pointer(&mut self, point: (f64, f64)) -> bool {
        if !self.rebase_pointer {
            return false;
        }
        self.rebase_pointer = false;
        self.start = point;
        self.last = point;
        self.raw = (0., 0.);
        self.move_basis = None;
        self.angle = 0.;
        if !matches!(self.kind, Kind::Offset) {
            self.factor = 1.;
        }
        true
    }
}
#[derive(Clone, Copy, Debug)]
struct Press {
    point: (f64, f64),
    reshape: Option<(Ref, f64)>,
}
struct Model {
    frame_timing: Option<frame_timing::Probe>,
    session: Session,
    tool: Tool,
    view: view::Viewport,
    frame_return: Option<(bezziator_session::Revision, view::Viewport)>,
    modal: Option<Modal>,
    pending_move: Option<(gdk::ModifierType, u64)>,
    pointer: (f64, f64),
    pointer_motion: pointer_capture::Motion,
    pointer_epoch: u64,
    pointer_modifiers: gdk::ModifierType,
    press: Option<Press>,
    pan: Option<(f64, f64, f64, f64)>,
    box_start: Option<(f64, f64)>,
    box_select: bool,
    box_add: bool,
    pen_drag: bool,
    drawing_method: DrawingMethod,
    primitive_size: f64,
    drawing_command_ui: bool,
    status: String,
    pivot: u32,
    cursor: Point<Document>,
    snap: bool,
    proportional: bool,
    connected: bool,
    radius: f64,
    slide_tolerance: f64,
    delete_tolerance: f64,
    subdivision_count: usize,
    simplify_tolerance: f64,
    arc_tolerance: f64,
    offset_distance: f64,
    offset_tolerance: f64,
    offset_cleanup: bool,
    utility_reference: UtilityReference,
    utility_strength: f64,
    pattern_target: u32,
    pattern_every: usize,
    pattern_start: usize,
    falloff: u32,
    cache: Option<view::Raster>,
    preview_jobs: view::Scheduler,
    render_generation: u64,
    preview_attempt: Option<view::PreviewAttempt>,
    compatibility_busy: bool,
    compatibility_window: glib::WeakRef<gtk::Window>,
    compatibility_state: Option<serde_json::Value>,
    generation: u64,
    cycle: Vec<Ref>,
    cycle_index: usize,
    last_click: (f64, f64),
    evidence: Option<PathBuf>,
    reference_adjust: bool,
    reference_busy: bool,
    settings: bool,
    inspector_visible: bool,
    files: files::FileWorkflow,
    quadratics: quadratics::Workflow,
    recovery_busy: bool,
    recovery_report: Option<String>,
    adoption_details: Option<serde_json::Value>,
}
struct Ui {
    _theme: theme::SystemThemeBridge,
    window: glib::WeakRef<gtk::ApplicationWindow>,
    canvas: gtk::DrawingArea,
    responsive: responsive::Responsive,
    status: gtk::Label,
    title: gtk::Label,
    zoom: gtk::Label,
    summary: gtk::Label,
    active_id: gtk::Entry,
    last_announcement: RefCell<String>,
    mode: gtk::Label,
    values: [gtk::Entry; 3],
    influence: Vec<gtk::Widget>,
    pivot: gtk::DropDown,
    proportional: gtk::CheckButton,
    connected: gtk::CheckButton,
    offset_distance: gtk::SpinButton,
    syncing_controls: Cell<bool>,
    utility_reference: [gtk::CheckButton; 2],
    reference_controls: reference::Controls,
    pointer_capture: RefCell<pointer_capture::Controller>,
    canvas_click: RefCell<Option<gtk::GestureClick>>,
    state: Rc<RefCell<Model>>,
}
const COMMANDS: &[(&str, &str, &str)] = &[
    ("align-x", "Align X", ""),
    ("align-y", "Align Y", ""),
    ("space-x", "Space X", ""),
    ("space-y", "Space Y", ""),
    ("random-x", "Randomize X", ""),
    ("random-y", "Randomize Y", ""),
    ("copy-path", "Copy Selected Path Element", ""),
    ("copy-local-d", "Copy Selected d (local)", ""),
    ("offset", "Duplicate Inset / Outset", "I"),
    ("subdivide", "Subdivide Selected Segments", ""),
    ("simplify", "Simplify Selected Subpaths", ""),
    ("apply-refinement", "Apply Preview", "Enter"),
    ("convert-quadratics", "Convert quadratics to cubics…", ""),
    ("convert-arcs", "Convert arcs to cubics (approximate)…", ""),
    ("quadratic-receipt", "Last quadratic conversion…", ""),
    ("compatibility", "Document Compatibility…", ""),
    ("select", "Select tool", ""),
    ("next-element", "Select Next Path / Node", "Page Down"),
    ("previous-element", "Select Previous Path / Node", "Page Up"),
    ("read-selection", "Read Active Selection", "F4"),
    ("duplicate", "Duplicate then Move", "Shift+D"),
    ("extrude", "Extrude Selection then Move", "E"),
    ("extrude-endpoints", "Extrude Open Endpoints then Move", ""),
    ("extrude-chains", "Extrude Selected Chains", ""),
    ("extrude-lines", "Extrude Nodes as Lines", ""),
    ("split-nodes", "Break / Split Selected Nodes", "Y"),
    ("rip-nodes", "Rip Nodes then Move", ""),
    ("separate-menu", "Separate…", "P"),
    ("separate-selected", "Separate Selected Pieces", ""),
    ("connect-endpoints", "Connect / Join Endpoints", "F"),
    ("merge-menu", "Merge…", "M"),
    ("merge-mean", "Merge Nodes at Mean", ""),
    ("dissolve-nodes", "Dissolve Selected Nodes (Refit)", ""),
    ("delete-menu", "Delete…", "X / Delete"),
    ("delete-selection", "Delete Selection", ""),
    ("delete-paths", "Delete Owning Paths", ""),
    ("delete-nodes", "Delete Nodes (Refit)", ""),
    ("delete-segments", "Delete Segments", ""),
    ("collapse-handles", "Collapse Handles", ""),
    ("open-subpaths", "Open at Seam", ""),
    ("close-subpaths", "Close Subpaths", ""),
    ("reverse-paths", "Reverse Subpaths", ""),
    ("pen", "Draw with Pen", ""),
    ("draw-straight", "Draw Straight Segments", ""),
    ("draw-curve", "Draw Discrete Curves", ""),
    ("continue-drawing", "Continue Selected Endpoint", ""),
    ("primitive-line", "Add Line", ""),
    ("primitive-triangle", "Add Triangle", ""),
    ("primitive-square", "Add Square", ""),
    ("primitive-circle", "Add Circle", ""),
    ("finish", "Finish drawing", "Enter"),
    ("close-pen", "Close drawing to opposite endpoint", ""),
    ("mode", "Toggle Object / Edit", "Tab"),
    ("all", "Select all in scope", "A"),
    ("none", "Deselect all", "Alt+A"),
    ("hide-selected", "Hide Selected", "H"),
    ("hide-unselected", "Hide Unselected", "Shift+H"),
    ("reveal", "Reveal Hidden", "Alt+H"),
    ("focus-selection", "Toggle Focus Selection", "/"),
    (
        "frame-selection",
        "Frame Selection / Return View",
        "Numpad Decimal",
    ),
    ("return-view", "Return View", ""),
    ("invert-selection", "Invert Selection", ""),
    ("same-kind", "Select Same Kind as Active", ""),
    ("linked", "Select Linked Under Pointer", "L"),
    (
        "deselect-linked",
        "Deselect Linked Under Pointer",
        "Shift+L",
    ),
    ("shortest-route", "Select Shortest Route", ""),
    ("all-nodes", "Select All Nodes", ""),
    ("all-handles", "Select All Handles", ""),
    ("all-segments", "Select All Segments", ""),
    ("all-subpaths", "Select All Subpaths", ""),
    ("all-incoming", "Select All Incoming Handles", ""),
    ("all-outgoing", "Select All Outgoing Handles", ""),
    ("pattern-odd", "Select Odd Pattern", ""),
    ("pattern-even", "Select Even Pattern", ""),
    ("pattern-nth", "Select Every Nth Pattern", ""),
    ("box", "Box selection", "B"),
    ("move", "Move", "G"),
    ("slide-nodes", "Slide Nodes Along Curve", ""),
    ("normal-nodes", "Move Nodes Along Local Normal", ""),
    ("reshape-segments", "Reshape Selected Segments", ""),
    ("move-handles-angle", "Move Handles Along Angle", ""),
    ("move-handles-length", "Move Handles With Fixed Length", ""),
    ("rotate", "Rotate", "R"),
    ("scale", "Scale", "S"),
    ("proportional", "Toggle Proportional Editing", "O"),
    ("connected", "Toggle Connected Only", "Alt+O"),
    ("pivot-menu", "Transform Pivot…", "Period"),
    ("pivot-median", "Pivot: Median", ""),
    ("pivot-bounds", "Pivot: Bounds Center", ""),
    ("pivot-active", "Pivot: Active Element", ""),
    ("pivot-individual", "Pivot: Individual Origins", ""),
    ("pivot-center", "Pivot: Document Center", ""),
    ("pivot-cursor", "Pivot: 2D Cursor", ""),
    ("undo", "Undo", "Ctrl+Z"),
    ("redo", "Redo", "Ctrl+Shift+Z"),
    ("cancel", "Cancel operation", "Esc"),
    ("handle-menu", "Handle modes for selected sides", "V"),
    ("adopt-host", "Adopt Inkscape state…", ""),
    ("recover-free", "Convert imported node modes to Free…", ""),
    (
        "recover-normalize",
        "Normalize and adopt imported smooth pairs…",
        "",
    ),
    ("match-handle-angle", "Match Handle Angle", ""),
    ("match-handle-length", "Match Handle Length", ""),
    ("rotate-handles-15", "Rotate Handles 15°", ""),
    ("free", "Free handles", ""),
    ("vector", "Vector handles", ""),
    ("aligned", "Aligned handles", ""),
    ("automatic", "Automatic handles", ""),
    ("symmetrical", "Symmetrical pair", ""),
    ("fit", "Fit document", "Home"),
    ("cursor-place", "Cursor at pointer", "Shift+right-click"),
    ("cursor-menu", "2D Cursor…", "Shift+S"),
    ("pan-left", "Pan left", "Left"),
    ("pan-right", "Pan right", "Right"),
    ("pan-up", "Pan up", "Up"),
    ("pan-down", "Pan down", "Down"),
    ("zoom-in", "Zoom in", "+"),
    ("zoom-out", "Zoom out", "−"),
    ("cursor-origin", "Cursor to origin", ""),
    ("cursor-active", "Cursor to active", ""),
    ("cursor-center", "Cursor to document center", ""),
    ("move-values", "Apply numeric Move", ""),
    ("rotate-value", "Apply numeric Rotate", ""),
    ("scale-values", "Apply numeric Scale", ""),
    ("reference-load", "Load / Replace Tracing Reference…", ""),
    ("reference-adjust", "Adjust Tracing Reference", ""),
    ("reference-visible", "Show / Hide Tracing Reference", ""),
    ("reference-lock", "Lock / Unlock Tracing Reference", ""),
    ("reference-opacity", "Apply Reference Opacity", ""),
    ("reference-remove", "Remove Tracing Reference", ""),
    ("search", "Search commands", "F3"),
    ("settings", "Inspector", "N"),
    ("back", "Back to canvas", ""),
    ("new", "New document", "Ctrl+N"),
    ("open", "Open document…", "Ctrl+O"),
    ("import-svg", "Import SVG Paths…", ""),
    ("save", "Save document", "Ctrl+S"),
    ("save-as", "Save document as…", "Ctrl+Shift+S"),
    ("close", "Close", "Ctrl+W"),
    ("quit", "Quit", "Ctrl+Q"),
    ("help", "Help", "F1"),
    ("shortcuts", "Keyboard Shortcuts", "Ctrl+?"),
    ("about", "About Bezziator", ""),
    ("cancel-file", "Cancel file operation", ""),
];
fn blank() -> SvgDocument {
    SvgDocument::parse(format!(
        "<svg xmlns='{SVG_NS}' width='800' height='600' viewBox='0 0 800 600'></svg>"
    ))
    .unwrap()
}
fn main() {
    let mut file = None;
    let mut evidence = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--evidence-dir" => evidence = args.next().map(PathBuf::from),
            "--open" => file = args.next(),
            _ if !a.starts_with('-') => file = Some(a),
            _ => {
                eprintln!("Usage: bezziator-app [--open] [document.svg] [--evidence-dir DIR]");
                return;
            }
        }
    }
    let (document, binding) = match file {
        Some(path) => match file_io::open(std::path::Path::new(&path), &file_io::Cancel::default())
        {
            Ok(opened) => (opened.document, Some(opened.binding)),
            Err(e) => {
                eprintln!("Open failed: {e}");
                return;
            }
        },
        None => (blank(), None),
    };
    let app = gtk::Application::builder()
        .application_id("org.bezziator.Editor")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(move |app| {
        build(app, document.clone(), binding.clone(), evidence.clone())
    });
    app.run_with_args::<&str>(&[]);
}
fn button(label: &str, action: &str) -> gtk::Button {
    let b = gtk::Button::with_label(label);
    b.set_focus_on_click(false);
    b.set_action_name(Some(&format!("win.{action}")));
    b
}
fn heading(box_: &gtk::Box, text: &str) {
    let l = gtk::Label::new(Some(text));
    l.set_xalign(0.);
    l.add_css_class("heading");
    l.add_css_class("suite-section-title");
    box_.append(&l);
}
fn new_model(document: SvgDocument, evidence: Option<PathBuf>) -> Model {
    let status = compatibility::document_summary(&document);
    Model {
        frame_timing: frame_timing::Probe::from_environment(),
        session: Session::new(document),
        tool: Tool::Select,
        view: view::Viewport::default(),
        frame_return: None,
        modal: None,
        pending_move: None,
        pointer: (0., 0.),
        pointer_motion: pointer_capture::Motion::default(),
        pointer_epoch: 0,
        pointer_modifiers: gdk::ModifierType::empty(),
        press: None,
        pan: None,
        box_start: None,
        box_select: false,
        box_add: false,
        pen_drag: false,
        drawing_method: DrawingMethod::Pen,
        primitive_size: 0.,
        drawing_command_ui: false,
        status,
        pivot: 0,
        cursor: Point::new(0., 0.).unwrap(),
        snap: false,
        proportional: false,
        connected: false,
        radius: 100.,
        slide_tolerance: 0.01,
        delete_tolerance: 0.,
        subdivision_count: 1,
        simplify_tolerance: 1.,
        arc_tolerance: 0.1,
        offset_distance: 0.,
        offset_tolerance: 0.25,
        offset_cleanup: false,
        utility_reference: UtilityReference::Active,
        utility_strength: 1.,
        pattern_target: 0,
        pattern_every: 2,
        pattern_start: 1,
        falloff: 0,
        cache: None,
        preview_jobs: view::Scheduler::default(),
        render_generation: 0,
        preview_attempt: None,
        compatibility_busy: false,
        compatibility_window: glib::WeakRef::new(),
        compatibility_state: None,
        generation: 0,
        cycle: vec![],
        cycle_index: 0,
        last_click: (-100., -100.),
        evidence,
        reference_adjust: false,
        reference_busy: false,
        settings: false,
        inspector_visible: true,
        files: files::FileWorkflow::default(),
        quadratics: quadratics::Workflow::default(),
        recovery_busy: false,
        recovery_report: None,
        adoption_details: None,
    }
}
fn build(
    app: &gtk::Application,
    document: SvgDocument,
    binding: Option<file_io::Binding>,
    evidence: Option<PathBuf>,
) {
    shell::install_style();
    let b = gtk::Builder::from_string(include_str!("../resources/window.ui"));
    let window: gtk::ApplicationWindow = b.object("window").unwrap();
    window.set_application(Some(app));
    let canvas: gtk::DrawingArea = b.object("canvas").unwrap();
    canvas.add_css_class("suite-canvas");
    canvas.set_tooltip_text(Some("Click nodes, handles or segments directly; Shift adds mixed refs. Alt+click cycles coincident refs/subpath; Alt+Shift cycles and adds. Plain reclick keeps the drag target; Shift toggles it. Tab changes Object/Edit; G/R/S transforms."));
    canvas.update_property(&[
        gtk::accessible::Property::Label("Path editing canvas"),
        gtk::accessible::Property::Description(
            "Page Down selects next path or node; Page Up previous. Tab switches Object and Edit. G then numbers moves; Tab switches numeric X and Y; Enter confirms; Escape cancels. F4 reads selection. F6 switches canvas and settings; F3 searches commands.",
        ),
    ]);
    let inspector: gtk::Box = b.object("inspector").unwrap();
    let summary = gtk::Label::new(Some("No selection"));
    summary.set_wrap(true);
    summary.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    summary.set_max_width_chars(28);
    summary.set_selectable(true);
    summary.set_xalign(0.);
    heading(&inspector, "Selection");
    inspector.append(&summary);
    let active_id = gtk::Entry::builder()
        .editable(false)
        .width_chars(1)
        .hexpand(true)
        .build();
    active_id.update_property(&[gtk::accessible::Property::Label("Active path XML ID"), gtk::accessible::Property::Description("Complete source ID. Select and copy with native text keys; scroll horizontally to read.")]);
    inspector.append(&active_id);
    inspector.append(&button("Search commands…", "search"));
    let selection_tools = gtk::MenuButton::new();
    selection_tools.set_label("Selection tools…");
    let tools_menu = gio::Menu::new();
    for (id, label) in [
        ("hide-selected", "Hide Selected"),
        ("hide-unselected", "Hide Unselected"),
        ("reveal", "Reveal Hidden"),
        ("focus-selection", "Toggle Focus Selection"),
        ("frame-selection", "Frame Selection / Return View"),
        ("return-view", "Return View"),
        ("invert-selection", "Invert Selection"),
        ("same-kind", "Select Same Kind as Active"),
        ("linked", "Select Linked Under Pointer"),
        ("deselect-linked", "Deselect Linked Under Pointer"),
        ("shortest-route", "Select Shortest Route"),
        ("all-nodes", "Select All Nodes"),
        ("all-handles", "Select All Handles"),
        ("all-segments", "Select All Segments"),
        ("all-subpaths", "Select All Subpaths"),
        ("all-incoming", "Select All Incoming Handles"),
        ("all-outgoing", "Select All Outgoing Handles"),
    ] {
        tools_menu.append(Some(label), Some(&format!("win.{id}")));
    }
    selection_tools.set_menu_model(Some(&tools_menu));
    shell::label_menu(&selection_tools);
    inspector.append(&selection_tools);
    let patterns = gtk::Expander::new(Some("Selection patterns"));
    let pattern_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let pattern_target =
        gtk::DropDown::from_strings(&["Nodes", "Incoming handles", "Outgoing handles"]);
    pattern_target.update_property(&[gtk::accessible::Property::Label("Pattern target")]);
    pattern_box.append(&pattern_target);
    let pattern_every = gtk::SpinButton::with_range(1., 1_000_000., 1.);
    pattern_every.set_value(2.);
    pattern_every.update_property(&[gtk::accessible::Property::Label(
        "Select every Nth position",
    )]);
    let pattern_start = gtk::SpinButton::with_range(1., 1_000_000., 1.);
    pattern_start.set_value(1.);
    pattern_start.update_property(&[gtk::accessible::Property::Label(
        "Pattern Starting At position",
    )]);
    for (label, spin) in [("Every N", &pattern_every), ("Starting at", &pattern_start)] {
        pattern_box.append(&gtk::Label::new(Some(label)));
        pattern_box.append(spin);
        spin.set_tooltip_text(Some("One-based source anchor positions, restarting at each subpath. Handle sides use their anchor's position; missing handles are skipped. Starting At wraps modulo N."));
    }
    for (label, action) in [
        ("Odd (1st, 3rd, …)", "pattern-odd"),
        ("Even (2nd, 4th, …)", "pattern-even"),
        ("Apply Every Nth", "pattern-nth"),
    ] {
        pattern_box.append(&button(label, action));
    }
    patterns.set_child(Some(&pattern_box));
    inspector.append(&patterns);

    heading(&inspector, "Topology");
    let duplicate = button("Duplicate then Move", "duplicate");
    duplicate.set_tooltip_text(Some("Copy selected path objects or Edit subpaths/curve runs/nodes, then Move. Handles need a selected owner. Esc restores the original; zero Move still keeps the copy."));
    inspector.append(&duplicate);
    let extrude = button("Extrude selection", "extrude");
    extrude.set_tooltip_text(Some("Extrude selected paths or curve runs as strips, extend uncovered open endpoints, and grow line tips from isolated nodes/handle owners. All selected owners participate in one Move. Esc restores the capture."));
    inspector.append(&extrude);
    inspector.append(&button("Extrude open endpoints", "extrude-endpoints"));
    let strips = button("Extrude selected chains", "extrude-chains");
    strips.set_tooltip_text(Some("Copy each selected node/curve run as a closed strip; Move only the new rail. Full cycles retain two opposite closed contours. Original/base stay fixed; overlaps use SVG fill rules, not Boolean cleanup."));
    inspector.append(&strips);
    let lines = button("Extrude nodes as lines", "extrude-lines");
    lines.set_tooltip_text(Some("Make a new straight Vector line from every selected node or owned curve endpoint, then Move only the tips. The source and copied bases stay fixed."));
    inspector.append(&lines);
    for (label, action) in [
        ("Break / split nodes", "split-nodes"),
        ("Rip nodes then Move", "rip-nodes"),
        ("Separate…", "separate-menu"),
        ("Connect / join endpoints", "connect-endpoints"),
        ("Merge nodes at mean", "merge-mean"),
        ("Dissolve nodes (refit)", "dissolve-nodes"),
        ("Delete…", "delete-menu"),
        ("Collapse handles", "collapse-handles"),
        ("Open at seam", "open-subpaths"),
        ("Close subpaths", "close-subpaths"),
        ("Reverse subpaths", "reverse-paths"),
    ] {
        let item = button(label, action);
        if action == "split-nodes" {
            item.set_tooltip_text(Some("Disconnect every selected node with fresh outgoing-side boundaries; preserve every edge, including closed seams. Open endpoints stay unchanged."));
        }
        if action == "rip-nodes" {
            item.set_tooltip_text(Some("Split all selected interior/closed nodes, then Move only the fresh outgoing copies. Original side stays fixed; Enter confirms, Esc cancels."));
        }
        if action == "separate-menu" {
            item.set_tooltip_text(Some("Move selected subpaths/curve runs/nodes into a sibling SVG path, preserving all unselected edges and compound source. Shared boundaries duplicate. Extracting holes/runs may change filled appearance."));
        }
        inspector.append(&item);
    }
    let delete_tolerance = gtk::SpinButton::with_range(0., 100000., 0.01);
    delete_tolerance.set_digits(3);
    delete_tolerance.update_property(&[gtk::accessible::Property::Label(
        "Node delete fit tolerance",
    )]);
    delete_tolerance.set_tooltip_text(Some("Node deletion reconnects surviving nodes. 0 uses an automatic tolerance: max(0.01 document units, 10% of each affected span length). Positive values set document-unit tolerance. Bidirectional sampled deviation is checked after handle constraints; a failed fit changes nothing."));
    inspector.append(&gtk::Label::new(Some("Delete fit tolerance (0 = auto)")));
    inspector.append(&delete_tolerance);
    heading(&inspector, "Refinement");
    let subdivision_count = gtk::SpinButton::with_range(1., 64., 1.);
    subdivision_count.set_value(1.);
    subdivision_count.update_property(&[gtk::accessible::Property::Label("New nodes per segment")]);
    subdivision_count.set_tooltip_text(Some("1–64 equal-parameter cuts per captured segment. Changes update the active subdivision preview from its original source."));
    inspector.append(&gtk::Label::new(Some("New nodes per segment")));
    inspector.append(&subdivision_count);
    inspector.append(&button("Subdivide selected segments", "subdivide"));
    let simplify_tolerance = gtk::SpinButton::with_range(0., 100000., 0.01);
    simplify_tolerance.set_value(1.);
    simplify_tolerance.set_digits(3);
    simplify_tolerance.update_property(&[gtk::accessible::Property::Label(
        "Simplify sampled tolerance",
    )]);
    simplify_tolerance.set_tooltip_text(Some("Document-unit bidirectional sampled deviation after handle constraints, not a certified maximum. Changes refit captured source; 0 restores it. Corners, seam and opaque landmarks are retained. Calculation limits fail safely."));
    inspector.append(&gtk::Label::new(Some("Simplify tolerance (u)")));
    inspector.append(&simplify_tolerance);
    inspector.append(&button("Simplify selected subpaths", "simplify"));
    let offset_distance = gtk::SpinButton::with_range(-100000., 100000., 1.);
    offset_distance.set_digits(3);
    offset_distance.set_value(0.);
    offset_distance.update_property(&[gtk::accessible::Property::Label("Offset distance (u)")]);
    offset_distance.set_tooltip_text(Some("Signed document units: positive expands closed material boundaries and moves open runs to their directed right. Negative insets/left. 0 keeps an exact duplicate on Apply. Original source stays unchanged."));
    let offset_tolerance = gtk::SpinButton::with_range(0.001, 100., 0.01);
    offset_tolerance.set_digits(3);
    offset_tolerance.set_value(0.25);
    offset_tolerance.update_property(&[gtk::accessible::Property::Label("Offset tolerance (u)")]);
    offset_tolerance.set_tooltip_text(Some("Adaptive offset sampling plus bidirectional sampled curve fitting in document units, not a certified maximum. Raw offsets retain loops and reversed branches. Undefined source tangents, ambiguous source fill sides and calculation limits fail safely."));
    let offset_cleanup = gtk::CheckButton::with_label("Dissolve crossings");
    offset_cleanup.set_tooltip_text(Some("Off preserves the full raw offset, including loops, reversed branches and contour collisions. On resolves intersections into corner nodes and keeps all valid islands and holes while discarding inverted branches. Ambiguous touches, total collapse and collisions between original contours remain guarded; this does not union different contours."));
    inspector.append(&gtk::Label::new(Some("Offset distance (u)")));
    inspector.append(&offset_distance);
    inspector.append(&gtk::Label::new(Some("Offset tolerance (u)")));
    inspector.append(&offset_tolerance);
    inspector.append(&offset_cleanup);
    let offset_button = button("Duplicate inset / outset", "offset");
    offset_button.set_tooltip_text(Some("Closed paths/holes or selected curve runs across all selected owners. A closed node/handle picks its contour unless explicit segments select a run. New sibling retains fill/style/transform; filled open SVG runs may implicitly close for painting."));
    inspector.append(&offset_button);
    inspector.append(&button("Apply preview", "apply-refinement"));
    inspector.append(&button("Cancel preview", "cancel"));
    heading(&inspector, "Align / space / random");
    let utility_reference = [
        gtk::CheckButton::with_label("Active item"),
        gtk::CheckButton::with_label("Selection bounds"),
    ];
    utility_reference[1].set_group(Some(&utility_reference[0]));
    utility_reference[0].set_active(true);
    inspector.append(&gtk::Label::new(Some("Align reference")));
    for choice in &utility_reference {
        choice.set_tooltip_text(Some("Align only: covered active references use their owning item's center and keep it fixed; a separately active eligible reference supplies its point. Bounds uses the center of captured representative points. Space/Random always use captured point min/max."));
        inspector.append(choice);
    }
    let utility_strength = gtk::SpinButton::with_range(0., 1., 0.1);
    utility_strength.set_digits(2);
    utility_strength.set_value(1.);
    utility_strength.update_property(&[gtk::accessible::Property::Label("Utility strength")]);
    utility_strength.set_tooltip_text(Some("Live captured-start blend, 0 original to 1 full placement. Random X/Y samples are captured once; revisiting settings never rerolls. Adjacent selected segments form one item, not repeated shared-node moves."));
    inspector.append(&gtk::Label::new(Some("Strength")));
    inspector.append(&utility_strength);
    for (x, y) in [
        ("align-x", "align-y"),
        ("space-x", "space-y"),
        ("random-x", "random-y"),
    ] {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        for id in [x, y] {
            let label = COMMANDS.iter().find(|c| c.0 == id).unwrap().1;
            let b = button(label, id);
            b.set_hexpand(true);
            row.append(&b);
        }
        inspector.append(&row);
    }
    inspector.append(&button("Apply utility", "apply-refinement"));
    inspector.append(&button("Cancel preview", "cancel"));
    let copy_path = button("Copy path element", "copy-path");
    copy_path.set_tooltip_text(Some("Copies the whole owning SVG path, including compounds/holes and exact source attributes. The snippet can depend on parent namespaces/style/transforms/resources; it is not standalone SVG. Multiple selected owners need one active selected owner."));
    inspector.append(&copy_path);
    let copy_d = button("Copy local d", "copy-local-d");
    copy_d.set_tooltip_text(Some("Copies the whole owning path's d in LOCAL SVG coordinates, excluding own/ancestor transforms. Multiple owners need one selected owner active; this does not concatenate different coordinate frames."));
    inspector.append(&copy_d);
    heading(&inspector, "Transform");
    let pivot = gtk::DropDown::from_strings(&[
        "Median",
        "Bounds center",
        "Active element",
        "Individual origins",
        "Document / page center",
        "2D cursor",
    ]);
    pivot.set_tooltip_text(Some(
        "Pivot uses captured selection. Object origins use local geometric bounds.",
    ));
    inspector.append(&pivot);
    let values = [gtk::Entry::new(), gtk::Entry::new(), gtk::Entry::new()];
    for (entry, label) in values.iter().zip([
        "Move ΔX / Scale X",
        "Move ΔY / Scale Y",
        "Rotate Δ (degrees)",
    ]) {
        entry.set_placeholder_text(Some(label));
        entry.update_property(&[gtk::accessible::Property::Label(label)]);
        inspector.append(entry);
    }
    for (label, action) in [
        ("Move X / Y", "move-values"),
        ("Rotate", "rotate-value"),
        ("Scale X / Y", "scale-values"),
    ] {
        inspector.append(&button(label, action));
    }
    heading(&inspector, "Handles");
    for (label, action) in [
        ("Free", "free"),
        ("Vector", "vector"),
        ("Aligned", "aligned"),
        ("Automatic", "automatic"),
        ("Symmetrical pair", "symmetrical"),
    ] {
        let button = button(label, action);
        button.set_tooltip_text(Some(
            "Uses selected anchor sides or independently selected handles; one undo entry.",
        ));
        inspector.append(&button);
    }
    for (label, action, tip) in [
        (
            "Match Handle Angle",
            "match-handle-angle",
            "Select actual cubic handles in Edit Mode. A selected active handle supplies the document-space angle; target lengths stay unchanged.",
        ),
        (
            "Match Handle Length",
            "match-handle-length",
            "Select actual cubic handles in Edit Mode. A selected active handle supplies document-space length; target directions stay unchanged.",
        ),
        (
            "Rotate Handles 15°",
            "rotate-handles-15",
            "Rotate selected actual cubic handles by positive 15° about their own anchors in document space. No active driver required.",
        ),
    ] {
        let b = button(label, action);
        b.set_tooltip_text(Some(tip));
        inspector.append(&b);
    }
    for (label, action, tip) in [
        (
            "Move along angle",
            "move-handles-angle",
            "Move only selected actual handles along their captured document-space lines. During Move, G toggles angle lock; Shift+G switches to fixed length.",
        ),
        (
            "Move fixed length",
            "move-handles-length",
            "Move only selected actual handles around their own anchors at captured document-space radius. Shift+G toggles length lock; G switches to angle lock.",
        ),
    ] {
        let b = button(label, action);
        b.set_tooltip_text(Some(tip));
        inspector.append(&b);
    }
    heading(&inspector, "Nodes");
    for (label, action, tip) in [
        (
            "Slide Nodes Along Curve",
            "slide-nodes",
            "Move selected nodes along their adjacent seed curves. G toggles slide during node Move; composite spans use a sampled fit, without snapping or proportional influence.",
        ),
        (
            "Move Nodes Along Local Normal",
            "normal-nodes",
            "Project each selected node's Move along its frozen document-space normal. Shift+G toggles normal; use Y input for a horizontal curve's normal.",
        ),
    ] {
        let b = button(label, action);
        b.set_tooltip_text(Some(tip));
        inspector.append(&b);
    }
    let slide_tolerance = gtk::SpinButton::with_range(0.000001, 100., 0.01);
    slide_tolerance.set_digits(6);
    slide_tolerance.set_value(0.01);
    slide_tolerance.update_property(&[gtk::accessible::Property::Label(
        "Slide sampled fit tolerance in document units",
    )]);
    slide_tolerance.set_tooltip_text(Some("Slide tolerance in document units (default 0.01). Sampled deviation checked in both directions after handle constraints; configure before invoking slide."));
    inspector.append(&gtk::Label::new(Some("Slide tolerance (u)")));
    inspector.append(&slide_tolerance);
    heading(&inspector, "Segments");
    let reshape = button("Reshape Selected Segments", "reshape-segments");
    reshape.set_tooltip_text(Some("Bend selected line/cubic segments at their midpoints with endpoints fixed. Direct segment drag captures the grabbed point. Dependent constrained handles may move; G still moves segment endpoints."));
    inspector.append(&reshape);
    let imported = gtk::Expander::new(Some("Imported paths"));
    let advanced = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let arc_tolerance = gtk::SpinButton::with_range(0.000001, 10000., 0.01);
    arc_tolerance.set_digits(6);
    arc_tolerance.set_value(0.1);
    arc_tolerance.update_property(&[gtk::accessible::Property::Label(
        "Optional arc approximation tolerance in document units",
    )]);
    advanced.append(&gtk::Label::new(Some("Arc approximation tolerance (u)")));
    advanced.append(&arc_tolerance);
    for (label, action) in [
        ("Adopt Inkscape state…", "adopt-host"),
        ("Convert imported modes to Free…", "recover-free"),
        ("Normalize imported pairs…", "recover-normalize"),
        ("Convert quadratics to cubics…", "convert-quadratics"),
        ("Convert arcs to cubics (approximate)…", "convert-arcs"),
        ("Last quadratic conversion…", "quadratic-receipt"),
    ] {
        advanced.append(&button(label, action));
    }
    imported.set_child(Some(&advanced));
    inspector.append(&imported);
    heading(&inspector, "Influence & snapping");
    let snap = gtk::CheckButton::with_label("Snap (Ctrl toggles)");
    snap.set_tooltip_text(Some(
        "Grid, anchors, segments and final 15° angular alignment.",
    ));
    inspector.append(&snap);
    let proportional = gtk::CheckButton::with_label("Proportional editing");
    inspector.append(&proportional);
    let connected = gtk::CheckButton::with_label("Connected only");
    inspector.append(&connected);
    let radius = gtk::SpinButton::with_range(0.01, 1e6, 5.);
    radius.set_value(100.);
    radius.update_property(&[gtk::accessible::Property::Label(
        "Influence radius in document units",
    )]);
    inspector.append(&radius);
    let falloff =
        gtk::DropDown::from_strings(&["Smooth falloff", "Linear falloff", "Constant falloff"]);
    inspector.append(&falloff);
    heading(&inspector, "2D cursor");
    for (label, action) in [
        ("Origin", "cursor-origin"),
        ("Active", "cursor-active"),
        ("Document center", "cursor-center"),
    ] {
        inspector.append(&button(label, action));
    }
    inspector.append(&button("Document Compatibility…", "compatibility"));
    heading(&inspector, "Drawing");
    for (label, action) in [
        ("Pen · click / drag", "pen"),
        ("Straight · click points", "draw-straight"),
        ("Curve · point / two controls", "draw-curve"),
        ("Continue selected endpoint", "continue-drawing"),
    ] {
        inspector.append(&button(label, action));
    }
    let size = gtk::SpinButton::with_range(0., 1e9, 1.);
    size.set_digits(3);
    size.set_value(0.);
    size.update_property(&[gtk::accessible::Property::Label(
        "Primitive size in document units; zero is automatic",
    )]);
    size.set_tooltip_text(Some("Primitive width / circle diameter in document units. Zero chooses a visible size from the current view; primitives appear at the canvas center."));
    let size_label = gtk::Label::new(Some("Primitive size (u) · 0 = auto"));
    size_label.set_xalign(0.);
    inspector.append(&size_label);
    inspector.append(&size);
    for (label, action) in [
        ("Add Line", "primitive-line"),
        ("Add Triangle", "primitive-triangle"),
        ("Add Square", "primitive-square"),
        ("Add Circle", "primitive-circle"),
    ] {
        inspector.append(&button(label, action));
    }
    inspector.append(&button("Finish open stroke", "finish"));
    inspector.append(&button("Close and finish", "close-pen"));
    let tools: gtk::FlowBox = b.object("tools").unwrap();
    tools.insert(&button("Select", "select"), -1);
    tools.insert(&button("Curve / Pen", "pen"), -1);
    tools.insert(&button("Object / Edit", "mode"), -1);
    let mode = gtk::Label::new(Some("Object Mode"));
    tools.insert(&mode, -1);
    let state = Rc::new(RefCell::new(new_model(document, evidence)));
    let canvas_column: gtk::Box = b.object("canvas_column").unwrap();
    let inspector_column: gtk::Box = b.object("inspector_column").unwrap();
    let back: gtk::Button = b.object("back").unwrap();
    let body: gtk::Box = b.object("body").unwrap();
    body.remove(&canvas_column);
    body.remove(&inspector_column);
    let responsive = responsive::Responsive::new(&canvas_column, &inspector_column, &back);
    body.append(&responsive);
    let import_button = button("Import SVG paths…", "import-svg");
    import_button.set_tooltip_text(Some("Add all supported paths/groups/gradient definitions to this document in one undoable edit. Preserve the current document; unsupported styling/resources/viewport cropping reject without partial import."));
    inspector.append(&import_button);
    let reference_controls = reference::controls(&inspector);
    let ui = Rc::new(Ui {
        _theme: theme::inherit_system_color_scheme(),
        window: window.downgrade(),
        canvas: canvas.clone(),
        responsive,
        status: b.object("status").unwrap(),
        title: b.object("document_title").unwrap(),
        zoom: b.object("zoom").unwrap(),
        summary,
        active_id,
        last_announcement: RefCell::new(String::new()),
        mode,
        values,
        influence: vec![
            proportional.clone().upcast(),
            connected.clone().upcast(),
            radius.clone().upcast(),
            falloff.clone().upcast(),
        ],
        pivot: pivot.clone(),
        proportional: proportional.clone(),
        connected: connected.clone(),
        offset_distance: offset_distance.clone(),
        syncing_controls: Cell::new(false),
        utility_reference: utility_reference.clone(),
        reference_controls,
        pointer_capture: RefCell::new(pointer_capture::Controller::default()),
        canvas_click: RefCell::new(None),
        state,
    });
    ui.state.borrow_mut().files.binding = binding;
    let weak = Rc::downgrade(&ui);
    window.connect_destroy(move |_| {
        if let Some(ui) = weak.upgrade() {
            pointer_capture::shutdown(&ui);
            quadratics::parent_destroyed(&ui)
        }
    });
    for (id, keys) in [
        ("new", &["<Control>n"][..]),
        ("open", &["<Control>o"][..]),
        ("save", &["<Control>s"][..]),
        ("save-as", &["<Control><Shift>s"][..]),
        ("close", &["<Control>w"][..]),
        ("quit", &["<Control>q"][..]),
        ("settings", &["<Control>comma"][..]),
        ("fit", &["<Control>0"][..]),
        ("zoom-in", &["<Control>plus", "<Control>equal"][..]),
        ("zoom-out", &["<Control>minus"][..]),
        ("help", &["F1"][..]),
        (
            "shortcuts",
            &["<Control>question", "<Control><Shift>slash"][..],
        ),
    ] {
        app.set_accels_for_action(&format!("win.{id}"), keys);
    }
    for &(name, _, _) in COMMANDS {
        let action = gio::SimpleAction::new(name, None);
        let weak = Rc::downgrade(&ui);
        action.connect_activate(move |_, _| {
            if let Some(ui) = weak.upgrade() {
                invoke(&ui, name);
            }
        });
        window.add_action(&action);
    }
    let main_menu: gtk::MenuButton = b.object("main_menu").unwrap();
    main_menu.set_menu_model(Some(&shell::menu()));
    shell::label_menu(&main_menu);
    shell::install_navigation(&ui, &main_menu);
    macro_rules! bind_setting {
        ($widget:ident,$signal:ident,$field:ident,$value:expr) => {{
            let weak = Rc::downgrade(&ui);
            $widget.$signal(move |widget| {
                if let Some(ui) = weak.upgrade() {
                    if ui.syncing_controls.get() {
                        return;
                    }
                    let value = ($value)(widget);
                    if ui.state.borrow().$field == value {
                        return;
                    }
                    ui.state.borrow_mut().$field = value;
                    refresh(&ui);
                }
            });
        }};
    }
    bind_setting!(
        arc_tolerance,
        connect_value_changed,
        arc_tolerance,
        |w: &gtk::SpinButton| w.value()
    );
    for (spin, kind) in [
        (&subdivision_count, RefinementKind::Subdivide),
        (&simplify_tolerance, RefinementKind::Simplify),
    ] {
        let weak = Rc::downgrade(&ui);
        spin.connect_value_changed(move |w| {
            if let Some(ui) = weak.upgrade() {
                let mut s = ui.state.borrow_mut();
                match kind {
                    RefinementKind::Subdivide => s.subdivision_count = w.value_as_int() as usize,
                    RefinementKind::Simplify => s.simplify_tolerance = w.value(),
                    RefinementKind::Offset | RefinementKind::Utility => {
                        unreachable!("separate utility/offset controls")
                    }
                }
                if s.session
                    .refinement_feedback()
                    .is_some_and(|f| f.kind == kind)
                {
                    let count = s.subdivision_count;
                    let tolerance = s.simplify_tolerance;
                    s.status = match s.session.preview_refinement(count, tolerance) {
                        Ok(()) => refinement_cue(&s.session).unwrap(),
                        Err(e) => e.to_string(),
                    };
                }
                drop(s);
                refresh(&ui);
            }
        });
    }
    for (spin, distance) in [(&offset_distance, true), (&offset_tolerance, false)] {
        let weak = Rc::downgrade(&ui);
        spin.connect_value_changed(move |w| {
            if let Some(ui) = weak.upgrade() {
                if ui.syncing_controls.get() {
                    return;
                }
                {
                    let mut s = ui.state.borrow_mut();
                    if distance {
                        if s.offset_distance == w.value() {
                            return;
                        }
                        s.offset_distance = w.value();
                    } else {
                        s.offset_tolerance = w.value();
                    }
                }
                update_offset_controls(&ui);
            }
        });
    }
    let weak = Rc::downgrade(&ui);
    offset_cleanup.connect_toggled(move |w| {
        if let Some(ui) = weak.upgrade() {
            ui.state.borrow_mut().offset_cleanup = w.is_active();
            update_offset_controls(&ui);
        }
    });
    for (choice, reference) in utility_reference
        .iter()
        .zip([UtilityReference::Active, UtilityReference::Bounds])
    {
        let weak = Rc::downgrade(&ui);
        choice.connect_toggled(move |w| {
            if w.is_active()
                && let Some(ui) = weak.upgrade()
            {
                ui.state.borrow_mut().utility_reference = reference;
                update_utility_controls(&ui);
            }
        });
    }
    let weak = Rc::downgrade(&ui);
    utility_strength.connect_value_changed(move |w| {
        if let Some(ui) = weak.upgrade() {
            ui.state.borrow_mut().utility_strength = w.value();
            update_utility_controls(&ui);
        }
    });
    bind_setting!(
        size,
        connect_value_changed,
        primitive_size,
        |w: &gtk::SpinButton| w.value()
    );
    bind_setting!(
        pattern_target,
        connect_selected_notify,
        pattern_target,
        |w: &gtk::DropDown| w.selected()
    );
    bind_setting!(
        pattern_every,
        connect_value_changed,
        pattern_every,
        |w: &gtk::SpinButton| w.value_as_int() as usize
    );
    bind_setting!(
        pattern_start,
        connect_value_changed,
        pattern_start,
        |w: &gtk::SpinButton| w.value_as_int() as usize
    );
    bind_setting!(
        pivot,
        connect_selected_notify,
        pivot,
        |w: &gtk::DropDown| w.selected()
    );
    bind_setting!(snap, connect_toggled, snap, |w: &gtk::CheckButton| w
        .is_active());
    bind_setting!(
        proportional,
        connect_toggled,
        proportional,
        |w: &gtk::CheckButton| w.is_active()
    );
    bind_setting!(
        connected,
        connect_toggled,
        connected,
        |w: &gtk::CheckButton| w.is_active()
    );
    bind_setting!(
        delete_tolerance,
        connect_value_changed,
        delete_tolerance,
        |w: &gtk::SpinButton| w.value()
    );
    bind_setting!(
        slide_tolerance,
        connect_value_changed,
        slide_tolerance,
        |w: &gtk::SpinButton| w.value()
    );
    bind_setting!(
        radius,
        connect_value_changed,
        radius,
        |w: &gtk::SpinButton| w.value()
    );
    bind_setting!(
        falloff,
        connect_selected_notify,
        falloff,
        |w: &gtk::DropDown| w.selected()
    );
    let weak = Rc::downgrade(&ui);
    canvas.set_draw_func(move |area, cr, w, h| {
        if let Some(ui) = weak.upgrade() {
            let mut s = ui.state.borrow_mut();
            let draw_started = std::time::Instant::now();
            let materialized = flush_pending_move(&mut s);
            if materialized {
                diagnostics(&s);
            }
            let summary = materialized.then(|| selection_summary(&s));
            let drawn = view::draw_async(&mut s, cr, w, h);
            let success = drawn.is_ok();
            if let Err(e) = drawn {
                s.status = e.to_string();
            }
            let revision = s.session.revision().0;
            let generation = s.render_generation;
            let appearance_pending = s.preview_jobs.pending;
            if let Some(probe) = &mut s.frame_timing {
                probe.frame(
                    draw_started,
                    success,
                    revision,
                    generation,
                    appearance_pending,
                );
            }
            if s.pointer_motion.phase == pointer_capture::Phase::Locked {
                let p = s.pointer_motion.wrapped();
                let _ = cr.save();
                cr.set_source_rgba(0., 0., 0., 0.85);
                cr.set_line_width(3.);
                cr.arc(p.0, p.1, 5., 0., std::f64::consts::TAU);
                let _ = cr.stroke();
                cr.set_source_rgba(1., 1., 1., 0.95);
                cr.set_line_width(1.);
                cr.arc(p.0, p.1, 5., 0., std::f64::consts::TAU);
                let _ = cr.stroke();
                let _ = cr.restore();
            }
            let zoom = format!("{:.0}%", s.view.zoom * 100.);
            let status = pointer_capture::status(&s);
            let pointer_tooltip = pointer_capture::tooltip(&s);
            let generation = s.generation;
            drop(s);
            if let Some(summary) = summary {
                ui.summary.set_text(&summary);
            }
            if ui.zoom.text() != zoom || ui.status.text() != status {
                let weak = Rc::downgrade(&ui);
                glib::idle_add_local_once(move || {
                    if let Some(ui) = weak.upgrade()
                        && ui.state.borrow().generation == generation
                    {
                        ui.zoom.set_text(&zoom);
                        ui.status.set_text(&status);
                        ui.status
                            .set_tooltip_text(Some(&format!("{status}\n{pointer_tooltip}")));
                    }
                });
            }
            let _ = area;
        }
    });
    view::install_poll(&ui);
    let keys = gtk::EventControllerKey::new();
    let weak = Rc::downgrade(&ui);
    keys.connect_key_pressed(move |_, key, _, mods| {
        if let Some(ui) = weak.upgrade() {
            pointer_capture::sync(&ui);
            let mut mods = mods;
            if matches!(key, gdk::Key::Control_L | gdk::Key::Control_R) {
                mods.insert(gdk::ModifierType::CONTROL_MASK);
            }
            if matches!(key, gdk::Key::Shift_L | gdk::Key::Shift_R) {
                mods.insert(gdk::ModifierType::SHIFT_MASK);
            }
            ui.state.borrow_mut().pointer_modifiers = mods;
            key_event(&ui, key, mods)
        } else {
            glib::Propagation::Proceed
        }
    });
    let weak = Rc::downgrade(&ui);
    keys.connect_key_released(move |_, key, _, mods| {
        if matches!(
            key,
            gdk::Key::Control_L | gdk::Key::Control_R | gdk::Key::Shift_L | gdk::Key::Shift_R
        ) && let Some(ui) = weak.upgrade()
        {
            pointer_capture::sync(&ui);
            let mut mods = mods;
            if matches!(key, gdk::Key::Control_L | gdk::Key::Control_R) {
                mods.remove(gdk::ModifierType::CONTROL_MASK);
            }
            if matches!(key, gdk::Key::Shift_L | gdk::Key::Shift_R) {
                mods.remove(gdk::ModifierType::SHIFT_MASK);
            }
            let mut s = ui.state.borrow_mut();
            s.pointer_modifiers = mods;
            let p = s.pointer;
            update_modal(&mut s, p, mods);
            drop(s);
            refresh(&ui);
        }
    });
    canvas.add_controller(keys);
    let focus = gtk::EventControllerFocus::new();
    let weak = Rc::downgrade(&ui);
    focus.connect_leave(move |_| {
        if let Some(ui) = weak.upgrade() {
            let mut s = ui.state.borrow_mut();
            s.press = None;
            s.box_select = false;
            s.box_start = None;
            if s.session.drawing_points().is_some() {
                let _ = s.session.discard_drawing_hover();
                s.pen_drag = false;
            } else if offset_active(&s) {
                // Field focus suspends canvas capture, not the refinement transaction.
                s.modal = None;
            } else if s.session.refinement_feedback().is_none() && s.session.cancel() {
                s.modal = None;
                s.pen_drag = false;
                s.box_start = None;
                s.box_select = false;
                s.status = "Operation canceled on focus change".into();
            }
            drop(s);
            refresh(&ui);
        }
    });
    canvas.add_controller(focus);
    let click = gtk::GestureClick::new();
    click.set_button(0);
    let weak = Rc::downgrade(&ui);
    click.connect_pressed(move |gesture, _, x, y| {
        if let Some(ui) = weak.upgrade() {
            ui.canvas.grab_focus();
            pointer_press(
                &ui,
                gesture.current_button(),
                x,
                y,
                gesture.current_event_state(),
            );
        }
    });
    let weak = Rc::downgrade(&ui);
    click.connect_released(move |gesture, _, x, y| {
        if let Some(ui) = weak.upgrade() {
            pointer_release(
                &ui,
                gesture.current_button(),
                x,
                y,
                gesture.current_event_state(),
            );
        }
    });
    *ui.canvas_click.borrow_mut() = Some(click.clone());
    canvas.add_controller(click);
    let motion = gtk::EventControllerMotion::new();
    let weak = Rc::downgrade(&ui);
    motion.connect_enter(move |controller, x, y| {
        if let Some(ui) = weak.upgrade() {
            pointer_motion(&ui, x, y, controller.current_event_state());
            pointer_capture::enter(&ui);
        }
    });
    let weak = Rc::downgrade(&ui);
    motion.connect_leave(move |_| {
        if let Some(ui) = weak.upgrade() {
            pointer_capture::leave(&ui);
        }
    });
    let weak = Rc::downgrade(&ui);
    motion.connect_motion(move |controller, x, y| {
        if let Some(ui) = weak.upgrade() {
            pointer_motion(&ui, x, y, controller.current_event_state());
        }
    });
    canvas.add_controller(motion);
    let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    let weak = Rc::downgrade(&ui);
    scroll.connect_scroll(move |controller, _, dy| {
        if let Some(ui) = weak.upgrade() {
            pointer_scroll(&ui, dy, controller.current_event_state());
        }
        glib::Propagation::Stop
    });
    canvas.add_controller(scroll);
    let keep = ui.clone();
    window.connect_close_request(move |_| {
        files::invoke(&keep, "close");
        glib::Propagation::Stop
    });
    let weak = Rc::downgrade(&ui);
    window.connect_is_active_notify(move |w| {
        if !w.is_active()
            && let Some(ui) = weak.upgrade()
        {
            let mut s = ui.state.borrow_mut();
            if s.drawing_command_ui && s.session.drawing_points().is_some() {
                return;
            }
            let canceled = s.session.operation_active();
            files::cancel_preview(&mut s);
            if canceled {
                s.status = "Edit canceled on deactivation".into();
            }
            drop(s);
            refresh(&ui);
        }
    });
    refresh(&ui);
    window.present();
    canvas.grab_focus();
    pointer_capture::install(&ui);
}
fn prepare_inspector_toggle(s: &mut Model) -> Result<()> {
    s.pen_drag = false;
    s.press = None;
    s.pan = None;
    s.box_start = None;
    s.box_select = false;
    if s.session.drawing_points().is_some() {
        s.session.discard_drawing_hover()?;
        s.status = drawing_cue(&s.session).unwrap();
    } else if s.session.refinement_feedback().is_some() {
        // Native live controls and narrow N/Back remain inside the same operation.
        if offset_active(s) {
            s.modal = None;
        }
    } else {
        if s.session.operation_active() {
            s.status = "Operation canceled for inspector".into();
        }
        files::cancel_preview(s);
    }
    Ok(())
}
fn update_offset_controls(ui: &Rc<Ui>) {
    let mut s = ui.state.borrow_mut();
    if s.session
        .refinement_feedback()
        .is_some_and(|f| f.kind == RefinementKind::Offset)
    {
        s.modal = None;
        let (amount, tolerance, cleanup) =
            (s.offset_distance, s.offset_tolerance, s.offset_cleanup);
        s.status = match s.session.preview_offset(amount, tolerance, cleanup) {
            Ok(()) => refinement_cue(&s.session).unwrap(),
            Err(e) => e.to_string(),
        };
    }
    drop(s);
    refresh(ui);
}
fn utility_command(id: &str) -> Option<(UtilityKind, UtilityAxis)> {
    Some(match id {
        "align-x" => (UtilityKind::Align, UtilityAxis::X),
        "align-y" => (UtilityKind::Align, UtilityAxis::Y),
        "space-x" => (UtilityKind::Space, UtilityAxis::X),
        "space-y" => (UtilityKind::Space, UtilityAxis::Y),
        "random-x" => (UtilityKind::Random, UtilityAxis::X),
        "random-y" => (UtilityKind::Random, UtilityAxis::Y),
        _ => return None,
    })
}
fn utility_settings(s: &Model, kind: UtilityKind, axis: UtilityAxis) -> UtilitySettings {
    UtilitySettings {
        kind,
        axis,
        reference: s.utility_reference,
        strength: s.utility_strength,
    }
}
fn update_utility_controls(ui: &Rc<Ui>) {
    let mut s = ui.state.borrow_mut();
    if let Some(f) = s.session.utility_feedback() {
        let settings = utility_settings(&s, f.settings.kind, f.settings.axis);
        s.status = match s.session.preview_utility(settings) {
            Ok(()) => refinement_cue(&s.session).unwrap(),
            Err(e) => e.to_string(),
        };
    }
    drop(s);
    refresh(ui);
}
fn refinement_cue(session: &Session) -> Option<String> {
    session.refinement_feedback().map(|f| match f.kind {
        RefinementKind::Utility => {
            let u = session.utility_feedback().unwrap();
            let kind = match u.settings.kind {
                UtilityKind::Align => "Align",
                UtilityKind::Space => "Space",
                UtilityKind::Random => "Random",
            };
            let axis = if u.settings.axis == UtilityAxis::X {
                "X"
            } else {
                "Y"
            };
            let reference = if u.settings.kind == UtilityKind::Align {
                if u.settings.reference == UtilityReference::Active {
                    " active"
                } else {
                    " bounds"
                }
            } else {
                ""
            };
            format!(
                "{kind} {axis}{reference} · {} items · {}% · Enter / Esc",
                u.items,
                (u.settings.strength * 100.).round()
            )
        }
        RefinementKind::Offset => format!(
            "Offset {:+}u · sampled {:.2e}u · {} branches dissolved · Enter / Esc",
            f.offset, f.sampled_deviation, f.removed_loops
        ),
        RefinementKind::Subdivide => format!(
            "Subdivide · {} new nodes/edge · {} inserted · Enter / Esc",
            f.count, f.changed_nodes
        ),
        RefinementKind::Simplify => format!(
            "Simplify · {} removed · sampled {:.3e}u / {:.3e}u · Enter / Esc",
            f.changed_nodes, f.sampled_deviation, f.tolerance
        ),
    })
}
fn drawing_cue(session: &Session) -> Option<String> {
    session.drawing_feedback().map(|d| {
        let method = match d.method {
            DrawingMethod::Pen => "Pen",
            DrawingMethod::Straight => "Straight",
            DrawingMethod::Curve => "Curve",
        };
        let phase = match d.phase {
            DrawingPhase::Start => "place first point",
            DrawingPhase::Endpoint if d.method == DrawingMethod::Pen => "point / drag handles",
            DrawingPhase::Endpoint => "place endpoint",
            DrawingPhase::StartControl => "place first control",
            DrawingPhase::EndControl => "place second control",
            DrawingPhase::Closed => "closed",
        };
        format!("{method} · {phase} · Enter finish / Esc")
    })
}
fn refresh(ui: &Rc<Ui>) {
    reference::reconcile(&mut ui.state.borrow_mut());
    pointer_capture::sync(ui);
    {
        let mut s = ui.state.borrow_mut();
        view::reconcile_frame(&mut s);
    }

    let mut s = ui.state.borrow_mut();
    let layout = (s.inspector_visible, s.settings);
    s.generation = s.generation.wrapping_add(1);
    let status = pointer_capture::status(&s);
    let pointer_tooltip = pointer_capture::tooltip(&s);
    let dirty = s.session.is_dirty() || s.files.uncertain;
    let title = format!(
        "{}{} — Bezziator",
        s.files.title(),
        if dirty { " •" } else { "" }
    );
    let location = s
        .files
        .binding
        .as_ref()
        .map(|b| b.path.display().to_string())
        .unwrap_or_else(|| "Untitled".into());
    let zoom = s.view.zoom;
    let edit = s.session.edit_mode();
    let reference_adjust = s.reference_adjust;
    let drawing = s.session.drawing_points().is_some();
    let capture_edit = s.modal.is_some() || s.pen_drag;
    let align_reference_enabled = s
        .session
        .utility_feedback()
        .is_none_or(|u| u.settings.kind == UtilityKind::Align);
    let summary = if reference_adjust {
        "Tracing reference · paths unchanged".into()
    } else if let Some(d) = s.session.drawing_feedback() {
        format!(
            "{} · {} points · Undo/Redo phases",
            drawing_cue(&s.session).unwrap(),
            d.points
        )
    } else {
        selection_summary(&s)
    };
    let active_id = s
        .session
        .selection()
        .active
        .and_then(|r| s.session.document().object(r.object()).ok())
        .and_then(|o| o.xml_id.as_deref())
        .unwrap_or("")
        .to_string();
    let feedback = selection_feedback(&s);
    let announce = !s.session.operation_active() && s.modal.is_none();
    let influence = !s.reference_adjust && s.session.has_proportional_seeds().unwrap_or(false);
    let settings = (s.pivot, s.proportional, s.connected, s.offset_distance);
    let available = COMMANDS
        .iter()
        .map(|(id, _, _)| (*id, unavailable(&s, id)))
        .collect::<Vec<_>>();
    diagnostics(&s);
    drop(s);
    ui.syncing_controls.set(true);
    ui.pivot.set_selected(settings.0);
    ui.proportional.set_active(settings.1);
    ui.connected.set_active(settings.2);
    // Do not replace an in-progress native field edit on an unrelated refresh.
    if !ui.offset_distance.has_focus() && ui.offset_distance.value() != settings.3 {
        ui.offset_distance.set_value(settings.3);
    }
    ui.syncing_controls.set(false);
    for choice in &ui.utility_reference {
        choice.set_sensitive(align_reference_enabled);
    }
    reference::refresh(ui);
    ui.canvas.set_has_tooltip(!drawing && !capture_edit);
    ui.status.set_text(&status);
    ui.status
        .set_tooltip_text(Some(&format!("{status}\n{pointer_tooltip}")));
    ui.title.set_text(&title);
    ui.title.set_tooltip_text(Some(&location));
    if let Some(window) = ui.window.upgrade() {
        window.set_title(Some(&title));
    }
    ui.zoom.set_text(&format!("{:.0}%", zoom * 100.));
    ui.mode.set_text(if reference_adjust {
        "Reference Adjust"
    } else if edit {
        "Edit Mode"
    } else {
        "Object Mode"
    });
    ui.summary.set_text(&summary);
    if ui.active_id.text().as_str() != active_id {
        ui.active_id.set_text(&active_id);
        ui.active_id.set_position(0);
    }
    ui.active_id.set_visible(!active_id.is_empty());
    if announce && *ui.last_announcement.borrow() != feedback {
        *ui.last_announcement.borrow_mut() = feedback.clone();
        if ui.canvas.has_focus() {
            accessibility::announce(&ui.canvas, &feedback);
        }
    }
    if let Some(window) = ui.window.upgrade() {
        for (id, reason) in available {
            if let Some(action) = window
                .lookup_action(id)
                .and_then(|a| a.downcast::<gio::SimpleAction>().ok())
            {
                action.set_enabled(reason.is_none());
            }
        }
    }
    for widget in &ui.influence {
        widget.set_sensitive(influence);
        widget.set_tooltip_text(Some(if ui.state.borrow().session.construction_move_active(){"Construction Move affects only the moving rail/tips. Proportional influence and node/handle constraints are disabled."}else if influence{"Proportional influence uses selected/expanded Edit anchors; radius is in document units"}else{"Select anchors, segments or subpaths in Edit Mode for proportional influence. Object and handle-only selections move selected targets only."}));
    }
    ui.responsive.state(layout.0, layout.1);
    ui.canvas.queue_draw();
}
fn coordinate(value: f64) -> String {
    let text = format!("{value:.6}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".into()
    } else {
        text.into()
    }
}
fn selection_feedback(s: &Model) -> String {
    let summary = selection_summary(s);
    let selection = if s.session.selection().selected.len() == 1 {
        summary
            .split_once("Active: ")
            .map(|(_, active)| active)
            .unwrap_or(&summary)
    } else {
        &summary
    };
    let status = pointer_capture::status(s);
    let status = if status == "Selection changed" || status == "Active selection" {
        ""
    } else {
        &status
    };
    format!(
        "{} mode. {}. {}",
        if s.session.edit_mode() {
            "Edit"
        } else {
            "Object"
        },
        selection,
        status
    )
}
fn selection_summary(s: &Model) -> String {
    let selected = &s.session.selection().selected;
    let count = |test: fn(&Ref) -> bool| selected.iter().filter(|r| test(r)).count();
    let active = s
        .session
        .selection()
        .active
        .map(|r| {
            let Ok(o) = s.session.document().object(r.object()) else {
                return "None".into();
            };
            let ordinal = s
                .session
                .document()
                .objects()
                .iter()
                .position(|v| v.id == o.id)
                .unwrap_or(0)
                + 1;
            let path_name = format!("Path {ordinal}");
            let Some(path) = &o.path else {
                return path_name;
            };
            let target = match r {
                Ref::Anchor(_, id) => path.anchor(id).map(|a| ("Node", id, a.point)),
                Ref::Handle(_, id, side) => {
                    bezziator_core::handles::handle(path, id, side).map(|p| {
                        (
                            if side == Side::Incoming {
                                "Incoming handle"
                            } else {
                                "Outgoing handle"
                            },
                            id,
                            p,
                        )
                    })
                }
                _ => None,
            };
            if let Some((kind, id, point)) = target {
                let node = path
                    .subpaths
                    .iter()
                    .flat_map(|sub| &sub.anchors)
                    .position(|a| a.id == id)
                    .unwrap_or(0)
                    + 1;
                let arc_notice = if matches!(r, Ref::Anchor(..))
                    && path.subpaths.iter().flat_map(|s| &s.segments).any(|s| {
                        matches!(s.kind, SegmentKind::Arc { .. }) && (s.start == id || s.end == id)
                    }) {
                    " · Native arc endpoint (position fixed)"
                } else {
                    ""
                };
                match o.local_to_document.point(point) {
                    Ok(p) => format!(
                        "{path_name} · {kind} {node} · X {} · Y {} document units{arc_notice}",
                        coordinate(p.x),
                        coordinate(p.y)
                    ),
                    Err(_) => format!("{path_name} · {kind} {node} · coordinates unresolved"),
                }
            } else {
                format!(
                    "{path_name} · {}",
                    match r {
                        Ref::Segment(..) => "Segment",
                        Ref::Subpath(..) => "Subpath",
                        _ => "Object",
                    }
                )
            }
        })
        .unwrap_or_else(|| "None".into());
    let mut modes = BTreeSet::new();
    for r in selected {
        let Ok(o) = s.session.document().object(r.object()) else {
            continue;
        };
        let Some(path) = &o.path else { continue };
        let aid = match r {
            Ref::Anchor(_, a) | Ref::Handle(_, a, _) => Some(*a),
            _ => None,
        };
        if let Some(a) = aid.and_then(|a| path.anchor(a)) {
            if let Some(foreign) = o.nodetypes.foreign.get(&a.id) {
                modes.insert(format!("Imported Inkscape {foreign:?} · adoption required"));
                continue;
            }
            modes.insert(format!(
                "In {:?} · Out {:?}{}",
                a.incoming,
                a.outgoing,
                if a.symmetrical { " · Symmetrical" } else { "" }
            ));
        }
    }
    let modes = if modes.len() == 1 {
        modes.first().unwrap().clone()
    } else if modes.len() > 1 {
        "Mixed side modes".into()
    } else {
        String::new()
    };
    format!(
        "{} paths · {} anchors · {} handles
{} segments · {} subpaths
Active: {}\n{}",
        count(|r| matches!(r, Ref::Object(_))),
        count(|r| matches!(r, Ref::Anchor(..))),
        count(|r| matches!(r, Ref::Handle(..))),
        count(|r| matches!(r, Ref::Segment(..))),
        count(|r| matches!(r, Ref::Subpath(..))),
        active,
        modes
    )
}
fn diagnostics(s: &Model) {
    let Some(dir) = &s.evidence else { return };
    let result = (|| -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        std::fs::write(dir.join("document.svg"), s.session.document().source())?;
        let state = serde_json::json!({"preview_scheduler":s.preview_jobs.diagnostic(),"edit_settings":{"pivot":s.pivot,"cursor":{"x":s.cursor.x,"y":s.cursor.y},"proportional":s.proportional,"connected":s.connected,"radius":s.radius},"reference":reference::diagnostic(s),"pointer_capture":s.pointer_motion.diagnostic(),"visibility":{"manual":format!("{:?}",s.session.hidden_refs()),"focus":format!("{:?}",s.session.focus_refs()),"excluded":s.session.visibility_exclusions().len()},"frame_return":s.frame_return.as_ref().map(|(_,v)|serde_json::json!({"zoom":v.zoom,"pan":v.pan,"autofit":v.autofit})),"mode":if s.session.edit_mode(){"Edit"}else{"Object"},"tool":format!("{:?}",s.tool),"selected":format!("{:?}",s.session.selection().selected),"active":format!("{:?}",s.session.selection().active),"scope":format!("{:?}",s.session.selection().edit_scope),"operation":format!("{:?}",s.modal),"construction_move":s.session.construction_move_active(),"utility":s.session.utility_feedback().map(|u|serde_json::json!({"kind":format!("{:?}",u.settings.kind),"axis":format!("{:?}",u.settings.axis),"reference":format!("{:?}",u.settings.reference),"strength":u.settings.strength,"items":u.items,"moved":u.moved})),"refinement":s.session.refinement_feedback().map(|f|serde_json::json!({"kind":format!("{:?}",f.kind),"count":f.count,"tolerance":f.tolerance,"changed_nodes":f.changed_nodes,"sampled_deviation":f.sampled_deviation,"valid":f.valid,"offset":f.offset,"cleanup":f.cleanup,"removed_loops":f.removed_loops,"bevels":f.bevels})),"drawing_points":s.session.drawing_points(),"drawing":s.session.drawing_feedback().map(|d|serde_json::json!({"method":format!("{:?}",d.method),"phase":format!("{:?}",d.phase),"points":d.points,"confirmed_steps":d.confirmed_steps,"redo_steps":d.redo_steps,"hover":d.hover,"continuation":format!("{:?}",d.continuation)})),"readout":s.status,"gtk_prefer_dark":gtk::Settings::default().as_ref().map(creatiator::prefers_dark),"gtk_theme_name":gtk::Settings::default().and_then(|s|s.gtk_theme_name()).map(|s|s.to_string()),"history":s.session.history_len(),"revision":s.session.revision().0,"dirty":s.session.is_dirty()||s.files.uncertain,"document_dirty":s.session.is_dirty(),"preview_generation":s.generation,"viewport":{"zoom":s.view.zoom,"pan":s.view.pan},"quadratics":s.quadratics.diagnostic(),"compatibility_busy":s.compatibility_busy,"compatibility":s.compatibility_state,"recovery_busy":s.recovery_busy,"recovery_report":s.recovery_report,"adoption_details":s.adoption_details,"node_modes":s.session.document().objects().iter().map(|o|serde_json::json!({"object":o.id.0.to_string(),"host_codes":o.nodetypes.codes,"foreign":format!("{:?}",o.nodetypes.foreign),"invalid_host":o.nodetypes.invalid,"private_authority":o.has_authoritative_state(),"private_state":format!("{:?}",o.private_state),"path":format!("{:?}",o.path)})).collect::<Vec<_>>(),"file_busy":s.files.busy,"file_blocks_edits":s.files.blocks_edits,"file_uncertain":s.files.uncertain,"file_path":s.files.binding.as_ref().map(|b|b.path.display().to_string()),"source_sha256":format!("{:x}",Sha256::digest(s.session.document().source().as_bytes()))});
        std::fs::write(dir.join("state.json"), serde_json::to_vec_pretty(&state)?)?;
        Ok(())
    })();
    if let Err(e) = result {
        eprintln!("Evidence output failed: {e}");
    }
}
fn visibility_action(id: &str) -> bool {
    matches!(
        id,
        "hide-selected"
            | "hide-unselected"
            | "reveal"
            | "focus-selection"
            | "frame-selection"
            | "return-view"
    )
}
fn visibility_key(key: gdk::Key, mods: gdk::ModifierType, modal: bool) -> Option<&'static str> {
    if mods.intersects(
        gdk::ModifierType::CONTROL_MASK
            | gdk::ModifierType::SUPER_MASK
            | gdk::ModifierType::META_MASK,
    ) {
        return None;
    }
    if matches!(key, gdk::Key::h | gdk::Key::H) {
        return Some(if mods.contains(gdk::ModifierType::ALT_MASK) {
            "reveal"
        } else if mods.contains(gdk::ModifierType::SHIFT_MASK) {
            "hide-unselected"
        } else {
            "hide-selected"
        });
    }
    if mods.contains(gdk::ModifierType::ALT_MASK) {
        return None;
    }
    if matches!(key, gdk::Key::slash | gdk::Key::KP_Divide) {
        return Some("focus-selection");
    }
    if !modal && key == gdk::Key::KP_Decimal {
        return Some("frame-selection");
    }
    None
}
fn selection_action(id: &str) -> bool {
    matches!(
        id,
        "invert-selection"
            | "same-kind"
            | "linked"
            | "deselect-linked"
            | "shortest-route"
            | "all-nodes"
            | "all-handles"
            | "all-segments"
            | "all-subpaths"
            | "all-incoming"
            | "all-outgoing"
            | "pattern-odd"
            | "pattern-even"
            | "pattern-nth"
    )
}
fn selection_request(s: &Model, id: &str) -> Option<SelectionCommand> {
    let target = match s.pattern_target {
        1 => PatternTarget::Incoming,
        2 => PatternTarget::Outgoing,
        _ => PatternTarget::Nodes,
    };
    Some(match id {
        "invert-selection" => SelectionCommand::Invert {
            universe: view::invert_refs(s),
        },
        "same-kind" => SelectionCommand::SameKind,
        "all-nodes" => SelectionCommand::AllKinds {
            kinds: vec![bezziator_session::RefKind::Anchor],
        },
        "all-handles" => SelectionCommand::AllKinds {
            kinds: vec![
                bezziator_session::RefKind::Incoming,
                bezziator_session::RefKind::Outgoing,
            ],
        },
        "all-segments" => SelectionCommand::AllKinds {
            kinds: vec![bezziator_session::RefKind::Segment],
        },
        "all-subpaths" => SelectionCommand::AllKinds {
            kinds: vec![bezziator_session::RefKind::Subpath],
        },
        "linked" | "deselect-linked" => SelectionCommand::Linked {
            pointed: view::pick(s, s.pointer).first()?.0,
            subtract: id == "deselect-linked",
        },
        "shortest-route" => SelectionCommand::ShortestRoute,
        "all-incoming" => SelectionCommand::Pattern {
            target: PatternTarget::Incoming,
            every: 1,
            starting_at: 1,
        },
        "all-outgoing" => SelectionCommand::Pattern {
            target: PatternTarget::Outgoing,
            every: 1,
            starting_at: 1,
        },
        "pattern-odd" => SelectionCommand::Pattern {
            target,
            every: 2,
            starting_at: 1,
        },
        "pattern-even" => SelectionCommand::Pattern {
            target,
            every: 2,
            starting_at: 2,
        },
        "pattern-nth" => SelectionCommand::Pattern {
            target,
            every: s.pattern_every,
            starting_at: s.pattern_start,
        },
        _ => return None,
    })
}
fn selection_status(request: &SelectionCommand, count: usize) -> String {
    match request {
        SelectionCommand::AllKinds { kinds } => format!(
            "Selected {count} {}",
            if kinds.len() == 2 {
                "handles"
            } else {
                match kinds.first() {
                    Some(bezziator_session::RefKind::Anchor) => "nodes",
                    Some(bezziator_session::RefKind::Segment) => "segments",
                    Some(bezziator_session::RefKind::Subpath) => "subpaths",
                    _ => "elements",
                }
            }
        ),
        SelectionCommand::Pattern {
            target,
            every,
            starting_at,
        } => format!(
            "Selected {count} {} · every {every}, starting at {} · per-subpath order",
            match target {
                PatternTarget::Nodes => "nodes",
                PatternTarget::Incoming => "incoming handles",
                PatternTarget::Outgoing => "outgoing handles",
            },
            (starting_at - 1) % every + 1
        ),
        _ => format!("Selection updated · {count} elements"),
    }
}
fn partition_command(id: &str) -> Option<PartitionAction> {
    Some(match id {
        "split-nodes" => PartitionAction::SplitNodes,
        "rip-nodes" => PartitionAction::RipNodes,
        "separate-menu" | "separate-selected" => PartitionAction::SeparateSelected,
        _ => return None,
    })
}
fn partition_key(key: gdk::Key, mods: gdk::ModifierType) -> Option<&'static str> {
    if mods.intersects(
        gdk::ModifierType::SHIFT_MASK
            | gdk::ModifierType::CONTROL_MASK
            | gdk::ModifierType::ALT_MASK
            | gdk::ModifierType::SUPER_MASK
            | gdk::ModifierType::META_MASK,
    ) {
        return None;
    }
    match key {
        gdk::Key::y | gdk::Key::Y => Some("split-nodes"),
        gdk::Key::p | gdk::Key::P => Some("separate-menu"),
        _ => None,
    }
}
fn connection_command(id: &str) -> Option<ConnectionAction> {
    Some(match id {
        "connect-endpoints" => ConnectionAction::ConnectEndpoints,
        "merge-mean" => ConnectionAction::MeanMerge,
        _ => return None,
    })
}
fn connection_key(key: gdk::Key, mods: gdk::ModifierType) -> Option<&'static str> {
    if mods.intersects(
        gdk::ModifierType::SHIFT_MASK
            | gdk::ModifierType::CONTROL_MASK
            | gdk::ModifierType::ALT_MASK
            | gdk::ModifierType::SUPER_MASK
            | gdk::ModifierType::META_MASK,
    ) {
        return None;
    }
    match key {
        gdk::Key::f | gdk::Key::F => Some("connect-endpoints"),
        gdk::Key::m | gdk::Key::M => Some("merge-menu"),
        _ => None,
    }
}
fn path_edit_command(id: &str) -> Option<PathEdit> {
    Some(match id {
        "delete-selection" => PathEdit::DeleteSelection,
        "delete-paths" => PathEdit::DeletePaths,
        "delete-nodes" | "dissolve-nodes" => PathEdit::DeleteNodes,
        "delete-segments" => PathEdit::DeleteSegments,
        "collapse-handles" => PathEdit::CollapseHandles,
        "open-subpaths" => PathEdit::Open,
        "close-subpaths" => PathEdit::Close,
        "reverse-paths" => PathEdit::Reverse,
        _ => return None,
    })
}
fn delete_menu_key(key: gdk::Key, mods: gdk::ModifierType, modal: bool, drawing: bool) -> bool {
    !modal
        && !drawing
        && matches!(
            key,
            gdk::Key::x | gdk::Key::X | gdk::Key::Delete | gdk::Key::KP_Delete
        )
        && !mods.intersects(
            gdk::ModifierType::SHIFT_MASK
                | gdk::ModifierType::CONTROL_MASK
                | gdk::ModifierType::ALT_MASK
                | gdk::ModifierType::SUPER_MASK
                | gdk::ModifierType::META_MASK,
        )
}
fn unavailable(s: &Model, id: &str) -> Option<String> {
    if s.quadratics.busy() {
        return Some("Finish or cancel the quadratic workflow first".into());
    }
    if s.compatibility_busy {
        return Some("Close Document Compatibility first".into());
    }
    if s.files.busy
        && matches!(
            id,
            "compatibility" | "convert-quadratics" | "convert-arcs" | "quadratic-receipt"
        )
    {
        return Some("Finish the file operation first".into());
    }
    if s.recovery_busy {
        return Some("Finish the node-mode confirmation first".into());
    }
    if s.files.busy && matches!(id, "recover-free" | "recover-normalize" | "adopt-host") {
        return Some("Finish the file operation first".into());
    }
    if id == "cancel-file" {
        return (!s.files.busy).then(|| "No file operation in progress".into());
    }
    if s.files.busy
        && (matches!(
            id,
            "new" | "open" | "import-svg" | "save" | "save-as" | "close"
        ) || (s.files.blocks_edits
            && !matches!(
                id,
                "search"
                    | "settings"
                    | "back"
                    | "fit"
                    | "pan-left"
                    | "pan-right"
                    | "pan-up"
                    | "pan-down"
                    | "zoom-in"
                    | "zoom-out"
            )))
    {
        return Some("Finish or cancel the current file operation first".into());
    }
    if s.reference_busy {
        return Some("Finish choosing/decoding the tracing image first".into());
    }
    if id.starts_with("reference-") {
        return reference::reason(s, id);
    }
    if s.reference_adjust && matches!(id, "move" | "rotate" | "scale") {
        return reference::reason(s, "reference-adjust");
    }
    if s.reference_adjust && matches!(id, "move-values" | "rotate-value" | "scale-values") {
        return Some("Adjust reference with canvas G / R / S numeric input".into());
    }
    if let Some((kind, _)) = utility_command(id) {
        return s
            .session
            .check_utility(kind, s.utility_reference)
            .err()
            .map(|e| e.to_string());
    }
    if matches!(id, "copy-path" | "copy-local-d") {
        return s.session.copy_path_owner().err().map(|e| e.to_string());
    }
    if matches!(id, "proportional" | "connected")
        && s.session.operation_active()
        && !proportional_modal(s)
    {
        return Some("Proportional influence is unavailable for this operation".into());
    }
    if matches!(id, "pivot-menu" | "cursor-menu") && s.session.operation_active() {
        return Some("Finish or cancel the current operation first".into());
    }
    if id == "offset" {
        return s.session.check_offset().err().map(|e| e.to_string());
    }
    if id == "subdivide" || id == "simplify" {
        return s
            .session
            .check_refinement(if id == "subdivide" {
                RefinementKind::Subdivide
            } else {
                RefinementKind::Simplify
            })
            .err()
            .map(|e| e.to_string());
    }
    if id == "apply-refinement" {
        return if s.session.refinement_feedback().is_none() {
            Some("No active refinement".into())
        } else {
            None
        };
    }
    if let Some(action) = partition_command(id) {
        return s
            .session
            .check_partition(action)
            .err()
            .map(|e| e.to_string());
    }
    if id == "dissolve-nodes" {
        return s
            .session
            .check_connection(ConnectionAction::DissolveNodes)
            .err()
            .map(|e| e.to_string());
    }
    if let Some(action) = connection_command(id)
        .or_else(|| (id == "merge-menu").then_some(ConnectionAction::MeanMerge))
    {
        return s
            .session
            .check_connection(action)
            .err()
            .map(|e| e.to_string());
    }
    if let Some(action) =
        path_edit_command(id).or_else(|| (id == "delete-menu").then_some(PathEdit::DeleteSelection))
    {
        return s
            .session
            .check_path_edit(action)
            .err()
            .map(|e| e.to_string());
    }
    if selection_action(id) {
        return selection_request(s, id).and_then(|request| {
            s.session
                .check_selection_command(&request, &view::selection_objects(s))
                .err()
                .map(|e| e.to_string())
        });
    }
    if matches!(id, "hide-selected" | "hide-unselected" | "focus-selection")
        && s.session.selection().selected.is_empty()
        && !(id == "focus-selection" && s.session.focus_refs().is_some())
    {
        return Some("Select visible elements first".into());
    }
    if id == "frame-selection"
        && s.frame_return.is_none()
        && s.session.selection().selected.is_empty()
    {
        return Some("Select visible elements to frame".into());
    }
    if id == "return-view" && s.frame_return.is_none() {
        return Some("No framed view to return from".into());
    }
    match id {
        "extrude-chains" | "extrude-lines" => s
            .session
            .check_construction(if id == "extrude-chains" {
                ExtrusionKind::Chains
            } else {
                ExtrusionKind::NodeLines
            })
            .err()
            .map(|e| e.to_string()),
        "duplicate" => s.session.check_duplicate().err().map(|e| e.to_string()),
        "extrude" => s
            .session
            .check_extrude_context()
            .err()
            .map(|e| e.to_string()),
        "extrude-endpoints" => s
            .session
            .check_extrude_selected()
            .err()
            .map(|e| e.to_string()),
        "close-pen"
            if s.session
                .drawing_feedback()
                .is_some_and(|d| d.phase != DrawingPhase::Endpoint) =>
        {
            Some("Finish the current control phase, or Enter to finish open".into())
        }
        "continue-drawing" => s
            .session
            .check_continue_drawing()
            .err()
            .map(|e| e.to_string()),
        "primitive-line" | "primitive-triangle" | "primitive-square" | "primitive-circle"
            if s.session.drawing_points().is_some() =>
        {
            Some("Finish or cancel drawing first".into())
        }
        "slide-nodes" | "normal-nodes" => s
            .session
            .check_anchor_move_constraint()
            .err()
            .map(|e| e.to_string()),
        "reshape-segments" => s
            .session
            .check_segment_reshape()
            .err()
            .map(|e| e.to_string()),
        "move-handles-angle" | "move-handles-length" => s
            .session
            .check_handle_move_constraint()
            .err()
            .map(|e| e.to_string()),
        "match-handle-angle" | "match-handle-length" | "rotate-handles-15" => s
            .session
            .check_handle_utility(match id {
                "match-handle-angle" => HandleUtility::MatchAngle,
                "match-handle-length" => HandleUtility::MatchLength,
                _ => HandleUtility::Rotate15,
            })
            .err()
            .map(|e| e.to_string()),
        "convert-quadratics" if s.session.selection().selected.is_empty() => {
            Some("Select paths or Edit elements first".into())
        }
        "quadratic-receipt" if s.session.current_quadratic_receipt().is_none() => {
            Some("No conversion receipt for the current document revision".into())
        }
        "undo" if !s.session.can_undo() => Some("No edit to undo".into()),
        "redo" if !s.session.can_redo() => Some("No edit to redo".into()),
        "finish" | "close-pen" if s.session.drawing_points().is_none() => {
            Some("Start a Pen stroke first".into())
        }
        "move" | "rotate" | "scale" | "move-values" | "rotate-value" | "scale-values"
        | "cursor-active"
            if s.session.selection().selected.is_empty() =>
        {
            Some("Select eligible geometry first".into())
        }
        "handle-menu" => {
            if s.session.selection().selected.is_empty() {
                Some("Select imported paths or editable nodes".into())
            } else {
                None
            }
        }
        "recover-free" | "recover-normalize" | "adopt-host" => {
            if s.session.selection().selected.is_empty() {
                Some("Select imported paths or nodes".into())
            } else {
                None
            }
        }
        "free" | "vector" | "aligned" | "automatic" | "symmetrical" => {
            if !s.session.edit_mode()
                || s.session.selection().selected.is_empty()
                || s.session
                    .selection()
                    .selected
                    .iter()
                    .any(|r| matches!(r, Ref::Object(_)))
            {
                Some("Select anchors or independent handles in Edit Mode".into())
            } else {
                s.session.selection().selected.iter().find_map(|r| {
                    s.session
                        .document()
                        .check_editable(r.object(), true)
                        .err()
                        .map(|e| e.to_string())
                })
            }
        }
        _ => None,
    }
}
fn invoke(ui: &Rc<Ui>, command: &str) {
    if command == "quit" {
        files::invoke(ui, "close");
        return;
    }
    if matches!(command, "help" | "shortcuts" | "about") {
        shell::information(ui, command);
        return;
    }
    if command == "compatibility" && ui.state.borrow().compatibility_busy {
        let window = ui.state.borrow().compatibility_window.upgrade();
        if let Some(w) = window {
            w.present()
        }
        return;
    }
    if matches!(
        command,
        "new" | "open" | "import-svg" | "save" | "save-as" | "close" | "cancel-file"
    ) {
        files::invoke(ui, command);
        return;
    }
    let reason = {
        let s = ui.state.borrow();
        unavailable(&s, command)
    };
    if let Some(reason) = reason {
        ui.state.borrow_mut().status = reason;
        refresh(ui);
        return;
    }
    if command == "read-selection" {
        let feedback = {
            let s = ui.state.borrow();
            selection_feedback(&s)
        };
        if !accessibility::announce(&ui.canvas, &feedback) {
            ui.summary.set_text(&feedback);
            ui.summary.grab_focus();
        }
        return;
    }
    if command.starts_with("reference-") {
        reference::invoke(ui, command);
        return;
    }
    if matches!(command, "copy-path" | "copy-local-d") {
        let kind = if command == "copy-path" {
            bezziator_svg::PathText::Element
        } else {
            bezziator_svg::PathText::LocalData
        };
        let text = ui.state.borrow().session.copy_selected_path(kind);
        match text {
            Ok(text) => {
                ui.canvas.clipboard().set_text(&text);
                ui.state.borrow_mut().status = if command == "copy-path" {
                    "Copied whole path element · source context"
                } else {
                    "Copied whole path d · local coordinates"
                }
                .into();
            }
            Err(e) => ui.state.borrow_mut().status = e.to_string(),
        }
        refresh(ui);
        return;
    }
    if command == "convert-arcs" {
        convert_arcs(ui);
        return;
    }
    if command == "convert-quadratics" {
        quadratics::start(ui);
        return;
    }
    if command == "quadratic-receipt" {
        quadratics::receipt(ui);
        return;
    }
    if command == "compatibility" {
        compatibility::show(ui);
        return;
    }
    if command == "adopt-host" {
        adopt_host(ui);
        return;
    }
    if matches!(command, "recover-free" | "recover-normalize") {
        recover_modes(ui, command == "recover-normalize");
        return;
    }
    if matches!(command, "proportional" | "connected") {
        toggle_influence(&mut ui.state.borrow_mut(), command);
        refresh(ui);
        return;
    }
    if let Some(pivot) = pivot_command(command) {
        let mut s = ui.state.borrow_mut();
        files::cancel_preview(&mut s);
        s.pivot = pivot;
        s.settings = false;
        s.status = COMMANDS.iter().find(|c| c.0 == command).unwrap().1.into();
        drop(s);
        refresh(ui);
        ui.canvas.grab_focus();
        return;
    }
    if matches!(command, "pivot-menu" | "cursor-menu") {
        ui.state.borrow_mut().settings = false;
        refresh(ui);
        ui.canvas.grab_focus();
        command_popover(
            ui,
            if command == "pivot-menu" {
                &[
                    "pivot-median",
                    "pivot-bounds",
                    "pivot-active",
                    "pivot-individual",
                    "pivot-center",
                    "pivot-cursor",
                ]
            } else {
                &[
                    "cursor-place",
                    "cursor-origin",
                    "cursor-active",
                    "cursor-center",
                ]
            },
        );
        return;
    }
    if command == "separate-menu" {
        ui.state.borrow_mut().settings = false;
        refresh(ui);
        ui.canvas.grab_focus();
        command_popover(ui, &["separate-selected"]);
        return;
    }
    if command == "merge-menu" {
        ui.state.borrow_mut().settings = false;
        refresh(ui);
        ui.canvas.grab_focus();
        command_popover(ui, &["merge-mean"]);
        return;
    }
    if command == "delete-menu" {
        ui.state.borrow_mut().settings = false;
        refresh(ui);
        ui.canvas.grab_focus();
        command_popover(
            ui,
            &[
                "delete-selection",
                "delete-paths",
                "delete-nodes",
                "delete-segments",
                "collapse-handles",
            ],
        );
        return;
    }
    if command == "handle-menu" {
        command_popover(
            ui,
            &[
                "free",
                "vector",
                "aligned",
                "automatic",
                "symmetrical",
                "match-handle-angle",
                "match-handle-length",
                "rotate-handles-15",
                "move-handles-angle",
                "move-handles-length",
                "recover-free",
                "recover-normalize",
                "adopt-host",
            ],
        );
        return;
    }
    if command == "search" {
        search(ui);
        return;
    }
    let invocation_pointer = pointer_capture::invocation_point(ui);
    let result = (|| -> Result<()> {
        let mut s = ui.state.borrow_mut();
        reference::prepare_path_command(&mut s, command);
        if selection_action(command) {
            files::cancel_preview(&mut s);
            if let Some(request) = selection_request(&s, command) {
                let allowed = view::selection_objects(&s);
                s.session
                    .apply_selection_command(request.clone(), &allowed)?;
                s.status = selection_status(&request, s.session.selection().selected.len());
            } else {
                s.status = "No eligible element under pointer".into();
            }
            s.settings = false;
            return Ok(());
        }
        if visibility_action(command) {
            files::cancel_preview(&mut s);
            s.settings = false;
            match command {
                "frame-selection" | "return-view" => {
                    let (width, height) = s.view.last_size;
                    view::frame_or_return(&mut s, width, height)?;
                }
                _ => {
                    let command = match command {
                        "hide-selected" => VisibilityCommand::HideSelected,
                        "hide-unselected" => VisibilityCommand::HideUnselected,
                        "reveal" => VisibilityCommand::Reveal,
                        _ => VisibilityCommand::ToggleFocus,
                    };
                    let allowed = view::selection_objects(&s);
                    s.session.apply_visibility(command, &allowed)?;
                    s.status = match command {
                        VisibilityCommand::Reveal if s.session.focus_refs().is_some() => {
                            "Manual hides cleared · focus isolation remains active"
                        }
                        VisibilityCommand::Reveal => "Manual hides cleared",
                        VisibilityCommand::ToggleFocus if s.session.focus_refs().is_some() => {
                            "Focus isolation on · / exits, manual hides retained"
                        }
                        VisibilityCommand::ToggleFocus => {
                            "Focus isolation off · manual hides retained"
                        }
                        _ => "Editor elements hidden · Alt+H reveals manual hides",
                    }
                    .into();
                }
            }
            return Ok(());
        }
        match command {
            "next-element" | "previous-element" => {
                s.session
                    .cycle_path_or_node(command == "previous-element")?;
                s.status = "Selection changed".into();
            }
            "read-selection" => {
                s.status = "Active selection".into();
            }
            "undo" => {
                s.session.undo();
                s.modal = None;
                s.pen_drag = false;
                s.press = None;
                s.status = drawing_cue(&s.session).unwrap_or_else(|| "Undo".into());
            }
            "redo" => {
                s.session.redo();
                s.modal = None;
                s.pen_drag = false;
                s.press = None;
                s.status = drawing_cue(&s.session).unwrap_or_else(|| "Redo".into());
            }
            "cancel" => {
                reference::cancel(&mut s);
                s.status = "Canceled".into();
            }
            "select" | "pen" | "draw-straight" | "draw-curve" | "continue-drawing" => {
                s.session.cancel();
                s.modal = None;
                s.pen_drag = false;
                s.press = None;
                s.settings = false;
                if command == "select" {
                    s.tool = Tool::Select;
                    s.status = "Select: click / Shift+click; B box; Tab changes mode".into();
                } else {
                    s.tool = Tool::Pen;
                    s.drawing_method = match command {
                        "draw-straight" => DrawingMethod::Straight,
                        "draw-curve" => DrawingMethod::Curve,
                        "pen" => DrawingMethod::Pen,
                        _ => s.drawing_method,
                    };
                    let method = s.drawing_method;
                    if command == "continue-drawing" || s.session.check_continue_drawing().is_ok() {
                        s.session.begin_continue_drawing(method)?;
                        s.view.autofit = false;
                        s.status = drawing_cue(&s.session).unwrap();
                    } else {
                        s.status=match method{DrawingMethod::Pen=>"Pen: click points; drag handles · Enter finishes · Esc cancels",DrawingMethod::Straight=>"Straight: click endpoints · Enter finishes · Esc cancels",DrawingMethod::Curve=>"Curve: endpoint, first control, second control · Enter keeps confirmed input"}.into();
                    }
                }
            }
            "primitive-line" | "primitive-triangle" | "primitive-square" | "primitive-circle" => {
                use bezziator_core::primitives::Primitive;
                files::cancel_preview(&mut s);
                let kind = match command {
                    "primitive-line" => Primitive::Line,
                    "primitive-triangle" => Primitive::Triangle,
                    "primitive-square" => Primitive::Square,
                    _ => Primitive::Circle,
                };
                let (w, h) = s.view.last_size;
                let center =
                    view::to_document(&s, (f64::from(w.max(1)) / 2., f64::from(h.max(1)) / 2.))?;
                let size = if s.primitive_size > 0. {
                    s.primitive_size
                } else {
                    let sample = view::to_document(
                        &s,
                        (
                            f64::from(w.max(1)) / 2. + f64::from(w.min(h).max(1)) * 0.25,
                            f64::from(h.max(1)) / 2.,
                        ),
                    )?;
                    (sample.x - center.x).hypot(sample.y - center.y)
                };
                let edit = s.session.edit_mode();
                s.session.add_primitive(kind, center, size, edit)?;
                s.settings = false;
                s.tool = Tool::Select;
                s.view.autofit = false;
                s.status = "Primitive added · one undoable edit".into();
            }
            "finish" | "close-pen" => {
                s.pen_drag = false;
                s.press = None;
                let changed = if command == "close-pen" {
                    s.session.draw_close()?
                } else {
                    s.session.finish_draw(false)?
                };
                s.settings = false;
                s.status = drawing_cue(&s.session).unwrap_or_else(|| {
                    if changed {
                        "Stroke committed as one edit"
                    } else {
                        "No stroke changed"
                    }
                    .into()
                });
            }
            "mode" => {
                s.session.cancel();
                s.modal = None;
                let old = s.session.selection().clone();
                let selection = if s.session.edit_mode() {
                    Selection {
                        selected: old.edit_scope.iter().map(|id| Ref::Object(*id)).collect(),
                        active: old.edit_scope.first().map(|id| Ref::Object(*id)),
                        edit_scope: BTreeSet::new(),
                    }
                } else {
                    let scope = old
                        .selected
                        .iter()
                        .map(|r| r.object())
                        .filter(|id| s.session.document().check_editable(*id, false).is_ok())
                        .collect();
                    Selection {
                        selected: BTreeSet::new(),
                        active: None,
                        edit_scope: scope,
                    }
                };
                s.session.set_selection(selection)?;
                let edit = !s.session.edit_mode();
                s.session.set_edit_mode(edit)?;
                s.status = if s.session.edit_mode() {
                    "Edit Mode — only captured selected paths are editable"
                } else {
                    "Object Mode"
                }
                .into();
            }
            "all" | "none" => {
                s.session.cancel();
                s.modal = None;
                let mut selection = s.session.selection().clone();
                selection.selected = if command == "none" {
                    BTreeSet::new()
                } else {
                    view::eligible(&s).into_iter().collect()
                };
                selection.active = selection.selected.first().copied();
                s.session.set_selection(selection)?;
            }
            "box" => {
                s.box_select = true;
                s.status = "Box select: drag a rectangle; Shift adds".into();
            }
            command if utility_command(command).is_some() => {
                let (kind, axis) = utility_command(command).unwrap();
                let settings = utility_settings(&s, kind, axis);
                let seed = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_nanos() as u64)
                    ^ s.generation.rotate_left(17);
                s.session.begin_utility(settings, seed)?;
                s.modal = None;
                s.tool = Tool::Select;
                s.settings = false;
                s.view.autofit = false;
                s.press = None;
                s.pen_drag = false;
                s.box_start = None;
                s.box_select = false;
                s.status = refinement_cue(&s.session).unwrap();
            }
            "offset" => {
                let rebase = capture_invocation_pointer(&mut s, invocation_pointer);
                begin_offset_modal(&mut s, rebase)?;
                s.tool = Tool::Select;
                s.settings = false;
                s.view.autofit = false;
                s.press = None;
                s.pen_drag = false;
                s.box_start = None;
                s.box_select = false;
                s.status = refinement_cue(&s.session).unwrap();
            }
            "subdivide" | "simplify" => {
                let count = s.subdivision_count;
                let tolerance = s.simplify_tolerance;
                s.session.begin_refinement(
                    if command == "subdivide" {
                        RefinementKind::Subdivide
                    } else {
                        RefinementKind::Simplify
                    },
                    count,
                    tolerance,
                )?;
                s.modal = None;
                s.tool = Tool::Select;
                s.settings = false;
                s.view.autofit = false;
                s.press = None;
                s.pen_drag = false;
                s.box_start = None;
                s.box_select = false;
                s.status = refinement_cue(&s.session).unwrap();
            }
            "apply-refinement" => {
                if s.modal
                    .as_ref()
                    .is_some_and(|m| matches!(m.kind, Kind::Offset))
                {
                    let p = s.pointer;
                    let mods = s.pointer_modifiers;
                    update_modal(&mut s, p, mods);
                    if s.modal.as_ref().is_some_and(|m| m.invalid) {
                        return Err(Error("Complete a valid distance before confirming".into()));
                    }
                }
                let changed = s.session.confirm()?;
                s.modal = None;
                s.settings = false;
                s.press = None;
                s.status = if changed {
                    "Applied · one undo"
                } else {
                    "No change · unchanged"
                }
                .into();
            }
            "split-nodes" | "separate-selected" => {
                let changed = s
                    .session
                    .apply_partition(partition_command(command).unwrap())?;
                s.settings = false;
                s.press = None;
                s.pen_drag = false;
                s.box_start = None;
                s.box_select = false;
                s.status = if !changed {
                    "Already separate / no interior node cuts · unchanged".into()
                } else if command == "split-nodes" {
                    "Nodes split · one undo".into()
                } else {
                    "Pieces separated · one undo".into()
                };
            }
            command if connection_command(command).is_some() => {
                let action = connection_command(command).unwrap();
                let tolerance = s.delete_tolerance;
                let cross = s
                    .session
                    .selection()
                    .selected
                    .iter()
                    .filter_map(|r| match r {
                        Ref::Anchor(id, _) => Some(*id),
                        _ => None,
                    })
                    .collect::<BTreeSet<_>>()
                    .len()
                    > 1;
                let changed = s.session.apply_connection(action, tolerance)?;
                s.settings = false;
                s.press = None;
                s.pen_drag = false;
                s.box_start = None;
                s.box_select = false;
                s.status = if !changed {
                    "No geometry changed".into()
                } else {
                    match action{
                    ConnectionAction::ConnectEndpoints=>if cross {"Endpoints connected · recipient style/scaling adopted · one undo".into()}else{"Endpoints connected · one undo".into()},
                    ConnectionAction::MeanMerge=>"Selected node groups merged at arithmetic mean · one undo".into(),
                    ConnectionAction::DissolveNodes=>"Selected nodes dissolved with configured sampled refit tolerance · one undo".into(),
                }
                };
            }
            command if path_edit_command(command).is_some() => {
                let action = path_edit_command(command).unwrap();
                let tolerance = s.delete_tolerance;
                let report = s.session.apply_path_edit(action, tolerance)?;
                s.press = None;
                s.pen_drag = false;
                s.box_start = None;
                s.box_select = false;
                s.settings = false;
                let label = COMMANDS
                    .iter()
                    .find(|(id, _, _)| *id == command)
                    .map(|(_, label, _)| *label)
                    .unwrap_or("Topology edit");
                s.status = if !report.changed {
                    "No geometry changed".into()
                } else if report.fitted_spans > 0 {
                    format!(
                        "{label} · {} paths · sampled fit deviation {:.3e}u ({} spans) · one undo",
                        report.paths, report.sampled_deviation, report.fitted_spans
                    )
                } else {
                    format!("{label} · {} paths · one undo", report.paths)
                };
            }
            "rip-nodes"
            | "extrude-chains"
            | "extrude-lines"
            | "duplicate"
            | "extrude"
            | "extrude-endpoints"
            | "move"
            | "move-handles-angle"
            | "move-handles-length"
            | "rotate"
            | "scale"
            | "reshape-segments"
            | "slide-nodes"
            | "normal-nodes" => {
                if command == "rip-nodes" {
                    s.session.apply_partition(PartitionAction::RipNodes)?;
                } else if matches!(command, "extrude-chains" | "extrude-lines") {
                    s.session
                        .begin_construction(if command == "extrude-chains" {
                            ExtrusionKind::Chains
                        } else {
                            ExtrusionKind::NodeLines
                        })?;
                } else if command == "duplicate" {
                    s.session.begin_duplicate()?;
                } else if command == "extrude-endpoints" {
                    s.session.begin_extrude_selected()?;
                } else if command == "extrude" {
                    s.session.begin_extrude_context()?;
                } else if command == "reshape-segments" {
                    s.session.begin_selected_segment_reshape()?;
                } else if s.reference_adjust && matches!(command, "move" | "rotate" | "scale") {
                    s.session.begin_reference_transform()?;
                } else {
                    s.session.begin_transform()?;
                }
                let rebase_pointer = capture_invocation_pointer(&mut s, invocation_pointer);
                s.settings = false;
                s.view.autofit = false;
                s.pointer_epoch = s.pointer_epoch.wrapping_add(1);
                s.modal = Some(Modal {
                    move_basis: None,
                    kind: match command {
                        "reshape-segments" => Kind::Reshape,
                        "rotate" => Kind::Rotate,
                        "scale" => Kind::Scale,
                        _ => Kind::Move,
                    },
                    start: s.pointer,
                    numeric: NumericFields::default(),
                    anchor_constraint: match command {
                        "slide-nodes" => AnchorMoveConstraint::CurveSlide,
                        "normal-nodes" => AnchorMoveConstraint::LocalNormal,
                        _ => AnchorMoveConstraint::Free,
                    },
                    handle_constraint: match command {
                        "move-handles-angle" => HandleMoveConstraint::Angle,
                        "move-handles-length" => HandleMoveConstraint::Length,
                        _ => HandleMoveConstraint::Free,
                    },
                    axis: None,
                    drag: false,

                    invalid: false,
                    last: s.pointer,
                    rebase_pointer,
                    raw: (0., 0.),
                    angle: 0.,
                    factor: 1.,
                });
                s.status = format!(
                    "{command} · type signed value · X/Y axis · Enter confirms · Esc cancels"
                );
                if matches!(
                    command,
                    "move-handles-angle"
                        | "move-handles-length"
                        | "reshape-segments"
                        | "slide-nodes"
                        | "normal-nodes"
                ) {
                    let p = s.pointer;
                    update_modal(&mut s, p, gdk::ModifierType::empty());
                }
            }
            "match-handle-angle" | "match-handle-length" | "rotate-handles-15" => {
                let utility = match command {
                    "match-handle-angle" => HandleUtility::MatchAngle,
                    "match-handle-length" => HandleUtility::MatchLength,
                    _ => HandleUtility::Rotate15,
                };
                let changed = s.session.apply_handle_utility(utility)?;
                s.status = if changed {
                    "Handle utility applied · one undoable edit".into()
                } else {
                    "Handles unchanged".into()
                };
            }
            "free" | "vector" | "aligned" | "automatic" | "symmetrical" => {
                let mode = match command {
                    "vector" => HandleMode::Vector,
                    "aligned" | "symmetrical" => HandleMode::Aligned,
                    "automatic" => HandleMode::Automatic,
                    _ => HandleMode::Free,
                };
                s.session.set_handle_mode(mode, command == "symmetrical")?;
                s.status = format!("Handle mode: {command}");
            }
            "fit" => {
                s.frame_return = None;
                let width = ui.canvas.width();
                let height = ui.canvas.height();
                s.view.autofit = true;
                view::fit(&mut s, width, height);
            }
            "settings" => {
                prepare_inspector_toggle(&mut s)?;
                if ui.responsive.is_narrow() {
                    s.settings = !s.settings;
                } else {
                    s.inspector_visible = !s.inspector_visible;
                }
            }
            "back" => {
                s.settings = false;
            }
            "pan-left" | "pan-right" | "pan-up" | "pan-down" => {
                s.view.autofit = false;
                let (dx, dy) = match command {
                    "pan-left" => (40., 0.),
                    "pan-right" => (-40., 0.),
                    "pan-up" => (0., 40.),
                    _ => (0., -40.),
                };
                s.view.pan.0 += dx;
                s.view.pan.1 += dy;
            }
            "zoom-in" | "zoom-out" => {
                let p = s.pointer;
                let p = if s.pointer_motion.phase == pointer_capture::Phase::Locked {
                    s.pointer_motion.wrapped()
                } else {
                    p
                };
                zoom_with_modal(&mut s, p, if command == "zoom-in" { 1.2 } else { 1. / 1.2 });
            }
            "cursor-place" => s.cursor = view::to_document(&s, s.pointer)?,
            "cursor-origin" => s.cursor = Point::new(0., 0.)?,
            "cursor-center" => s.cursor = editing::document_center(s.session.document())?,
            "cursor-active" => {
                let mut settings = edit_settings(&s, None, false)?;
                settings.pivot = Pivot::Active;
                s.cursor = s.session.edit_context(&settings)?.pivot;
            }
            "move-values" | "rotate-value" | "scale-values" => {
                let kind = match command {
                    "rotate-value" => "rotate",
                    "scale-values" => "scale",
                    _ => "move",
                };
                let root = s
                    .session
                    .document()
                    .document_to_viewport()
                    .ok_or_else(|| Error("Viewport unresolved".into()))?;
                let parse = |i: usize, default: f64, axis: Axis| -> Result<f64> {
                    match editing::numeric(&ui.values[i].text(), kind, axis, root) {
                        Numeric::Empty => Ok(default),
                        Numeric::Valid(v) => Ok(v),
                        _ => Err(Error(
                            "Complete a valid numeric field with the allowed units".into(),
                        )),
                    }
                };
                let motion = match command {
                    "rotate-value" => Motion::Rotate {
                        degrees: parse(2, 0., Axis::Both)?,
                    },
                    "scale-values" => Motion::Scale {
                        x: parse(0, 1., Axis::X)?,
                        y: parse(1, 1., Axis::Y)?,
                    },
                    _ => Motion::Move {
                        x: parse(0, 0., Axis::X)?,
                        y: parse(1, 0., Axis::Y)?,
                    },
                };
                let settings = edit_settings(&s, None, true)?;
                s.session.begin_transform()?;
                if let Err(e) = s.session.preview_edit(motion, &settings) {
                    s.session.cancel();
                    return Err(e);
                }
                s.session.confirm()?;
                s.status = "Numeric edit committed".into();
            }
            _ => (),
        };
        Ok(())
    })();
    if let Err(e) = result {
        ui.state.borrow_mut().status = e.to_string();
    }
    refresh(ui);
    if utility_command(command).is_some()
        || partition_command(command).is_some()
        || connection_command(command).is_some()
        || path_edit_command(command).is_some()
        || visibility_action(command)
        || selection_action(command)
        || matches!(
            command,
            "offset"
                | "subdivide"
                | "simplify"
                | "apply-refinement"
                | "back"
                | "select"
                | "pen"
                | "draw-straight"
                | "draw-curve"
                | "continue-drawing"
                | "finish"
                | "close-pen"
                | "primitive-line"
                | "primitive-triangle"
                | "primitive-square"
                | "primitive-circle"
                | "mode"
                | "extrude-chains"
                | "extrude-lines"
                | "duplicate"
                | "extrude"
                | "extrude-endpoints"
                | "move"
                | "move-handles-angle"
                | "move-handles-length"
                | "reshape-segments"
                | "slide-nodes"
                | "normal-nodes"
                | "rotate"
                | "scale"
                | "box"
        )
    {
        ui.canvas.grab_focus();
    }
}
/// One decimal unit ABOVE the nearest seven-significant-digit scientific value.
/// Always conservative, including subnormals; a positive bound never displays zero.
fn display_bound(value: f64) -> String {
    if value == 0. {
        return "0".into();
    }
    let text = format!("{value:.6e}");
    let (mantissa, exponent) = text.split_once('e').unwrap();
    let mut digits = mantissa.replace('.', "").parse::<u32>().unwrap() + 1;
    let mut exponent = exponent.parse::<i32>().unwrap();
    if digits == 10_000_000 {
        digits = 1_000_000;
        exponent += 1;
    }
    let digits = digits.to_string();
    format!("{}.{}e{}", &digits[..1], &digits[1..], exponent)
}
fn convert_arcs(ui: &Rc<Ui>) {
    let tolerance = ui.state.borrow().arc_tolerance;
    let result = {
        let mut s = ui.state.borrow_mut();
        files::cancel_preview(&mut s);
        s.session.prepare_arc_conversion(tolerance)
    };
    let plan = match result {
        Ok(plan) => plan,
        Err(e) => {
            ui.state.borrow_mut().status = e.to_string();
            refresh(ui);
            return;
        }
    };
    if plan.report.arcs == 0 {
        ui.state.borrow_mut().status = "No arcs in the selected owning paths".into();
        refresh(ui);
        return;
    }
    let r = &plan.report;
    let detail = format!(
        "Optional shape-changing approximation: replace all {} native SVG arcs in {} selected owning paths with {} cubic segments. General elliptical arcs are not exactly ordinary cubics.\nMaximum centerline deviation ≤ {} document units (tolerance {}). This is not exact shape preservation.\nNo conversion is needed to edit line/cubic nodes away from arc endpoints or actual cubic handles. Native arc endpoints remain fixed in those edits.\nApproximation replaces arc parameters. Endpoints and retained IDs stay fixed; new nodes and touched arc sides become Free. Painted stroke/marker appearance can change.\nArc approximation tolerance (u) is under Imported paths. Cancel keeps exact source. Confirm makes one undoable approximation; Save is separate.",
        r.arcs,
        r.paths,
        r.cubics,
        display_bound(r.document_bound),
        tolerance
    );
    confirm_recovery(
        ui,
        "Approximate native arcs with cubics?",
        detail,
        "Arc conversion",
        "Arcs approximated with cubics · shape changed · one undo",
        move |session| session.commit_arc_conversion(plan),
    );
}
fn recover_modes(ui: &Rc<Ui>, normalize: bool) {
    let plan = {
        let mut s = ui.state.borrow_mut();
        files::cancel_preview(&mut s);
        s.session.prepare_node_modes(if normalize {
            NodeModeRecovery::Normalize
        } else {
            NodeModeRecovery::Free
        })
    };
    let plan = match plan {
        Ok(p) => p,
        Err(e) => {
            ui.state.borrow_mut().status = e.to_string();
            refresh(ui);
            return;
        }
    };
    if !plan.changed() {
        ui.state.borrow_mut().status = "No imported node modes need this conversion".into();
        refresh(ui);
        return;
    }
    let r = &plan.report;
    let detail = format!(
        "{} node pairs in {} paths.\n{}\nAnchor and chosen driver stay fixed; the active selected handle is the driver, otherwise Incoming.\nMaximum control displacement ≤ {} document units.\nCenterline deviation bound ≤ {} document units.\n{} foreign node modes remain guarded.\nThis is one undoable edit; Save is separate.",
        r.changes.len(),
        r.paths,
        if normalize {
            "Adopt imported smooth/symmetric behavior; the opposite controls may move."
        } else {
            "Discard imported node behavior and set both sides Free. Control coordinates stay unchanged."
        },
        display_bound(r.max_control_displacement),
        display_bound(r.curve_deviation_bound),
        r.remaining_foreign
    );
    confirm_recovery(
        ui,
        if normalize {
            "Normalize and adopt imported pairs?"
        } else {
            "Convert imported node modes to Free?"
        },
        detail,
        "Node-mode conversion",
        "Imported node modes converted · one undoable edit",
        move |session| session.commit_node_modes(plan),
    );
}
fn adopt_host(ui: &Rc<Ui>) {
    let plan = {
        let mut s = ui.state.borrow_mut();
        files::cancel_preview(&mut s);
        s.session.prepare_adopt_host_state()
    };
    let plan = match plan {
        Ok(p) => p,
        Err(e) => {
            ui.state.borrow_mut().status = e.to_string();
            refresh(ui);
            return;
        }
    };
    if !plan.changed() {
        ui.state.borrow_mut().status = "No stale private state needs adoption".into();
        refresh(ui);
        return;
    }
    let r = &plan.report;
    let detail = format!(
        "{} whole paths · {} current nodes.\nEach selected element targets its whole path, including unselected nodes.\nKeep current Inkscape geometry, node flags and session identities. No coordinates move.\nRetire old private IDs/modes; preserve the complete old payload and unknown extras as inactive archives.\n{} archives retained · {} bytes newly archived.\n{} paths gain fresh private state. In adopted paths, {} foreign node modes remain guarded.\nArchived payload stays opaque to relocation. One undoable edit; Save is separate.",
        r.paths,
        r.nodes,
        r.retained_archives,
        r.archived_bytes,
        r.authoritative_paths,
        r.remaining_foreign
    );
    ui.state.borrow_mut().adoption_details = Some(
        serde_json::json!({"paths":r.paths,"nodes":r.nodes,"archived_bytes":r.archived_bytes,"retained_archives":r.retained_archives,"authoritative_paths":r.authoritative_paths,"remaining_foreign":r.remaining_foreign,"details":r.details.iter().map(|d|serde_json::json!({"object":d.object.0.to_string(),"archive":d.archive,"retired_raw_bytes":d.retired_raw_bytes,"retained_archives":d.retained_archives,"remaining_foreign":d.remaining_foreign,"authored":d.authored})).collect::<Vec<_>>()}),
    );
    confirm_recovery(
        ui,
        "Adopt current Inkscape state?",
        detail,
        "State adoption",
        "Current Inkscape state adopted · one undoable edit",
        move |session| session.commit_adopt_host_state(plan),
    );
}
/// Both recovery commands use one confirmation/focus owner and immutable Session plans.
fn confirm_recovery(
    ui: &Rc<Ui>,
    title: &str,
    detail: String,
    label: &str,
    success: &str,
    commit: impl FnOnce(&mut Session) -> Result<bool> + 'static,
) {
    let Some(window) = ui.window.upgrade() else {
        return;
    };
    let focus = gtk::prelude::GtkWindowExt::focus(&window).map(|w| w.downgrade());
    {
        let mut s = ui.state.borrow_mut();
        s.recovery_busy = true;
        s.recovery_report = Some(detail.clone());
        s.status = format!("Confirm {label}");
    }
    refresh(ui);
    let ui = ui.clone();
    let title = title.to_string();
    let label = label.to_string();
    let success = success.to_string();
    glib::spawn_future_local(async move {
        let dialog = gtk::AlertDialog::builder()
            .message(&title)
            .detail(&detail)
            .modal(true)
            .build();
        dialog.set_buttons(&["Cancel", "Confirm"]);
        dialog.set_cancel_button(0);
        dialog.set_default_button(0);
        let choice = dialog.choose_future(Some(&window)).await;
        {
            let mut s = ui.state.borrow_mut();
            s.recovery_busy = false;
            s.status = match choice {
                Ok(1) => match commit(&mut s.session) {
                    Ok(true) => success,
                    Ok(false) => "No state change".into(),
                    Err(e) => e.to_string(),
                },
                Ok(_) => format!("{label} canceled"),
                Err(e) => format!("{label} confirmation ended: {e}"),
            };
        }
        refresh(&ui);
        if let Some(widget) = focus
            .and_then(|f| f.upgrade())
            .filter(|w| w.is_visible() && w.is_sensitive())
        {
            widget.grab_focus();
        } else {
            ui.canvas.grab_focus();
        }
    });
}
fn suspend_for_commands(ui: &Rc<Ui>, transient: bool) {
    if ui.state.borrow().session.drawing_points().is_some() {
        let mut s = ui.state.borrow_mut();
        s.drawing_command_ui = transient;
        s.pen_drag = false;
        s.press = None;
        let _ = s.session.discard_drawing_hover();
    } else {
        invoke(ui, "cancel");
    }
    pointer_capture::sync(ui);
}
fn command_popover(ui: &Rc<Ui>, ids: &[&str]) {
    suspend_for_commands(ui, false);
    let menu = gio::Menu::new();
    if ids.contains(&"delete-selection")
        || ids.contains(&"merge-mean")
        || ids.contains(&"separate-selected")
        || ids.contains(&"pivot-median")
        || ids.contains(&"cursor-origin")
    {
        menu.append(Some("Cancel"), Some("win.cancel"));
    }
    for (id, label, _) in COMMANDS {
        if ids.contains(id) {
            menu.append(Some(label), Some(&format!("win.{id}")));
        }
    }
    let popover = gtk::PopoverMenu::from_model(Some(&menu));
    popover.set_parent(&ui.canvas);
    let p = ui.state.borrow().pointer;
    popover.set_pointing_to(Some(&gdk::Rectangle::new(p.0 as i32, p.1 as i32, 1, 1)));
    let weak = Rc::downgrade(ui);
    popover.connect_closed(move |p| {
        let p = p.clone();
        let weak = weak.clone();
        glib::idle_add_local_once(move || {
            p.unparent();
            if let Some(ui) = weak.upgrade() {
                ui.state.borrow_mut().drawing_command_ui = false;
            }
            if let Some(ui) = weak.upgrade()
                && !ui.state.borrow().quadratics.busy()
                && !ui.state.borrow().compatibility_busy
                && !ui.state.borrow().recovery_busy
                && !ui.state.borrow().files.busy
            {
                ui.canvas.grab_focus();
            }
        });
    });
    popover.popup();
}
// Search owns drawing focus only until close/dispatch or genuine application deactivation.
fn end_drawing_command_focus(s: &mut Model, external: bool) {
    let owned = s.drawing_command_ui;
    s.drawing_command_ui = false;
    if external && owned && s.session.drawing_points().is_some() {
        files::cancel_preview(s);
        s.status = "Drawing canceled on application focus change".into();
    }
}
fn search(ui: &Rc<Ui>) {
    suspend_for_commands(ui, true);
    let Some(parent) = ui.window.upgrade() else {
        return;
    };
    let window = gtk::Window::builder()
        .title("Search commands")
        .accessible_role(gtk::AccessibleRole::Dialog)
        .destroy_with_parent(true)
        .transient_for(&parent)
        .modal(true)
        .default_width(460)
        .default_height(500)
        .build();
    let box_ = gtk::Box::new(gtk::Orientation::Vertical, 8);
    box_.set_margin_start(12);
    box_.set_margin_end(12);
    box_.set_margin_top(12);
    box_.set_margin_bottom(12);
    shell::dialog_header(&window, "Search commands");
    box_.add_css_class("suite-dialog-content");
    let entry = gtk::SearchEntry::new();
    entry.set_placeholder_text(Some("Search commands"));
    let list = gtk::ListBox::new();
    let scroll = gtk::ScrolledWindow::builder()
        .vexpand(true)
        .child(&list)
        .build();
    box_.append(&entry);
    box_.append(&scroll);
    window.set_child(Some(&box_));
    let weak_state = Rc::downgrade(&ui.state);
    let populate = move |list: &gtk::ListBox, text: &str| {
        while let Some(child) = list.first_child() {
            list.remove(&child);
        }
        for (id, label, key) in COMMANDS
            .iter()
            .filter(|(_, label, _)| label.to_lowercase().contains(&text.to_lowercase()))
        {
            let row = gtk::Label::new(Some(&format!("{label}    {key}")));
            row.set_xalign(0.);
            row.set_margin_top(7);
            row.set_margin_bottom(7);
            let reason = weak_state
                .upgrade()
                .and_then(|state| unavailable(&state.borrow(), id));
            if let Some(reason) = reason {
                row.set_sensitive(false);
                row.set_tooltip_text(Some(&reason));
            }
            list.append(&row);
        }
        if let Some(row) = list.row_at_index(0) {
            list.select_row(Some(&row));
        }
    };
    populate(&list, "");
    let list_clone = list.clone();
    entry.connect_search_changed(move |e| populate(&list_clone, &e.text()));
    let weak = Rc::downgrade(ui);
    let window_weak = window.downgrade();
    let entry_clone = entry.clone();
    list.connect_row_activated(move |_, row| {
        if let Some(ui) = weak.upgrade() {
            let query = entry_clone.text().to_lowercase();
            if let Some((id, _, _)) = COMMANDS
                .iter()
                .filter(|(_, label, _)| label.to_lowercase().contains(&query))
                .nth(row.index() as usize)
            {
                if let Some(window) = window_weak.upgrade() {
                    window.close();
                }
                invoke(&ui, id);
                if !ui.state.borrow().quadratics.busy()
                    && !ui.state.borrow().compatibility_busy
                    && !ui.state.borrow().recovery_busy
                    && !ui.state.borrow().files.busy
                {
                    ui.canvas.grab_focus();
                }
            }
        }
    });
    let list_clone = list.clone();
    entry.connect_activate(move |_| {
        if let Some(row) = list_clone.selected_row() {
            row.activate();
        }
    });
    let weak_window = window.downgrade();
    entry.connect_stop_search(move |_| {
        if let Some(w) = weak_window.upgrade() {
            w.close();
        }
    });
    let weak_ui = Rc::downgrade(ui);
    window.connect_close_request(move |_| {
        if let Some(ui) = weak_ui.upgrade() {
            end_drawing_command_focus(&mut ui.state.borrow_mut(), false);
            ui.canvas.grab_focus();
        }
        glib::Propagation::Proceed
    });
    let key = gtk::EventControllerKey::new();
    let weak_window = window.downgrade();
    key.connect_key_pressed(move |_, key, _, _| {
        if key == gdk::Key::Escape {
            if let Some(w) = weak_window.upgrade() {
                w.close();
            }
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    window.add_controller(key);
    let weak = Rc::downgrade(ui);
    window.connect_is_active_notify(move |w| {
        if !w.is_active()
            && w.is_visible()
            && let Some(ui) = weak.upgrade()
        {
            let mut s = ui.state.borrow_mut();
            end_drawing_command_focus(&mut s, true);
            drop(s);
            refresh(&ui);
        }
    });
    window.present();
    entry.grab_focus();
}
fn canvas_command_before_numeric(key: gdk::Key, mods: gdk::ModifierType) -> Option<&'static str> {
    if matches!(key, gdk::Key::d | gdk::Key::D)
        && mods.contains(gdk::ModifierType::SHIFT_MASK)
        && !mods.intersects(
            gdk::ModifierType::CONTROL_MASK
                | gdk::ModifierType::ALT_MASK
                | gdk::ModifierType::SUPER_MASK
                | gdk::ModifierType::META_MASK,
        )
    {
        return Some("duplicate");
    }
    if key == gdk::Key::F3
        && !mods.intersects(
            gdk::ModifierType::CONTROL_MASK
                | gdk::ModifierType::ALT_MASK
                | gdk::ModifierType::SUPER_MASK
                | gdk::ModifierType::META_MASK,
        )
    {
        Some("search")
    } else if matches!(key, gdk::Key::l | gdk::Key::L)
        && !mods.intersects(
            gdk::ModifierType::CONTROL_MASK
                | gdk::ModifierType::ALT_MASK
                | gdk::ModifierType::SUPER_MASK
                | gdk::ModifierType::META_MASK,
        )
    {
        Some(if mods.contains(gdk::ModifierType::SHIFT_MASK) {
            "deselect-linked"
        } else {
            "linked"
        })
    } else {
        None
    }
}
fn handle_move_key(
    key: gdk::Key,
    mods: gdk::ModifierType,
    kind: Kind,
    current: HandleMoveConstraint,
) -> Option<HandleMoveConstraint> {
    if !matches!(kind, Kind::Move)
        || !matches!(key, gdk::Key::g | gdk::Key::G)
        || mods.intersects(
            gdk::ModifierType::CONTROL_MASK
                | gdk::ModifierType::ALT_MASK
                | gdk::ModifierType::SUPER_MASK
                | gdk::ModifierType::META_MASK,
        )
    {
        return None;
    }
    let requested = if mods.contains(gdk::ModifierType::SHIFT_MASK) {
        HandleMoveConstraint::Length
    } else {
        HandleMoveConstraint::Angle
    };
    Some(if current == requested {
        HandleMoveConstraint::Free
    } else {
        requested
    })
}
fn anchor_move_key(
    key: gdk::Key,
    mods: gdk::ModifierType,
    kind: Kind,
    current: AnchorMoveConstraint,
) -> Option<AnchorMoveConstraint> {
    let handle = match current {
        AnchorMoveConstraint::Free => HandleMoveConstraint::Free,
        AnchorMoveConstraint::CurveSlide => HandleMoveConstraint::Angle,
        AnchorMoveConstraint::LocalNormal => HandleMoveConstraint::Length,
    };
    handle_move_key(key, mods, kind, handle).map(|lock| match lock {
        HandleMoveConstraint::Free => AnchorMoveConstraint::Free,
        HandleMoveConstraint::Angle => AnchorMoveConstraint::CurveSlide,
        HandleMoveConstraint::Length => AnchorMoveConstraint::LocalNormal,
    })
}
fn idle_topology_command(key: gdk::Key, mods: gdk::ModifierType) -> Option<&'static str> {
    (matches!(key, gdk::Key::e | gdk::Key::E)
        && !mods.intersects(
            gdk::ModifierType::SHIFT_MASK
                | gdk::ModifierType::CONTROL_MASK
                | gdk::ModifierType::ALT_MASK
                | gdk::ModifierType::SUPER_MASK
                | gdk::ModifierType::META_MASK,
        ))
    .then_some("extrude")
}
fn pivot_command(command: &str) -> Option<u32> {
    Some(match command {
        "pivot-median" => 0,
        "pivot-bounds" => 1,
        "pivot-active" => 2,
        "pivot-individual" => 3,
        "pivot-center" => 4,
        "pivot-cursor" => 5,
        _ => return None,
    })
}
fn proportional_modal(s: &Model) -> bool {
    s.modal.as_ref().is_some_and(|m| {
        matches!(m.kind, Kind::Move | Kind::Rotate | Kind::Scale)
            && m.anchor_constraint == AnchorMoveConstraint::Free
            && m.handle_constraint == HandleMoveConstraint::Free
    }) && !s.session.reference_transform_active()
        && !s.session.construction_move_active()
}
fn toggle_influence(s: &mut Model, command: &str) {
    if command == "proportional" {
        s.proportional = !s.proportional;
        s.status = format!(
            "Proportional editing {}",
            if s.proportional { "on" } else { "off" }
        );
    } else {
        s.connected = !s.connected;
        s.status = format!("Connected only {}", if s.connected { "on" } else { "off" });
    }
    if proportional_modal(s) {
        update_modal(s, s.pointer, s.pointer_modifiers);
    }
}
/// Only semantic modifiers matter: Caps Lock must not disable editing keys.
fn settings_key(key: gdk::Key, mods: gdk::ModifierType, idle: bool) -> Option<&'static str> {
    if mods.intersects(
        gdk::ModifierType::CONTROL_MASK
            | gdk::ModifierType::SUPER_MASK
            | gdk::ModifierType::META_MASK,
    ) {
        return None;
    }
    let alt = mods.contains(gdk::ModifierType::ALT_MASK);
    let shift = mods.contains(gdk::ModifierType::SHIFT_MASK);
    if matches!(key, gdk::Key::o | gdk::Key::O) && !shift {
        return Some(if alt { "connected" } else { "proportional" });
    }
    if !idle || alt {
        return None;
    }
    if matches!(key, gdk::Key::s | gdk::Key::S) && shift {
        return Some("cursor-menu");
    }
    if key == gdk::Key::period && !shift {
        return Some("pivot-menu");
    }
    if matches!(key, gdk::Key::i | gdk::Key::I) && !shift {
        return Some("offset");
    }
    None
}
fn offset_active(s: &Model) -> bool {
    s.session
        .refinement_feedback()
        .is_some_and(|f| f.kind == RefinementKind::Offset)
}
fn capture_invocation_pointer(s: &mut Model, point: Option<(f64, f64)>) -> bool {
    if let Some(point) = point {
        s.pointer = point;
        s.pointer_motion.absolute(point);
    }
    s.settings || point.is_none()
}
fn begin_offset_modal(s: &mut Model, rebase: bool) -> Result<()> {
    s.session
        .begin_offset(0., s.offset_tolerance, s.offset_cleanup)?;
    s.offset_distance = 0.;
    s.modal = None;
    resume_offset_modal(s, rebase);
    Ok(())
}
fn resume_offset_modal(s: &mut Model, rebase_pointer: bool) {
    if s.modal.is_none() && offset_active(s) {
        s.pointer_epoch = s.pointer_epoch.wrapping_add(1);
        s.modal = Some(Modal {
            kind: Kind::Offset,
            start: s.pointer,
            last: s.pointer,
            numeric: NumericFields::default(),
            handle_constraint: HandleMoveConstraint::Free,
            anchor_constraint: AnchorMoveConstraint::Free,
            axis: None,
            drag: false,
            invalid: false,
            rebase_pointer,
            raw: (0., 0.),
            move_basis: None,
            angle: 0.,
            // Scalar baseline; retained across pointer rebasing after Settings.
            factor: s.offset_distance,
        });
    }
}
fn key_event(ui: &Rc<Ui>, key: gdk::Key, mods: gdk::ModifierType) -> glib::Propagation {
    if ui.state.borrow().reference_busy
        || ui.state.borrow().files.blocks_edits
        || ui.state.borrow().recovery_busy
        || ui.state.borrow().quadratics.busy()
        || ui.state.borrow().compatibility_busy
    {
        return glib::Propagation::Proceed;
    }
    {
        let mut s = ui.state.borrow_mut();
        if key != gdk::Key::Escape {
            flush_pending_move(&mut s);
        }
        resume_offset_modal(&mut s, true);
    }
    let setting = {
        let s = ui.state.borrow();
        settings_key(key, mods, !s.session.operation_active())
    };
    if let Some(command) = setting {
        invoke(ui, command);
        return glib::Propagation::Stop;
    }
    if offset_active(&ui.state.borrow())
        && matches!(key, gdk::Key::n | gdk::Key::N)
        && !mods.intersects(
            gdk::ModifierType::SHIFT_MASK
                | gdk::ModifierType::CONTROL_MASK
                | gdk::ModifierType::ALT_MASK
                | gdk::ModifierType::SUPER_MASK
                | gdk::ModifierType::META_MASK,
        )
    {
        invoke(ui, "settings");
        return glib::Propagation::Stop;
    }
    let show_delete = {
        let s = ui.state.borrow();
        delete_menu_key(
            key,
            mods,
            s.modal.is_some(),
            s.session.drawing_points().is_some(),
        )
    };
    if show_delete {
        invoke(ui, "delete-menu");
        return glib::Propagation::Stop;
    }
    let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
    let shift = mods.contains(gdk::ModifierType::SHIFT_MASK);
    if ctrl && matches!(key, gdk::Key::z | gdk::Key::Z | gdk::Key::y | gdk::Key::Y) {
        invoke(
            ui,
            if shift || matches!(key, gdk::Key::y | gdk::Key::Y) {
                "redo"
            } else {
                "undo"
            },
        );
        return glib::Propagation::Stop;
    }
    if key == gdk::Key::F4 {
        invoke(ui, "read-selection");
        return glib::Propagation::Stop;
    }
    if key == gdk::Key::Escape {
        invoke(ui, "cancel");
        return glib::Propagation::Stop;
    }
    let visibility_command = {
        let s = ui.state.borrow();
        visibility_key(key, mods, s.modal.is_some())
    };
    if let Some(command) = visibility_command {
        invoke(ui, command);
        return glib::Propagation::Stop;
    }
    if let Some(command) = canvas_command_before_numeric(key, mods) {
        invoke(ui, command);
        return glib::Propagation::Stop;
    }
    if key == gdk::Key::Return || key == gdk::Key::KP_Enter {
        if ui.state.borrow().session.drawing_points().is_some() {
            invoke(ui, "finish");
        } else if ui.state.borrow().session.refinement_feedback().is_some() {
            invoke(ui, "apply-refinement");
        } else {
            let mut s = ui.state.borrow_mut();
            if s.modal.is_some() {
                let p = s.pointer;
                update_modal(&mut s, p, mods);
                if s.modal.as_ref().is_some_and(|m| m.invalid) {
                    s.status = "Complete a valid value before confirming".into();
                } else {
                    match s.session.confirm() {
                        Ok(_) => {
                            s.modal = None;
                            s.status = "Confirmed".into();
                        }
                        Err(e) => s.status = e.to_string(),
                    }
                }
            }
            drop(s);
            refresh(ui);
        }
        return glib::Propagation::Stop;
    }
    if ctrl && !matches!(key, gdk::Key::Control_L | gdk::Key::Control_R) {
        return glib::Propagation::Proceed;
    }
    let lock = ui
        .state
        .borrow()
        .modal
        .as_ref()
        .and_then(|m| handle_move_key(key, mods, m.kind, m.handle_constraint));
    if let Some(lock) = lock {
        let mut s = ui.state.borrow_mut();
        if s.session.reference_transform_active() {
            s.status = "Reference Move · use X/Y axes; node/handle constraints do not apply".into();
        } else if s.session.construction_move_active() {
            s.status =
                "Construction Move keeps its base fixed; G/Shift+G constraints are unavailable"
                    .into();
        } else if s.session.check_anchor_move_constraint().is_ok() {
            let m = s.modal.as_mut().unwrap();
            m.anchor_constraint = anchor_move_key(key, mods, m.kind, m.anchor_constraint).unwrap();
            m.handle_constraint = HandleMoveConstraint::Free;
            let p = s.pointer;
            let mut input_mods = mods;
            input_mods.remove(gdk::ModifierType::SHIFT_MASK);
            update_modal(&mut s, p, input_mods);
        } else {
            match s.session.check_handle_move_constraint(){
            Ok(())=>{let m=s.modal.as_mut().unwrap();m.handle_constraint=lock;m.anchor_constraint=AnchorMoveConstraint::Free;let p=s.pointer;let mut input_mods=mods;input_mods.remove(gdk::ModifierType::SHIFT_MASK);update_modal(&mut s,p,input_mods);},
            Err(_)=>s.status="Ordinary Move unchanged: select only nodes or only actual handles for constraints".into(),
        }
        }
        drop(s);
        refresh(ui);
        return glib::Propagation::Stop;
    }
    if ui.state.borrow().modal.is_some() {
        let mut s = ui.state.borrow_mut();
        let modal = s.modal.as_mut().unwrap();
        if key == gdk::Key::Tab || key == gdk::Key::ISO_Left_Tab {
            if !matches!(modal.kind, Kind::Rotate | Kind::Offset) {
                modal.numeric.tab();
            }
        } else if matches!(key, gdk::Key::x | gdk::Key::X | gdk::Key::y | gdk::Key::Y)
            && !matches!(modal.kind, Kind::Offset)
            && !modal.numeric.current().ends_with('p')
        {
            modal.axis = Some(if matches!(key, gdk::Key::x | gdk::Key::X) {
                'X'
            } else {
                'Y'
            });
        } else if key == gdk::Key::BackSpace {
            modal.numeric.backspace();
        } else if let Some(c) = key.to_unicode() {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '-') {
                modal.numeric.push(c);
            } else {
                return glib::Propagation::Proceed;
            }
        }
        let pointer = s.pointer;
        update_modal(&mut s, pointer, mods);
        drop(s);
        refresh(ui);
        return glib::Propagation::Stop;
    }
    if ctrl
        || mods.contains(gdk::ModifierType::ALT_MASK) && !matches!(key, gdk::Key::a | gdk::Key::A)
    {
        return glib::Propagation::Proceed;
    }
    let command = if ctrl && matches!(key, gdk::Key::z | gdk::Key::Z) {
        Some(if shift { "redo" } else { "undo" })
    } else if let Some(command) = partition_key(key, mods) {
        Some(command)
    } else if let Some(command) = connection_key(key, mods) {
        Some(command)
    } else if let Some(command) = idle_topology_command(key, mods) {
        Some(command)
    } else {
        match key {
            gdk::Key::Page_Down => Some("next-element"),
            gdk::Key::Page_Up => Some("previous-element"),
            gdk::Key::F4 => Some("read-selection"),
            gdk::Key::Tab => Some("mode"),
            gdk::Key::g | gdk::Key::G => Some("move"),
            gdk::Key::r | gdk::Key::R => Some("rotate"),
            gdk::Key::s | gdk::Key::S => Some("scale"),
            gdk::Key::a | gdk::Key::A => Some(if mods.contains(gdk::ModifierType::ALT_MASK) {
                "none"
            } else {
                "all"
            }),
            gdk::Key::b | gdk::Key::B => Some("box"),
            gdk::Key::n | gdk::Key::N => Some("settings"),
            gdk::Key::v | gdk::Key::V => Some("handle-menu"),
            gdk::Key::Left => Some("pan-left"),
            gdk::Key::Right => Some("pan-right"),
            gdk::Key::Up => Some("pan-up"),
            gdk::Key::Down => Some("pan-down"),
            gdk::Key::plus | gdk::Key::equal => Some("zoom-in"),
            gdk::Key::minus => Some("zoom-out"),
            gdk::Key::F3 => Some("search"),
            gdk::Key::Home => Some("fit"),
            _ => None,
        }
    };
    if let Some(command) = command {
        invoke(ui, command);
        glib::Propagation::Stop
    } else {
        glib::Propagation::Proceed
    }
}
fn edit_settings(s: &Model, axis: Option<char>, numeric: bool) -> Result<EditSettings> {
    let root = s
        .session
        .document()
        .document_to_viewport()
        .ok_or_else(|| Error("Viewport mapping unresolved".into()))?;
    let zoom = Affine::<Viewport, Viewport>::new([
        s.view.zoom,
        0.,
        0.,
        s.view.zoom,
        s.view.pan.0,
        s.view.pan.1,
    ])?;
    Ok(EditSettings {
        pivot: match s.pivot {
            1 => Pivot::Bounds,
            2 => Pivot::Active,
            3 => Pivot::Individual,
            4 => Pivot::DocumentCenter,
            5 => Pivot::Cursor,
            _ => Pivot::Median,
        },
        cursor: s.cursor,
        axis: match axis {
            Some('X') => Axis::X,
            Some('Y') => Axis::Y,
            _ => Axis::Both,
        },
        snap: s.snap,
        grid: 10.,
        screen: root.then(zoom)?,
        proportional: s.proportional && s.session.has_proportional_seeds().unwrap_or(false),
        connected: s.connected,
        radius: s.radius,
        falloff: match s.falloff {
            1 => Falloff::Linear,
            2 => Falloff::Constant,
            _ => Falloff::Smooth,
        },
        numeric,
        slide_tolerance: s.slide_tolerance,
        excluded_refs: s
            .cache
            .as_ref()
            .map(|r| r.limited.iter().map(|id| Ref::Object(*id)).collect())
            .unwrap_or_default(),
        anchor_move_constraint: s
            .modal
            .as_ref()
            .map_or(AnchorMoveConstraint::Free, |m| m.anchor_constraint),
        handle_move_constraint: s
            .modal
            .as_ref()
            .map_or(HandleMoveConstraint::Free, |m| m.handle_constraint),
    })
}
fn number(n: f64) -> String {
    if n != 0. && (n.abs() < 0.001 || n.abs() >= 100_000.) {
        format!("{n:.4e}")
    } else {
        let s = format!("{n:.3}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}
fn motion_readout(ctx: &editing::Context) -> String {
    if let Some(a) = ctx.angles {
        return format!(
            "Rotate ref {}° · final {}° · Δ{}°",
            number(a.reference),
            number(a.final_angle),
            number(a.delta)
        );
    }
    match ctx.resolved {
        Some(Motion::Move { x, y }) => format!(
            "Move{} ΔX {} u · ΔY {} u{}",
            match ctx.handle_move_constraint {
                HandleMoveConstraint::Angle => " · Angle locked",
                HandleMoveConstraint::Length => " · Length locked",
                HandleMoveConstraint::Free => "",
            },
            number(x),
            number(y),
            ctx.handle_notice
                .map_or(String::new(), |notice| format!(" · {notice}"))
        ),
        Some(Motion::Scale { x, y }) => format!("Scale X {} × · Y {} ×", number(x), number(y)),
        Some(Motion::Rotate { degrees }) => {
            format!("Rotate Δ{}° · reference undefined", number(degrees))
        }
        None => String::new(),
    }
}
fn pointer_scroll(ui: &Rc<Ui>, dy: f64, mods: gdk::ModifierType) {
    flush_pending_move(&mut ui.state.borrow_mut());
    pointer_capture::sync(ui);
    let mut s = ui.state.borrow_mut();
    if s.modal.as_ref().is_some_and(|m| {
        !matches!(m.kind, Kind::Reshape | Kind::Offset)
            && m.anchor_constraint == AnchorMoveConstraint::Free
    }) && !s.session.reference_transform_active()
        && s.proportional
        && s.session.has_proportional_seeds().unwrap_or(false)
    {
        s.radius = (s.radius * (-dy * 0.15).exp()).clamp(0.01, 1e6);
        let p = s.pointer;
        update_modal(&mut s, p, mods);
    } else {
        let p = if s.pointer_motion.phase == pointer_capture::Phase::Locked {
            s.pointer_motion.wrapped()
        } else {
            s.pointer
        };
        zoom_with_modal(&mut s, p, (-dy * 0.12).exp());
    }
    drop(s);
    refresh(ui);
}
fn zoom_with_modal(s: &mut Model, anchor: (f64, f64), factor: f64) {
    let start = s
        .modal
        .as_ref()
        .and_then(|m| view::to_document(s, m.start).ok());
    s.view.zoom_at(anchor, factor);
    if let Some(start) = start.and_then(|p| view::screen(s, p).ok())
        && let Some(m) = s.modal.as_mut()
    {
        m.start = start;
        m.last = s.pointer;
    }
}
/// Accumulate every Move sample and precision epoch; source preparation is once per frame.
/// Rotate and other path-dependent tools keep their existing ordered update path.
fn queue_move_sample(s: &mut Model, point: (f64, f64), mods: gdk::ModifierType) -> Result<bool> {
    if !s
        .modal
        .as_ref()
        .is_some_and(|m| matches!(m.kind, Kind::Move))
        || !s.session.operation_active()
    {
        return Ok(false);
    }
    let root = s
        .session
        .document()
        .document_to_viewport()
        .ok_or_else(|| Error("Viewport unresolved".into()))?;
    let inverse = root.inverse()?.values();
    let linear = [
        inverse[0] / s.view.zoom,
        inverse[1] / s.view.zoom,
        inverse[2] / s.view.zoom,
        inverse[3] / s.view.zoom,
    ];
    let precision = if mods.contains(gdk::ModifierType::SHIFT_MASK) {
        0.1
    } else {
        1.
    };
    let modal = s.modal.as_mut().unwrap();
    modal.rebase_pointer(point);
    modal.raw = modal.move_delta(point, linear, precision)?;
    modal.last = point;
    s.pointer = point;
    s.pending_move = Some((mods, s.pointer_epoch));
    Ok(true)
}
fn flush_pending_move(s: &mut Model) -> bool {
    let Some((mods, epoch)) = s.pending_move.take() else {
        return false;
    };
    if epoch != s.pointer_epoch
        || !s
            .modal
            .as_ref()
            .is_some_and(|m| matches!(m.kind, Kind::Move))
        || !s.session.operation_active()
    {
        return false;
    }
    update_modal(s, s.pointer, mods);
    true
}
fn update_modal(s: &mut Model, pointer: (f64, f64), mods: gdk::ModifierType) {
    s.pending_move = None;
    let Some(modal) = s.modal.clone() else { return };
    let result = (|| -> Result<()> {
        let start = view::to_document(s, modal.start)?;
        let previous = view::to_document(s, modal.last)?;
        let point = view::to_document(s, pointer)?;
        let precision = if mods.contains(gdk::ModifierType::SHIFT_MASK) {
            0.1
        } else {
            1.
        };
        let mut settings = edit_settings(s, modal.axis, !modal.numeric.is_empty())?;
        settings.snap ^= mods.contains(gdk::ModifierType::CONTROL_MASK);
        let root = s
            .session
            .document()
            .document_to_viewport()
            .ok_or_else(|| Error("Viewport unresolved".into()))?;
        let inverse = root.inverse()?.values();
        let linear = [
            inverse[0] / s.view.zoom,
            inverse[1] / s.view.zoom,
            inverse[2] / s.view.zoom,
            inverse[3] / s.view.zoom,
        ];
        let raw = if matches!(modal.kind, Kind::Offset) && modal.rebase_pointer {
            modal.raw
        } else {
            s.modal
                .as_mut()
                .unwrap()
                .move_delta(pointer, linear, precision)?
        };
        if matches!(modal.kind, Kind::Offset) {
            if let Some(m) = s.modal.as_mut() {
                m.raw = raw;
                m.last = pointer;
            }
            let amount = match editing::numeric(modal.numeric.current(), "move", Axis::X, root) {
                Numeric::Empty => modal.factor + raw.0,
                Numeric::Valid(amount) => amount,
                Numeric::Incomplete => {
                    return Err(Error(format!(
                        "Offset · {} · complete signed distance",
                        modal.numeric.readout()
                    )));
                }
                Numeric::Invalid(reason) => {
                    return Err(Error(format!(
                        "Offset · {} · {reason}",
                        modal.numeric.readout()
                    )));
                }
            };
            s.offset_distance = amount;
            s.session
                .preview_offset(amount, s.offset_tolerance, s.offset_cleanup)?;
            s.status = refinement_cue(&s.session).unwrap();
            if !modal.numeric.is_empty() {
                s.status = format!("{} · input {}", s.status, modal.numeric.readout());
            }
            return Ok(());
        }
        if s.session.reference_transform_active() {
            let pose = s
                .session
                .document()
                .reference_image()?
                .ok_or_else(|| Error("No tracing reference".into()))?
                .pose;
            let pivot = Point::new(pose.cx, pose.cy)?;
            let angle = modal.angle
                + (((point.y - pivot.y).atan2(point.x - pivot.x)
                    - (previous.y - pivot.y).atan2(previous.x - pivot.x)
                    + std::f64::consts::PI)
                    .rem_euclid(std::f64::consts::TAU)
                    - std::f64::consts::PI)
                    .to_degrees()
                    * precision;
            let factor = modal.factor
                + (point.x - previous.x) / (start.x - pivot.x).hypot(start.y - pivot.y).max(10.)
                    * precision;
            if let Some(m) = s.modal.as_mut() {
                m.raw = raw;
                m.last = pointer;
                m.angle = angle;
                m.factor = factor;
            }
            let motion = match modal.kind {
                Kind::Move => Motion::Move { x: raw.0, y: raw.1 },
                Kind::Rotate => Motion::Rotate { degrees: angle },
                Kind::Scale => Motion::Scale {
                    x: factor,
                    y: factor,
                },
                Kind::Reshape | Kind::Offset => {
                    return Err(Error("Reference cannot reshape or offset".into()));
                }
            };
            let motion = modal.numeric.motion(
                motion,
                if matches!(modal.kind, Kind::Scale) {
                    Axis::Both
                } else {
                    settings.axis
                },
                root,
            )?;
            let request = match motion {
                Motion::Move { x, y } => bezziator_session::Transform::Move {
                    x: if settings.axis == Axis::Y { 0. } else { x },
                    y: if settings.axis == Axis::X { 0. } else { y },
                },
                Motion::Rotate { degrees } => {
                    bezziator_session::Transform::Rotate { degrees, pivot }
                }
                Motion::Scale { x, y } => bezziator_session::Transform::Scale { x, y, pivot },
            };
            s.session.preview_reference_transform(request)?;
            s.status = format!(
                "Reference · {} · Enter / Esc",
                match motion {
                    Motion::Move { x, y } => format!(
                        "ΔX {} · ΔY {} u",
                        number(if settings.axis == Axis::Y { 0. } else { x }),
                        number(if settings.axis == Axis::X { 0. } else { y })
                    ),
                    Motion::Rotate { degrees } => format!("{}°", number(degrees)),
                    Motion::Scale { x, .. } => format!("scale {}", number(x)),
                }
            );
            return Ok(());
        }
        if matches!(modal.kind, Kind::Reshape) {
            if let Some(m) = s.modal.as_mut() {
                m.raw = raw;
                m.last = pointer;
            }
            let Motion::Move { x, y } =
                modal
                    .numeric
                    .motion(Motion::Move { x: raw.0, y: raw.1 }, settings.axis, root)?
            else {
                unreachable!()
            };
            let x = if settings.axis == Axis::Y { 0. } else { x };
            let y = if settings.axis == Axis::X { 0. } else { y };
            let (x, y) = s.session.preview_segment_reshape(x, y)?;
            s.status = format!(
                "Reshape · fixed endpoints · ΔX {} u · ΔY {} u · Enter / Esc",
                number(x),
                number(y)
            );
            return Ok(());
        }
        if matches!(modal.kind, Kind::Move) && modal.anchor_constraint != AnchorMoveConstraint::Free
        {
            if let Some(m) = s.modal.as_mut() {
                m.raw = raw;
                m.last = pointer;
            }
            settings.snap = false;
            settings.proportional = false;
            let motion =
                modal
                    .numeric
                    .motion(Motion::Move { x: raw.0, y: raw.1 }, settings.axis, root)?;
            let ctx = s.session.preview_edit(motion, &settings)?;
            let Some(Motion::Move { x, y }) = ctx.resolved else {
                unreachable!()
            };
            let label = if modal.anchor_constraint == AnchorMoveConstraint::CurveSlide {
                "Curve Slide"
            } else {
                "Local Normal"
            };
            let fit = if modal.anchor_constraint == AnchorMoveConstraint::CurveSlide {
                format!(
                    " · sampled fit {} / {} u",
                    number(ctx.slide_estimate),
                    number(settings.slide_tolerance)
                )
            } else {
                String::new()
            };
            let notice = ctx
                .handle_notice
                .map_or(String::new(), |s| format!(" · {s}"));
            s.status = format!(
                "{label} · ΔX {} u · ΔY {} u{fit}{notice} · Enter / Esc",
                number(x),
                number(y)
            );
            return Ok(());
        }
        let pivot = s.session.edit_context(&settings)?.pivot;
        let angle = modal.angle
            + (((point.y - pivot.y).atan2(point.x - pivot.x)
                - (previous.y - pivot.y).atan2(previous.x - pivot.x)
                + std::f64::consts::PI)
                .rem_euclid(std::f64::consts::TAU)
                - std::f64::consts::PI)
                .to_degrees()
                * precision;
        let factor = modal.factor
            + (point.x - previous.x) / (start.x - pivot.x).hypot(start.y - pivot.y).max(10.)
                * precision;
        if let Some(m) = s.modal.as_mut() {
            m.raw = raw;
            m.last = pointer;
            m.angle = angle;
            m.factor = factor;
        }
        let motion = match modal.kind {
            Kind::Move | Kind::Reshape | Kind::Offset => {
                let x = raw.0;
                Motion::Move { x, y: raw.1 }
            }
            Kind::Rotate => Motion::Rotate { degrees: angle },
            Kind::Scale => Motion::Scale {
                x: factor,
                y: factor,
            },
        };
        let motion = modal.numeric.motion(motion, settings.axis, root)?;
        let resolved = s.session.preview_edit(motion, &settings)?;
        s.status = format!(
            "{} · {:?} · {:?} pivot · snap {} · {} · Enter / Esc",
            motion_readout(&resolved),
            settings.axis,
            settings.pivot,
            if settings.snap { "on" } else { "off" },
            if settings.proportional {
                format!(
                    "{} r {} u",
                    if settings.connected {
                        "connected"
                    } else {
                        "ordinary"
                    },
                    number(settings.radius)
                )
            } else {
                "selected targets only".into()
            }
        );
        Ok(())
    })();
    if let Err(e) = result {
        s.session.invalidate_preview(e.clone());
        s.status = e.to_string();
        if let Some(m) = s.modal.as_mut() {
            m.invalid = true;
        }
    } else if let Some(m) = s.modal.as_mut() {
        m.invalid = false;
    }
}

fn ctrl_route_target(edit: bool, mods: gdk::ModifierType, picks: &[(Ref, f64)]) -> Option<Ref> {
    if edit && mods.contains(gdk::ModifierType::CONTROL_MASK) {
        picks
            .iter()
            .find(|(r, _)| matches!(r, Ref::Anchor(..)))
            .map(|(r, _)| *r)
    } else {
        None
    }
}
fn cycle_reference(
    s: &mut Model,
    picks: &[(Ref, f64)],
    point: (f64, f64),
    mods: gdk::ModifierType,
) -> Option<Ref> {
    let refs = picks.iter().map(|p| p.0).collect::<Vec<_>>();
    if refs.is_empty() {
        return None;
    }
    if refs == s.cycle && (point.0 - s.last_click.0).hypot(point.1 - s.last_click.1) < 4. {
        if mods.contains(gdk::ModifierType::ALT_MASK) {
            s.cycle_index = (s.cycle_index + 1) % refs.len();
        }
    } else {
        s.cycle = refs;
        s.cycle_index = 0;
    }
    s.last_click = point;
    Some(s.cycle[s.cycle_index])
}
fn select_reference(s: &mut Model, reference: Ref, shift: bool) -> Result<()> {
    let mut selection = s.session.selection().clone();
    if shift {
        if !selection.selected.insert(reference) {
            selection.selected.remove(&reference);
        }
    } else if !selection.selected.contains(&reference) {
        selection.selected.clear();
        selection.selected.insert(reference);
    }
    selection.active = Some(reference);
    s.session.set_selection(selection)
}
fn select_picked_reference(
    s: &mut Model,
    picks: &[(Ref, f64)],
    point: (f64, f64),
    mods: gdk::ModifierType,
) -> Result<Option<Ref>> {
    let Some(reference) = cycle_reference(s, picks, point, mods) else {
        return Ok(None);
    };
    select_reference(s, reference, mods.contains(gdk::ModifierType::SHIFT_MASK))?;
    Ok(Some(reference))
}
fn pointer_press(ui: &Rc<Ui>, button: u32, x: f64, y: f64, mods: gdk::ModifierType) {
    pointer_capture::sync(ui);
    let (x, y) = ui.state.borrow().pointer_motion.event_point((x, y));
    if ui.state.borrow().reference_busy
        || ui.state.borrow().files.blocks_edits
        || ui.state.borrow().recovery_busy
        || ui.state.borrow().quadratics.busy()
        || ui.state.borrow().compatibility_busy
    {
        return;
    }
    let mut s = ui.state.borrow_mut();
    s.pointer = (x, y);
    if button == 2 {
        s.pan = Some((x, y, s.view.pan.0, s.view.pan.1));
    } else if button == 3 {
        s.press = None;
        if mods.contains(gdk::ModifierType::SHIFT_MASK) && !s.session.operation_active() {
            match view::to_document(&s, (x, y)) {
                Ok(p) => {
                    s.cursor = p;
                    s.status = "2D cursor placed".into();
                }
                Err(e) => s.status = e.to_string(),
            }
            drop(s);
            refresh(ui);
            return;
        }
        if s.session.operation_active() {
            s.session.cancel();
            s.modal = None;
            s.pen_drag = false;
            s.box_select = false;
            s.box_start = None;
            s.status = "Canceled".into();
        } else {
            drop(s);
            let menu = gio::Menu::new();
            for &(id, label, _) in COMMANDS {
                menu.append(Some(label), Some(&format!("win.{id}")));
            }
            let popover = gtk::PopoverMenu::from_model(Some(&menu));
            popover.set_parent(&ui.canvas);
            popover.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
            popover.connect_closed(|p| {
                let p = p.clone();
                glib::idle_add_local_once(move || p.unparent());
            });
            popover.popup();
            refresh(ui);
            return;
        }
    } else if button == 1 {
        if s.session.refinement_feedback().is_some() {
            drop(s);
            invoke(ui, "apply-refinement");
            return;
        }
        if s.modal.is_some() {
            update_modal(&mut s, (x, y), mods);
            if s.modal.as_ref().is_some_and(|m| m.invalid) {
                s.status = "Complete a valid value before confirming".into();
            } else {
                match s.session.confirm() {
                    Ok(_) => {
                        s.modal = None;
                        s.status = "Confirmed".into();
                    }
                    Err(e) => s.status = e.to_string(),
                }
            }
        } else if s.reference_adjust {
            s.status = "Adjust reference · G / R / S · paths unchanged".into();
        } else if s.tool == Tool::Pen {
            let result = (|| -> Result<()> {
                let p = view::to_document(&s, (x, y))?;
                let close = s
                    .session
                    .drawing_close_point()
                    .and_then(|p| view::screen(&s, p).ok())
                    .is_some_and(|p| (p.0 - x).hypot(p.1 - y) <= 9.);
                if close {
                    s.session.draw_close()?;
                    s.pen_drag = false;
                } else if s.session.drawing_points().is_some() {
                    s.session.draw_place(p)?;
                    s.pen_drag = s
                        .session
                        .drawing_feedback()
                        .is_some_and(|f| f.method == DrawingMethod::Pen);
                } else {
                    let edit = s.session.edit_mode();
                    let method = s.drawing_method;
                    s.session.begin_draw_method(p, edit, method)?;
                    s.pen_drag = method == DrawingMethod::Pen;
                }
                s.view.autofit = false;
                if s.pen_drag {
                    s.pointer_epoch = s.pointer_epoch.wrapping_add(1);
                }
                s.status = drawing_cue(&s.session)
                    .unwrap_or_else(|| "Stroke committed as one edit".into());
                Ok(())
            })();
            if let Err(e) = result {
                s.status = e.to_string();
            }
        } else if s.box_select {
            s.box_start = Some((x, y));
            s.box_add = mods.contains(gdk::ModifierType::SHIFT_MASK);
        } else {
            let picks = view::pick(&s, (x, y));
            if let Some(reference) = ctrl_route_target(s.session.edit_mode(), mods, &picks) {
                s.press = None;
                let allowed = view::selection_objects(&s);
                match s.session.apply_selection_command(
                    SelectionCommand::RouteTo { target: reference },
                    &allowed,
                ) {
                    Ok(_) => {
                        s.status =
                            "Selected shortest anchor route · click another anchor to continue"
                                .into()
                    }
                    Err(e) => s.status = e.to_string(),
                };
                drop(s);
                refresh(ui);
                return;
            }
            if !picks.is_empty() {
                let reference = match select_picked_reference(&mut s, &picks, (x, y), mods) {
                    Ok(Some(r)) => r,
                    Ok(None) => return,
                    Err(e) => {
                        s.status = e.to_string();
                        drop(s);
                        refresh(ui);
                        return;
                    }
                };
                let reshape = if s.session.edit_mode() && matches!(reference, Ref::Segment(..)) {
                    match view::segment_parameter(&s, reference, (x, y)) {
                        Ok(t) => Some((reference, t)),
                        Err(e) => {
                            s.status = e.to_string();
                            drop(s);
                            refresh(ui);
                            return;
                        }
                    }
                } else {
                    None
                };
                s.press = Some(Press {
                    point: (x, y),
                    reshape,
                });
            } else {
                let mut selection = s.session.selection().clone();
                if !mods.contains(gdk::ModifierType::SHIFT_MASK) {
                    selection.selected.clear();
                    selection.active = None;
                    let _ = s.session.set_selection(selection);
                }
                s.box_start = Some((x, y));
                s.box_add = mods.contains(gdk::ModifierType::SHIFT_MASK);
            }
        }
    }
    drop(s);
    refresh(ui);
}
fn pointer_motion(ui: &Rc<Ui>, x: f64, y: f64, mods: gdk::ModifierType) {
    ui.state.borrow_mut().pointer_modifiers = mods;
    let point = ui.state.borrow_mut().pointer_motion.absolute((x, y));
    if let Some((x, y)) = point {
        pointer_motion_impl(ui, x, y, mods);
    }
}
fn pointer_motion_impl(ui: &Rc<Ui>, x: f64, y: f64, mods: gdk::ModifierType) {
    let mut s = ui.state.borrow_mut();
    if let Some(probe) = &mut s.frame_timing {
        probe.input();
    }
    s.pointer = (x, y);
    // Hovering the canvas must not revive a suspended offset while a field owns input.
    if offset_active(&s) && (!ui.canvas.has_focus() || s.settings) {
        return;
    }
    resume_offset_modal(&mut s, true);
    if let Some((sx, sy, px, py)) = s.pan {
        let old_pan = s.view.pan;
        s.view.pan = (px + x - sx, py + y - sy);
        let shift = (s.view.pan.0 - old_pan.0, s.view.pan.1 - old_pan.1);
        if let Some(m) = s.modal.as_mut() {
            m.start.0 += shift.0;
            m.start.1 += shift.1;
            m.rebase_move((x, y));
            m.last = (x, y);
        }
        s.view.autofit = false;
    } else if s.pen_drag {
        match view::to_document(&s, (x, y)).and_then(|p| s.session.draw_preview_drag(p)) {
            Ok(()) => s.status = drawing_cue(&s.session).unwrap(),
            Err(e) => s.status = e.to_string(),
        }
    } else if s.tool == Tool::Pen && s.session.drawing_points().is_some() {
        match view::to_document(&s, (x, y)).and_then(|p| s.session.draw_hover(p)) {
            Ok(()) => s.status = drawing_cue(&s.session).unwrap(),
            Err(e) => s.status = e.to_string(),
        }
    } else if s.modal.is_some() {
        match queue_move_sample(&mut s, (x, y), mods) {
            Ok(true) => {
                drop(s);
                ui.canvas.queue_draw();
                return;
            }
            Ok(false) => {}
            Err(error) => {
                s.session.invalidate_preview(error.clone());
                s.status = error.to_string();
                s.pending_move = None;
                if let Some(m) = s.modal.as_mut() {
                    m.invalid = true;
                }
                drop(s);
                refresh(ui);
                return;
            }
        }
        s.modal.as_mut().unwrap().rebase_pointer((x, y));
        update_modal(&mut s, (x, y), mods);
    } else if let Some(press) = s.press
        && (x - press.point.0).hypot(y - press.point.1) > 3.
    {
        let start = press.point;
        let result = if let Some((reference, t)) = press.reshape {
            s.session.begin_segment_reshape(reference, t)
        } else {
            s.session.begin_transform()
        };
        match result {
            Ok(()) => {
                s.view.autofit = false;
                s.pointer_epoch = s.pointer_epoch.wrapping_add(1);
                s.modal = Some(Modal {
                    move_basis: None,
                    kind: if press.reshape.is_some() {
                        Kind::Reshape
                    } else {
                        Kind::Move
                    },
                    start,
                    numeric: NumericFields::default(),
                    handle_constraint: HandleMoveConstraint::Free,
                    anchor_constraint: AnchorMoveConstraint::Free,
                    axis: None,
                    drag: true,

                    invalid: false,
                    last: start,
                    rebase_pointer: false,
                    raw: (0., 0.),
                    angle: 0.,
                    factor: 1.,
                });
                s.press = None;
                update_modal(&mut s, (x, y), mods);
            }
            Err(e) => {
                s.status = e.to_string();
                s.press = None;
            }
        }
    }
    drop(s);
    refresh(ui);
}
fn pointer_release(ui: &Rc<Ui>, button: u32, x: f64, y: f64, mods: gdk::ModifierType) {
    pointer_capture::sync(ui);
    let (x, y) = ui.state.borrow().pointer_motion.event_point((x, y));
    if ui.state.borrow().reference_busy
        || ui.state.borrow().files.blocks_edits
        || ui.state.borrow().recovery_busy
        || ui.state.borrow().quadratics.busy()
        || ui.state.borrow().compatibility_busy
    {
        return;
    }
    let mut s = ui.state.borrow_mut();
    if button == 2 {
        s.pan = None;
    }
    if button == 1 {
        if s.pen_drag {
            match s.session.draw_confirm_preview() {
                Ok(()) => s.status = drawing_cue(&s.session).unwrap(),
                Err(e) => s.status = e.to_string(),
            }
        }
        s.pen_drag = false;
        s.press = None;
        if s.modal.as_ref().is_some_and(|m| m.drag) {
            update_modal(&mut s, (x, y), mods);
            match s.session.confirm() {
                Ok(changed) => {
                    s.modal = None;
                    s.status = if changed {
                        "Drag applied · one undo"
                    } else {
                        "Drag unchanged"
                    }
                    .into();
                }
                Err(e) => s.status = e.to_string(),
            }
        }
        if let Some(start) = s.box_start.take() {
            let refs = view::box_refs(&s, start, (x, y));
            let mut selection = s.session.selection().clone();
            if !s.box_add {
                selection.selected.clear();
            }
            selection.selected.extend(refs);
            selection.active = selection.selected.first().copied();
            if let Err(e) = s.session.set_selection(selection) {
                s.status = e.to_string();
            }
            s.box_select = false;
        }
    }
    drop(s);
    refresh(ui);
}

#[cfg(test)]
mod shortcut_repair_tests {
    use super::*;
    fn offset_model() -> Model {
        let doc = SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='400' height='200'><path d='M40 40L80 40L80 80L40 80Z'/></svg>")).unwrap();
        let id = doc.objects()[0].id;
        let mut s = new_model(doc, None);
        s.session
            .set_selection(Selection {
                selected: [Ref::Object(id)].into_iter().collect(),
                active: Some(Ref::Object(id)),
                ..Default::default()
            })
            .unwrap();
        s.view.zoom = 1.;
        s.view.pan = (0., 0.);
        s.view.initialized = true;
        s.view.autofit = false;
        s.session.begin_offset(0., 0.25, false).unwrap();
        resume_offset_modal(&mut s, false);
        s
    }
    fn update_at(s: &mut Model, pointer: (f64, f64)) {
        s.pointer = pointer;
        update_modal(s, pointer, gdk::ModifierType::empty());
    }
    #[test]
    fn settings_shortcuts_ignore_lock_but_preserve_modifier_and_modal_precedence() {
        let none = gdk::ModifierType::empty();
        let lock = gdk::ModifierType::LOCK_MASK;
        for mods in [none, lock] {
            assert_eq!(settings_key(gdk::Key::I, mods, true), Some("offset"));
            assert_eq!(settings_key(gdk::Key::O, mods, false), Some("proportional"));
            assert_eq!(
                settings_key(gdk::Key::O, mods | gdk::ModifierType::ALT_MASK, false),
                Some("connected")
            );
            assert_eq!(
                settings_key(gdk::Key::period, mods, true),
                Some("pivot-menu")
            );
            assert_eq!(settings_key(gdk::Key::period, mods, false), None);
            assert_eq!(
                settings_key(gdk::Key::S, mods | gdk::ModifierType::SHIFT_MASK, true),
                Some("cursor-menu")
            );
            assert_eq!(
                settings_key(gdk::Key::S, mods | gdk::ModifierType::SHIFT_MASK, false),
                None
            );
        }
        for mods in [
            gdk::ModifierType::CONTROL_MASK,
            gdk::ModifierType::SUPER_MASK,
            gdk::ModifierType::META_MASK,
        ] {
            for key in [gdk::Key::i, gdk::Key::o, gdk::Key::period, gdk::Key::S] {
                assert_eq!(settings_key(key, mods, true), None);
            }
        }
        assert_eq!(
            settings_key(gdk::Key::i, gdk::ModifierType::ALT_MASK, true),
            None
        );
        assert_eq!(
            settings_key(gdk::Key::i, gdk::ModifierType::SHIFT_MASK, true),
            None
        );
        assert_eq!(settings_key(gdk::Key::s, none, true), None); // ordinary S reaches Scale
        assert_eq!(settings_key(gdk::Key::i, none, false), None);
    }
    #[test]
    fn fresh_offset_is_zero_after_pointer_numeric_cancel_and_previous_confirm() {
        let mut s = offset_model();
        for confirm in [false, true] {
            update_at(&mut s, (12., 0.));
            s.modal.as_mut().unwrap().numeric.push('7');
            update_at(&mut s, (20., 0.));
            assert_eq!(s.offset_distance, 7.);
            if confirm {
                s.session.confirm().unwrap();
            } else {
                s.session.cancel();
            }
            s.modal = None;
            let rebase = capture_invocation_pointer(&mut s, Some((330., 170.)));
            assert!(!rebase);
            begin_offset_modal(&mut s, rebase).unwrap();
            let zero = s.session.document().clone();
            update_at(&mut s, (330., 170.));
            assert_eq!(s.offset_distance, 0.);
            assert_eq!(s.modal.as_ref().unwrap().raw, (0., 0.));
            assert_eq!(s.session.document(), &zero);
        }
    }
    #[test]
    fn captured_invocation_replaces_stale_wide_inspector_pointer() {
        let mut s = offset_model();
        s.session.cancel();
        s.modal = None;
        s.pointer = (20., 30.);
        let rebase = capture_invocation_pointer(&mut s, Some((900., 300.)));
        begin_offset_modal(&mut s, rebase).unwrap();
        update_at(&mut s, (900., 300.));
        assert_eq!(s.offset_distance, 0.);
        update_at(&mut s, (898., 300.));
        assert_eq!(s.offset_distance, -2.);
        s.session.cancel();
        s.modal = None;
        let rebase = capture_invocation_pointer(&mut s, None);
        assert!(rebase);
        begin_offset_modal(&mut s, rebase).unwrap();
        s.modal.as_mut().unwrap().rebase_pointer((40., 70.));
        update_at(&mut s, (40., 70.));
        assert_eq!(s.offset_distance, 0.);
    }
    #[test]
    fn offset_pointer_signed_units_revisit_and_inspector_rebase_keep_one_capture() {
        let mut s = offset_model();
        let source = s.session.committed_document().source().to_string();
        let id = s.session.committed_document().objects()[0].id;
        let original_selection = Selection {
            selected: [Ref::Object(id)].into_iter().collect(),
            active: Some(Ref::Object(id)),
            ..Default::default()
        };
        update_at(&mut s, (10., 0.));
        assert_eq!(s.offset_distance, 10.);
        let positive = s.session.document().clone();
        update_at(&mut s, (-5., 0.));
        assert_eq!(s.offset_distance, -5.);
        update_at(&mut s, (10., 0.));
        assert_eq!(s.session.document(), &positive);
        for c in "-2mm".chars() {
            s.modal.as_mut().unwrap().numeric.push(c);
        }
        update_at(&mut s, (50., 0.));
        assert!((s.offset_distance - -2. * 96. / 25.4).abs() < 1e-12);
        assert!(!s.modal.as_ref().unwrap().invalid);
        s.modal.as_mut().unwrap().numeric.push('!');
        update_at(&mut s, (50., 0.));
        assert!(s.modal.as_ref().unwrap().invalid);
        prepare_inspector_toggle(&mut s).unwrap();
        assert!(s.modal.is_none());
        assert!(offset_active(&s));
        s.offset_distance = 3.;
        s.session.preview_offset(3., 0.25, false).unwrap();
        resume_offset_modal(&mut s, true);
        s.modal.as_mut().unwrap().rebase_pointer((700., 20.));
        update_at(&mut s, (700., 20.));
        assert_eq!(s.offset_distance, 3.);
        update_at(&mut s, (702., 20.));
        assert_eq!(s.offset_distance, 5.);
        assert_eq!(s.session.history_len(), 0);
        s.session.cancel();
        assert_eq!(s.session.document().source(), source);
        assert_eq!(s.session.selection(), &original_selection);
        assert!(!s.session.is_dirty());
    }
    #[test]
    fn offset_confirm_is_one_undo_and_cleared_numeric_returns_to_pointer() {
        let mut s = offset_model();
        let source = s.session.committed_document().source().to_string();
        s.modal.as_mut().unwrap().numeric.push('4');
        update_at(&mut s, (8., 0.));
        assert_eq!(s.offset_distance, 4.);
        s.modal.as_mut().unwrap().numeric.push('e');
        update_at(&mut s, (8., 0.));
        assert!(s.modal.as_ref().unwrap().invalid);
        s.modal.as_mut().unwrap().numeric.backspace();
        update_at(&mut s, (8., 0.));
        assert!(!s.modal.as_ref().unwrap().invalid);
        assert!(s.session.refinement_feedback().unwrap().valid);
        s.modal.as_mut().unwrap().numeric.backspace();
        update_at(&mut s, (8., 0.));
        assert_eq!(s.offset_distance, 8.);
        assert!(s.session.confirm().unwrap());
        assert_eq!(s.session.history_len(), 1);
        s.session.undo();
        assert_eq!(s.session.document().source(), source);
    }
    #[test]
    fn influence_toggles_recompute_numeric_preview_from_seed_without_drift() {
        let doc = SvgDocument::parse(format!(
            "<svg xmlns='{SVG_NS}' width='400' height='200'><path d='M0 0L10 0M0 10L10 10'/></svg>"
        ))
        .unwrap();
        let id = doc.objects()[0].id;
        let anchor = doc.objects()[0].path.as_ref().unwrap().subpaths[0].anchors[0].id;
        let mut s = new_model(doc, None);
        s.session
            .set_selection(Selection {
                selected: [Ref::Object(id)].into_iter().collect(),
                ..Default::default()
            })
            .unwrap();
        s.session.set_edit_mode(true).unwrap();
        s.session
            .set_selection(Selection {
                selected: [Ref::Anchor(id, anchor)].into_iter().collect(),
                active: Some(Ref::Anchor(id, anchor)),
                edit_scope: [id].into_iter().collect(),
            })
            .unwrap();
        s.session.begin_transform().unwrap();
        s.view.zoom = 1.;
        s.view.pan = (0., 0.);
        s.view.autofit = false;
        let mut modal = offset_model().modal.unwrap();
        modal.kind = Kind::Move;
        modal.factor = 1.;
        modal.numeric.push('5');
        s.modal = Some(modal);
        update_at(&mut s, (0., 0.));
        let selected_only = s.session.document().clone();
        toggle_influence(&mut s, "proportional");
        assert_ne!(s.session.document(), &selected_only);
        let ordinary = s.session.document().clone();
        toggle_influence(&mut s, "connected");
        assert_ne!(s.session.document(), &ordinary);
        toggle_influence(&mut s, "connected");
        assert_eq!(s.session.document(), &ordinary);
        toggle_influence(&mut s, "proportional");
        assert_eq!(s.session.document(), &selected_only);
        assert_eq!(s.modal.as_ref().unwrap().numeric.current(), "5");
        assert_eq!(s.session.history_len(), 0);
    }
}

#[cfg(test)]
mod adoption_display_tests {
    use super::*;
    #[test]
    fn live_utility_preserves_capture_through_inspector_and_zero_revisit() {
        let doc = SvgDocument::parse(format!(
            "<svg xmlns='{SVG_NS}'><path d='M0 0L10 0'/><path d='M20 20L30 20'/></svg>"
        ))
        .unwrap();
        let refs = doc.objects().iter().map(|o| Ref::Object(o.id)).collect();
        let original = doc.source().to_string();
        let mut s = new_model(doc, None);
        s.session
            .set_selection(Selection {
                selected: refs,
                ..Default::default()
            })
            .unwrap();
        let mut settings = UtilitySettings {
            kind: UtilityKind::Random,
            axis: UtilityAxis::Y,
            reference: UtilityReference::Bounds,
            strength: 0.,
        };
        s.session.begin_utility(settings, 19).unwrap();
        prepare_inspector_toggle(&mut s).unwrap();
        assert!(s.session.utility_feedback().is_some());
        assert_eq!(s.session.document().source(), original);
        settings.strength = 1.;
        s.session.preview_utility(settings).unwrap();
        let random = s.session.document().clone();
        prepare_inspector_toggle(&mut s).unwrap();
        settings.strength = 0.;
        s.session.preview_utility(settings).unwrap();
        assert_eq!(s.session.document().source(), original);
        settings.strength = 1.;
        s.session.preview_utility(settings).unwrap();
        assert_eq!(s.session.document(), &random);
        s.session.cancel();
        assert_eq!(s.session.history_len(), 0);
        assert!(!s.session.is_dirty());
    }

    #[test]
    fn live_refinement_survives_inspector_navigation_and_failed_update_blocks_confirm() {
        let doc = SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path d='M0 0L30 0'/></svg>"))
            .unwrap();
        let id = doc.objects()[0].id;
        let mut s = new_model(doc, None);
        s.session
            .set_selection(Selection {
                selected: [Ref::Object(id)].into_iter().collect(),
                active: Some(Ref::Object(id)),
                ..Default::default()
            })
            .unwrap();
        s.session
            .begin_refinement(RefinementKind::Subdivide, 1, 1.)
            .unwrap();
        let first = s.session.document().clone();
        prepare_inspector_toggle(&mut s).unwrap();
        assert!(s.session.refinement_feedback().is_some());
        assert_eq!(s.session.document(), &first);
        s.session.preview_refinement(3, 1.).unwrap();
        assert_ne!(s.session.document(), &first);
        prepare_inspector_toggle(&mut s).unwrap();
        assert!(s.session.preview_refinement(0, 1.).is_err());
        assert!(s.session.confirm().is_err());
        s.session.cancel();
        assert_eq!(s.session.history_len(), 0);
        assert!(!s.session.is_dirty());
    }

    #[test]
    fn positive_bounds_remain_nonzero_and_round_up() {
        for value in [
            f64::from_bits(1),
            1e-300,
            1e-12,
            2.9e-6,
            1.,
            9.9999999,
            1e300,
            f64::MAX,
        ] {
            let displayed = display_bound(value);
            assert!(
                displayed.parse::<f64>().unwrap() >= value,
                "{value}: {displayed}"
            );
            assert_ne!(displayed, "0");
        }
        assert_eq!(display_bound(0.), "0");
    }
}

#[cfg(test)]
mod command_precedence_tests {
    use super::*;
    #[test]
    fn node_and_handle_constraints_share_keys_but_keep_separate_contexts() {
        let none = gdk::ModifierType::empty();
        let shift = gdk::ModifierType::SHIFT_MASK;
        assert_eq!(
            anchor_move_key(gdk::Key::g, none, Kind::Move, AnchorMoveConstraint::Free),
            Some(AnchorMoveConstraint::CurveSlide)
        );
        assert_eq!(
            anchor_move_key(
                gdk::Key::G,
                shift,
                Kind::Move,
                AnchorMoveConstraint::CurveSlide
            ),
            Some(AnchorMoveConstraint::LocalNormal)
        );
        assert_eq!(
            anchor_move_key(
                gdk::Key::G,
                shift,
                Kind::Move,
                AnchorMoveConstraint::LocalNormal
            ),
            Some(AnchorMoveConstraint::Free)
        );
        assert!(
            anchor_move_key(gdk::Key::g, none, Kind::Reshape, AnchorMoveConstraint::Free).is_none()
        );
        assert!(
            anchor_move_key(
                gdk::Key::g,
                gdk::ModifierType::CONTROL_MASK,
                Kind::Move,
                AnchorMoveConstraint::Free
            )
            .is_none()
        );
        let mut numeric = NumericFields::default();
        numeric.push('2');
        numeric.push('0');
        let _ = anchor_move_key(gdk::Key::g, none, Kind::Move, AnchorMoveConstraint::Free);
        assert_eq!(numeric.current(), "20");
        assert_eq!(
            handle_move_key(gdk::Key::g, none, Kind::Move, HandleMoveConstraint::Free),
            Some(HandleMoveConstraint::Angle)
        );
    }
    #[test]
    fn handle_lock_keys_precede_move_numeric_without_changing_other_contexts() {
        let none = gdk::ModifierType::empty();
        let shift = gdk::ModifierType::SHIFT_MASK;
        assert_eq!(
            handle_move_key(gdk::Key::g, none, Kind::Move, HandleMoveConstraint::Free),
            Some(HandleMoveConstraint::Angle)
        );
        assert_eq!(
            handle_move_key(gdk::Key::g, none, Kind::Move, HandleMoveConstraint::Angle),
            Some(HandleMoveConstraint::Free)
        );
        assert_eq!(
            handle_move_key(gdk::Key::G, shift, Kind::Move, HandleMoveConstraint::Angle),
            Some(HandleMoveConstraint::Length)
        );
        assert_eq!(
            handle_move_key(gdk::Key::G, shift, Kind::Move, HandleMoveConstraint::Length),
            Some(HandleMoveConstraint::Free)
        );
        assert_eq!(
            handle_move_key(gdk::Key::g, none, Kind::Move, HandleMoveConstraint::Length),
            Some(HandleMoveConstraint::Angle)
        );
        assert_eq!(
            handle_move_key(
                gdk::Key::g,
                gdk::ModifierType::CONTROL_MASK,
                Kind::Move,
                HandleMoveConstraint::Free
            ),
            None
        );
        assert_eq!(
            handle_move_key(gdk::Key::g, none, Kind::Rotate, HandleMoveConstraint::Free),
            None
        );
    }
    #[test]
    fn canvas_search_precedes_numeric_but_modified_shortcuts_remain_native() {
        assert_eq!(
            canvas_command_before_numeric(gdk::Key::F3, gdk::ModifierType::empty()),
            Some("search")
        );
        for m in [
            gdk::ModifierType::CONTROL_MASK,
            gdk::ModifierType::ALT_MASK,
            gdk::ModifierType::SUPER_MASK,
            gdk::ModifierType::META_MASK,
        ] {
            assert_eq!(canvas_command_before_numeric(gdk::Key::F3, m), None);
        }
        assert_eq!(
            canvas_command_before_numeric(gdk::Key::g, gdk::ModifierType::empty()),
            None
        );
    }
}

#[cfg(test)]
mod drawing_focus_tests {
    use super::*;
    #[test]
    fn inspector_keeps_confirmed_curve_phase_and_clears_held_pointer() {
        let mut s = new_model(blank(), None);
        s.session
            .begin_draw_method(Point::new(10., 10.).unwrap(), false, DrawingMethod::Curve)
            .unwrap();
        s.session.draw_place(Point::new(80., 40.).unwrap()).unwrap();
        s.session.draw_place(Point::new(30., 0.).unwrap()).unwrap();
        let confirmed = s.session.document().source().to_owned();
        s.session.draw_hover(Point::new(90., 70.).unwrap()).unwrap();
        assert_ne!(s.session.document().source(), confirmed);
        s.pen_drag = true;
        s.press = Some(Press {
            point: (1., 2.),
            reshape: None,
        });
        prepare_inspector_toggle(&mut s).unwrap();
        assert!(!s.pen_drag && s.press.is_none());
        assert_eq!(
            s.session.drawing_feedback().unwrap().phase,
            DrawingPhase::EndControl
        );
        assert!(!s.session.drawing_feedback().unwrap().hover);
        assert_eq!(s.session.document().source(), confirmed);
        assert_eq!(s.session.history_len(), 0);
        s.session.finish_draw(false).unwrap();
        assert_eq!(s.session.document().source(), confirmed);
        assert_eq!(s.session.history_len(), 1);
        let id = s.session.document().objects()[0].id;
        s.session
            .set_selection(Selection {
                selected: BTreeSet::from([Ref::Object(id)]),
                active: Some(Ref::Object(id)),
                ..Default::default()
            })
            .unwrap();
        s.session.begin_transform().unwrap();
        s.session
            .preview_transform(bezziator_session::Transform::Move { x: 4., y: 3. })
            .unwrap();
        assert_ne!(s.session.document().source(), confirmed);
        prepare_inspector_toggle(&mut s).unwrap();
        assert!(!s.session.operation_active());
        assert_eq!(s.session.document().source(), confirmed);
        assert_eq!(s.session.history_len(), 1);
    }
    #[test]
    fn search_close_preserves_phases_external_deactivation_cancels() {
        let mut s = new_model(blank(), None);
        let base = s.session.document().source().to_owned();
        s.session
            .begin_draw_method(Point::new(10., 10.).unwrap(), false, DrawingMethod::Curve)
            .unwrap();
        s.session.draw_place(Point::new(60., 30.).unwrap()).unwrap();
        let confirmed = s.session.document().source().to_owned();
        s.drawing_command_ui = true;
        end_drawing_command_focus(&mut s, false);
        assert!(s.session.operation_active());
        assert_eq!(s.session.document().source(), confirmed);
        assert!(!s.drawing_command_ui);
        s.drawing_command_ui = true;
        end_drawing_command_focus(&mut s, true);
        assert!(!s.session.operation_active());
        assert_eq!(s.session.document().source(), base);
        assert_eq!(s.session.history_len(), 0);
    }
}

#[cfg(test)]
mod topology_key_tests {
    use super::*;
    #[test]
    fn split_separate_keys_leave_modified_text_chords_and_modal_dispatch_alone() {
        assert_eq!(
            partition_key(gdk::Key::y, gdk::ModifierType::empty()),
            Some("split-nodes")
        );
        assert_eq!(
            partition_key(gdk::Key::p, gdk::ModifierType::empty()),
            Some("separate-menu")
        );
        for m in [
            gdk::ModifierType::CONTROL_MASK,
            gdk::ModifierType::ALT_MASK,
            gdk::ModifierType::SUPER_MASK,
            gdk::ModifierType::META_MASK,
            gdk::ModifierType::SHIFT_MASK,
        ] {
            assert_eq!(partition_key(gdk::Key::y, m), None);
            assert_eq!(partition_key(gdk::Key::p, m), None);
        }
    }
    #[test]
    fn connect_and_merge_canvas_keys_keep_native_modifier_chords() {
        assert_eq!(
            connection_key(gdk::Key::f, gdk::ModifierType::empty()),
            Some("connect-endpoints")
        );
        assert_eq!(
            connection_key(gdk::Key::m, gdk::ModifierType::empty()),
            Some("merge-menu")
        );
        for modifier in [
            gdk::ModifierType::CONTROL_MASK,
            gdk::ModifierType::ALT_MASK,
            gdk::ModifierType::SUPER_MASK,
            gdk::ModifierType::META_MASK,
            gdk::ModifierType::SHIFT_MASK,
        ] {
            assert_eq!(connection_key(gdk::Key::f, modifier), None);
            assert_eq!(connection_key(gdk::Key::m, modifier), None);
        }
    }
    #[test]
    fn delete_menu_is_idle_only_and_does_not_override_axis_or_native_cut() {
        let none = gdk::ModifierType::empty();
        assert!(delete_menu_key(gdk::Key::x, none, false, false));
        assert!(delete_menu_key(gdk::Key::Delete, none, false, false));
        assert!(!delete_menu_key(gdk::Key::x, none, true, false));
        assert!(!delete_menu_key(gdk::Key::Delete, none, false, true));
        for modifier in [
            gdk::ModifierType::CONTROL_MASK,
            gdk::ModifierType::ALT_MASK,
            gdk::ModifierType::SUPER_MASK,
            gdk::ModifierType::META_MASK,
        ] {
            assert!(!delete_menu_key(gdk::Key::x, modifier, false, false));
        }
    }
    #[test]
    fn duplicate_modifiers_do_not_steal_numeric_exponent_or_text_shortcuts() {
        assert_eq!(
            canvas_command_before_numeric(gdk::Key::D, gdk::ModifierType::SHIFT_MASK),
            Some("duplicate")
        );
        assert_eq!(
            canvas_command_before_numeric(gdk::Key::e, gdk::ModifierType::empty()),
            None
        );
        assert_eq!(
            canvas_command_before_numeric(gdk::Key::d, gdk::ModifierType::empty()),
            None
        );
        for m in [
            gdk::ModifierType::CONTROL_MASK,
            gdk::ModifierType::ALT_MASK,
            gdk::ModifierType::SUPER_MASK,
        ] {
            assert_eq!(
                canvas_command_before_numeric(gdk::Key::D, m | gdk::ModifierType::SHIFT_MASK),
                None
            );
        }
        assert_eq!(
            idle_topology_command(gdk::Key::e, gdk::ModifierType::empty()),
            Some("extrude")
        );
        for m in [
            gdk::ModifierType::SHIFT_MASK,
            gdk::ModifierType::CONTROL_MASK,
            gdk::ModifierType::ALT_MASK,
            gdk::ModifierType::SUPER_MASK,
            gdk::ModifierType::META_MASK,
        ] {
            assert_eq!(idle_topology_command(gdk::Key::e, m), None);
        }
        let mut fields = NumericFields::default();
        for c in "1e2".chars() {
            fields.push(c)
        }
        assert_eq!(fields.current(), "1e2");
    }
}

#[cfg(test)]
mod selection_readout_tests {
    use super::*;
    #[test]
    fn native_arc_endpoint_readout_explains_fixed_position_without_affecting_other_nodes() {
        let mut s = new_model(
            SvgDocument::parse(format!(
                "<svg xmlns='{SVG_NS}'><path d='M0 0L20 10A30 15 25 0 1 60 30L90 40'/></svg>"
            ))
            .unwrap(),
            None,
        );
        s.session.cycle_path_or_node(false).unwrap();
        let mut selection = s.session.selection().clone();
        selection
            .edit_scope
            .insert(selection.active.unwrap().object());
        s.session.set_selection(selection).unwrap();
        s.session.set_edit_mode(true).unwrap();
        s.session.cycle_path_or_node(false).unwrap();
        assert!(!selection_summary(&s).contains("position fixed"));
        s.session.cycle_path_or_node(false).unwrap();
        assert!(selection_summary(&s).contains("Native arc endpoint (position fixed)"));
        assert!(selection_summary(&s).contains("In Free · Out Free"));
    }
    #[test]
    fn long_identity_is_separate_and_readout_uses_document_coordinates_and_modes() {
        let id = "long_identity_".repeat(200);
        let mut s = new_model(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path id='{id}' transform='translate(30 110)' d='M40 120C50 90 70 80 100 100'/></svg>")).unwrap(), None);
        s.session.cycle_path_or_node(false).unwrap();
        assert!(!selection_summary(&s).contains(&id));
        assert!(selection_summary(&s).len() < 200);
        let object = s.session.selection().active.unwrap().object();
        let mut selection = s.session.selection().clone();
        selection.edit_scope.insert(object);
        s.session.set_selection(selection).unwrap();
        s.session.set_edit_mode(true).unwrap();
        s.session.cycle_path_or_node(false).unwrap();
        let summary = selection_summary(&s);
        assert!(summary.contains("X 70 · Y 230 document units"));
        assert!(summary.contains("In Free · Out Free"));
        assert_eq!(coordinate(-0.00000001), "0");
        assert_eq!(coordinate(1.234567), "1.234567");
    }
}

#[cfg(test)]
mod move_frame_tests {
    use super::*;
    fn model() -> Model {
        let mut s=new_model(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='100' height='100'><path d='M10 20C20 0 40 0 50 20' fill='none'/></svg>")).unwrap(),None);
        s.session.cycle_path_or_node(false).unwrap();
        let id = s.session.selection().active.unwrap().object();
        let mut selected = s.session.selection().clone();
        selected.edit_scope.insert(id);
        s.session.set_selection(selected).unwrap();
        s.session.set_edit_mode(true).unwrap();
        s.session.cycle_path_or_node(false).unwrap();
        s.session.begin_transform().unwrap();
        s.view.zoom = 1.;
        s.view.pan = (0., 0.);
        s.view.initialized = true;
        s.view.autofit = false;
        s.snap = false;
        s.modal = Some(Modal {
            kind: Kind::Move,
            start: (0., 0.),
            numeric: NumericFields::default(),
            handle_constraint: HandleMoveConstraint::Free,
            anchor_constraint: AnchorMoveConstraint::Free,
            axis: None,
            drag: false,
            invalid: false,
            last: (0., 0.),
            rebase_pointer: false,
            raw: (0., 0.),
            move_basis: None,
            angle: 0.,
            factor: 1.,
        });
        s
    }
    #[test]
    fn queued_move_matches_ordered_precision_epochs_and_materializes_only_latest_sample() {
        let mut queued = model();
        let mut ordered = model();
        let source = queued.session.document().source().to_string();
        for (point, mods) in [
            ((10., 0.), gdk::ModifierType::empty()),
            ((20., 0.), gdk::ModifierType::SHIFT_MASK),
            ((30., 4.), gdk::ModifierType::SHIFT_MASK),
            ((40., 4.), gdk::ModifierType::empty()),
        ] {
            assert!(queue_move_sample(&mut queued, point, mods).unwrap());
            update_modal(&mut ordered, point, mods);
            assert_eq!(queued.session.document().source(), source);
        }
        assert!(flush_pending_move(&mut queued));
        assert_eq!(
            queued.session.document().source(),
            ordered.session.document().source()
        );
        assert!(!flush_pending_move(&mut queued));
        assert!(queued.session.confirm().unwrap());
        assert_eq!(queued.session.history_len(), 1);
    }
    #[test]
    fn closed_pointer_path_cancel_final_release_and_stale_epoch_keep_transaction_contract() {
        let mut s = model();
        let source = s.session.document().source().to_string();
        for i in 0..120 {
            assert!(
                queue_move_sample(&mut s, (i as f64, 10.), gdk::ModifierType::empty()).unwrap()
            );
        }
        queue_move_sample(&mut s, (0., 0.), gdk::ModifierType::empty()).unwrap();
        flush_pending_move(&mut s);
        assert_eq!(s.session.document().source(), source);
        queue_move_sample(&mut s, (8., 4.), gdk::ModifierType::empty()).unwrap();
        s.pointer_epoch += 1;
        assert!(!flush_pending_move(&mut s));
        assert_eq!(s.session.document().source(), source);
        queue_move_sample(&mut s, (9., 4.), gdk::ModifierType::empty()).unwrap();
        // Native release/Enter materializes its final coordinate synchronously.
        update_modal(&mut s, (12., 6.), gdk::ModifierType::empty());
        assert!(s.pending_move.is_none());
        assert!(s.session.confirm().unwrap());
        assert_eq!(s.session.history_len(), 1);
        s.session.undo();
        assert_eq!(s.session.document().source(), source);
        let mut s = model();
        queue_move_sample(&mut s, (8., 4.), gdk::ModifierType::empty()).unwrap();
        s.session.cancel();
        s.modal = None;
        assert!(!flush_pending_move(&mut s));
        assert_eq!(s.session.document().source(), source);
        assert_eq!(s.session.history_len(), 0);
        let mut s = model();
        s.modal.as_mut().unwrap().kind = Kind::Rotate;
        assert!(!queue_move_sample(&mut s, (8., 4.), gdk::ModifierType::empty()).unwrap());
    }
}
