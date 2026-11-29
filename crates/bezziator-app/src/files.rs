// SPDX-License-Identifier: GPL-3.0-or-later
//! One main-context file intent owner; workers only receive immutable IO requests.
use super::*;
use crate::file_io::{self, Binding, Cancel};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    request: u64,
    session: u64,
}
#[derive(Default)]
pub struct FileWorkflow {
    pub binding: Option<Binding>,
    pub busy: bool,
    pub blocks_edits: bool,
    pub uncertain: bool,
    generation: u64,
    session: u64,
    cancel: Cancel,
    owned_focus: bool,
    focus: Option<gtk::Widget>,
    last_folder: Option<PathBuf>,
}
impl FileWorkflow {
    pub fn begin(&mut self, blocks: bool) -> Option<Stamp> {
        if self.busy {
            return None;
        }
        self.generation = self.generation.checked_add(1)?;
        self.busy = true;
        self.blocks_edits = blocks;
        self.cancel = Cancel::default();
        self.owned_focus = false;
        self.focus = None;
        Some(Stamp {
            request: self.generation,
            session: self.session,
        })
    }
    fn accepts(&self, s: Stamp) -> bool {
        self.busy && s.request == self.generation && s.session == self.session
    }
    fn finish(&mut self, s: Stamp) -> bool {
        if !self.accepts(s) {
            return false;
        }
        self.busy = false;
        self.blocks_edits = false;
        true
    }
    fn complete_save(
        &mut self,
        session: &mut Session,
        stamp: Stamp,
        ticket: &bezziator_session::SaveSnapshot,
        published: file_io::Published,
    ) -> file_io::Result<Option<String>> {
        if !self.accepts(stamp) {
            return Err(file_io::Error {
                kind: file_io::Kind::Cancelled,
                message: "Stale file completion ignored".into(),
            });
        }
        if published.uncertainty.is_none() {
            session.mark_saved(ticket).map_err(|e| file_io::Error {
                kind: file_io::Kind::Io,
                message: e.to_string(),
            })?;
        }
        if let Some(binding) = published.binding {
            self.binding = Some(binding)
        }
        self.uncertain = published.uncertainty.is_some();
        Ok(published.uncertainty)
    }
    pub fn cancel(&self) {
        self.cancel.cancel()
    }
    fn replaced(&mut self) {
        self.session = self.session.wrapping_add(1);
        self.uncertain = false;
    }
    pub fn title(&self) -> String {
        self.binding
            .as_ref()
            .and_then(|b| b.path.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled".into())
    }
}
#[derive(Clone)]
enum Intent {
    New,
    Open,
    Import,
    OpenPath(PathBuf),
    Save,
    SaveAs,
    Close,
}
enum Effect {
    None,
    New,
    Opened(Box<file_io::Opened>),
    Imported(Box<SvgDocument>, PathBuf),
    Close,
    Reload(PathBuf),
}
enum Saved {
    Done,
    Cancel,
    Reload(PathBuf),
}
fn dirty(s: &Model) -> bool {
    s.session.is_dirty() || s.files.uncertain
}
pub(super) fn cancel_preview(s: &mut Model) {
    s.session.cancel();
    s.pointer_epoch = s.pointer_epoch.wrapping_add(1);
    s.modal = None;
    s.pen_drag = false;
    s.press = None;
    s.box_start = None;
    s.box_select = false;
    s.pan = None;
}
fn message(ui: &Rc<Ui>, text: impl Into<String>) {
    ui.state.borrow_mut().status = text.into();
    refresh(ui);
}
fn claim_focus(ui: &Rc<Ui>, window: &gtk::ApplicationWindow) {
    let mut s = ui.state.borrow_mut();
    if !s.files.owned_focus {
        s.files.focus = gtk::prelude::GtkWindowExt::focus(window);
        s.files.owned_focus = true;
    }
}
async fn choice(
    ui: &Rc<Ui>,
    window: &gtk::ApplicationWindow,
    title: &str,
    detail: &str,
    buttons: &[&str],
) -> i32 {
    claim_focus(ui, window);
    let dialog = gtk::AlertDialog::builder()
        .message(title)
        .detail(detail)
        .modal(true)
        .build();
    dialog.set_buttons(buttons);
    dialog.set_cancel_button(0);
    dialog.set_default_button(0);
    match dialog.choose_future(Some(window)).await {
        Ok(choice) => choice,
        Err(e) => {
            if !dismissed(&e) {
                message(ui, format!("Dialog could not be completed: {e}"));
            }
            0
        }
    }
}
fn dismissed(e: &glib::Error) -> bool {
    matches!(
        e.kind::<gtk::DialogError>(),
        Some(gtk::DialogError::Dismissed | gtk::DialogError::Cancelled)
    )
}
fn dialog(
    save: bool,
    binding: Option<&Binding>,
    last_folder: Option<&std::path::Path>,
) -> gtk::FileDialog {
    let d = gtk::FileDialog::builder()
        .title(if save { "Save SVG" } else { "Open SVG" })
        .modal(true)
        .build();
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("SVG documents"));
    filter.add_pattern("*.svg");
    filter.add_mime_type("image/svg+xml");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    d.set_filters(Some(&filters));
    d.set_default_filter(Some(&filter));
    if let Some(b) = binding {
        if save {
            d.set_initial_file(Some(&gio::File::for_path(&b.path)))
        } else if let Some(p) = b.path.parent() {
            d.set_initial_folder(Some(&gio::File::for_path(p)))
        }
    } else {
        if save {
            d.set_initial_name(Some("Untitled.svg"));
        }
        let folder = last_folder
            .map(|p| p.to_owned())
            .or_else(|| std::env::current_dir().ok());
        if let Some(folder) = folder {
            d.set_initial_folder(Some(&gio::File::for_path(folder)));
        }
    }
    d
}
async fn chosen(
    ui: &Rc<Ui>,
    window: &gtk::ApplicationWindow,
    save: bool,
    import: bool,
) -> file_io::Result<Option<PathBuf>> {
    claim_focus(ui, window);
    let d = {
        let s = ui.state.borrow();
        dialog(
            save,
            s.files.binding.as_ref(),
            s.files.last_folder.as_deref(),
        )
    };
    if import {
        d.set_title("Import supported SVG paths");
    }
    let result = if save {
        d.save_future(Some(window)).await
    } else {
        d.open_future(Some(window)).await
    };
    match result {
        Ok(f) => {
            let path = f.path().ok_or_else(|| file_io::Error {
                kind: file_io::Kind::Unsupported,
                message: "Choose a local filesystem destination; remote URIs are unsupported"
                    .into(),
            })?;
            let path = worker(move || file_io::chooser_route(&path)).await?;
            ui.state.borrow_mut().files.last_folder = path.parent().map(|p| p.to_owned());
            Ok(Some(path))
        }
        Err(e) if dismissed(&e) => {
            message(ui, "File chooser canceled");
            Ok(None)
        }
        Err(e) => Err(file_io::Error {
            kind: file_io::Kind::Io,
            message: format!("File chooser failed: {e}"),
        }),
    }
}
async fn worker<T: Send + 'static>(
    f: impl FnOnce() -> file_io::Result<T> + Send + 'static,
) -> file_io::Result<T> {
    gio::spawn_blocking(f).await.map_err(|_| file_io::Error {
        kind: file_io::Kind::Io,
        message: "File worker failed; the destination may need rechecking".into(),
    })?
}
async fn save(
    ui: &Rc<Ui>,
    window: &gtk::ApplicationWindow,
    stamp: Stamp,
    mut save_as: bool,
) -> file_io::Result<Saved> {
    loop {
        let (ticket, old, cancel) = {
            let s = ui.state.borrow();
            (
                s.session.save_snapshot().map_err(|e| file_io::Error {
                    kind: file_io::Kind::Io,
                    message: e.to_string(),
                })?,
                s.files.binding.clone(),
                s.files.cancel.clone(),
            )
        };
        let binding = if save_as || old.is_none() {
            // A chooser/location change freezes mutation even if this began as ordinary Save.
            ui.state.borrow_mut().files.blocks_edits = true;
            refresh(ui);
            let Some(path) = chosen(ui, window, true, false).await? else {
                return Ok(Saved::Cancel);
            };
            let c = cancel.clone();
            let binding = worker(move || file_io::observe(&path, &c)).await?;
            let same_base = old
                .as_ref()
                .is_some_and(|b| b.path.parent() == binding.path.parent());
            if !same_base {
                let issues = ui.state.borrow().session.document().relocation_issues();
                if !issues.is_empty() {
                    return Err(file_io::Error {
                        kind: file_io::Kind::Unsupported,
                        message: format!(
                            "Save As to another base is blocked: {}. Choose the original folder; references are preserved without rewriting.",
                            issues
                                .iter()
                                .take(5)
                                .map(|i| format!(
                                    "{}: {}",
                                    i.xml_id.as_deref().unwrap_or("SVG content"),
                                    i.reason
                                ))
                                .collect::<Vec<_>>()
                                .join("; ")
                        ),
                    });
                }
            }
            binding
        } else {
            old.clone().unwrap()
        };
        message(ui, "Saving committed SVG…");
        let b = binding.clone();
        let source = ticket.source().to_owned();
        let c = cancel.clone();
        match worker(move || file_io::write(&b, &source, &c)).await {
            Ok(published) => {
                if !ui.state.borrow().files.accepts(stamp) {
                    return Ok(Saved::Cancel);
                }
                let uncertainty = {
                    let mut s = ui.state.borrow_mut();
                    let Model { session, files, .. } = &mut *s;
                    let uncertainty = files.complete_save(session, stamp, &ticket, published)?;
                    s.status = uncertainty.clone().unwrap_or_else(|| {
                        if s.session.is_dirty() {
                            "Saved captured revision; later edits remain unsaved".into()
                        } else {
                            "SVG saved".into()
                        }
                    });
                    uncertainty
                };
                refresh(ui);
                if let Some(reason) = uncertainty {
                    choice(
                        ui,
                        window,
                        "SVG published; durability is uncertain",
                        &reason,
                        &["Close"],
                    )
                    .await;
                    return Ok(Saved::Cancel);
                }
                return Ok(Saved::Done);
            }
            Err(e) if e.kind == file_io::Kind::Conflict => {
                let can_reload = old.is_some();
                let buttons = if can_reload {
                    vec!["Cancel", "Save As…", "Reload…"]
                } else {
                    vec!["Cancel", "Save As…"]
                };
                match choice(
                    ui,
                    window,
                    "The file changed outside Bezziator",
                    &e.message,
                    &buttons,
                )
                .await
                {
                    1 => {
                        save_as = true;
                        continue;
                    }
                    2 if can_reload => return Ok(Saved::Reload(old.unwrap().path)),
                    _ => {
                        message(ui, "Save canceled · destination was not overwritten");
                        return Ok(Saved::Cancel);
                    }
                }
            }
            Err(e) => return Err(e),
        }
    }
}
async fn run(
    ui: &Rc<Ui>,
    window: &gtk::ApplicationWindow,
    stamp: Stamp,
    intent: Intent,
) -> file_io::Result<Effect> {
    if matches!(
        intent,
        Intent::New | Intent::Open | Intent::OpenPath(_) | Intent::Close
    ) {
        while dirty(&ui.state.borrow()) {
            match choice(
                ui,
                window,
                "Save changes before continuing?",
                "Unsaved changes will be discarded only if the pending action succeeds.",
                &["Cancel", "Discard", "Save"],
            )
            .await
            {
                1 => break,
                2 => match save(ui, window, stamp, false).await? {
                    Saved::Done => continue,
                    Saved::Cancel => return Ok(Effect::None),
                    Saved::Reload(p) => return Ok(Effect::Reload(p)),
                },
                _ => return Ok(Effect::None),
            }
        }
    }
    match intent {
        Intent::New => Ok(Effect::New),
        Intent::Close => Ok(Effect::Close),
        Intent::Open | Intent::OpenPath(_) => {
            let path = if let Intent::OpenPath(p) = intent {
                p
            } else {
                let Some(p) = chosen(ui, window, false, false).await? else {
                    return Ok(Effect::None);
                };
                p
            };
            message(ui, "Reading and validating SVG…");
            let cancel = ui.state.borrow().files.cancel.clone();
            Ok(Effect::Opened(Box::new(
                worker(move || file_io::open(&path, &cancel)).await?,
            )))
        }
        Intent::Import => {
            let Some(path) = chosen(ui, window, false, true).await? else {
                return Ok(Effect::None);
            };
            message(ui, "Reading supported SVG paths for import…");
            let cancel = ui.state.borrow().files.cancel.clone();
            let source_path = path.clone();
            let opened = worker(move || file_io::open(&source_path, &cancel)).await?;
            Ok(Effect::Imported(Box::new(opened.document), path))
        }
        Intent::Save | Intent::SaveAs => {
            match save(ui, window, stamp, matches!(intent, Intent::SaveAs)).await? {
                Saved::Reload(p) => Ok(Effect::Reload(p)),
                _ => Ok(Effect::None),
            }
        }
    }
}
fn apply_import(s: &mut Model, incoming: &SvgDocument) -> Result<usize> {
    let count = s.session.import_svg(incoming)?;
    s.reference_adjust = false;
    s.settings = false;
    s.tool = Tool::Select;
    Ok(count)
}
fn start(ui: &Rc<Ui>, intent: Intent) {
    let Some(window) = ui.window.upgrade() else {
        return;
    };
    let stamp = {
        let mut s = ui.state.borrow_mut();
        let blocks = !matches!(intent, Intent::Save) || s.files.binding.is_none();
        let Some(stamp) = s.files.begin(blocks) else {
            return;
        };
        cancel_preview(&mut s);
        stamp
    };
    refresh(ui);
    let ui = ui.clone();
    glib::MainContext::default().spawn_local(async move {
        let result = run(&ui, &window, stamp, intent).await;
        if !ui.state.borrow().files.accepts(stamp) {
            return;
        }
        let mut reload = None;
        let mut close = false;
        let mut imported = false;
        let mut import_recovery = None;
        match result {
            Ok(effect) => {
                let mut s = ui.state.borrow_mut();
                s.files.finish(stamp);
                match effect {
                    Effect::New | Effect::Opened(_) => {
                        let (document, binding) = if let Effect::Opened(o) = effect {
                            let o = *o;
                            (o.document, Some(o.binding))
                        } else {
                            (blank(), None)
                        };
                        s.session = Session::new(document);
                        s.files.binding = binding;
                        s.files.replaced();
                        s.tool = Tool::Select;
                        view::reset_document_view(&mut s);
                        s.status = compatibility::document_summary(s.session.document());
                    }
                    Effect::Imported(incoming, path) => match apply_import(&mut s, &incoming) {
                        Ok(count) => {
                            imported = true;
                            s.reference_adjust = false;
                            s.settings = false;
                            s.status = format!("Imported {count} paths · one undo");
                        }
                        Err(e) => {
                            s.status = format!("Import stopped: {e} · Open the source SVG to edit supported paths and preserve all content");
                            import_recovery = Some((path, e.to_string(), incoming));
                        }
                    },
                    Effect::Close => close = true,
                    Effect::Reload(p) => reload = Some(p),
                    Effect::None => (),
                }
            }
            Err(e) => {
                message(&ui, format!("File operation failed: {e}"));
                if e.kind != file_io::Kind::Cancelled {
                    choice(
                        &ui,
                        &window,
                        "File operation failed",
                        &e.message,
                        &["Close"],
                    )
                    .await;
                }
                ui.state.borrow_mut().files.finish(stamp);
            }
        }
        refresh(&ui);
        if let Some((path, reason, incoming)) = import_recovery {
            let subset = incoming.path_import_subset().ok().filter(|(candidate, _)| {
                let s = ui.state.borrow();
                let d = s.session.committed_document();
                d.import_placement(candidate).and_then(|p| d.import_svg(candidate, p)).is_ok()
            });
            let detail = subset.as_ref().map(|(_, omitted)| format!("\n\nImport paths only copies supported paths/resources as one undo, omitting these complete subtrees: {}. The original file is unchanged. This does not import the complete artwork.", omitted.join(", "))).unwrap_or_default();
            let options = if subset.is_some() { vec!["Cancel", "Open source SVG", "Import paths only"] } else { vec!["Cancel", "Open source SVG"] };
            let answer = choice(&ui, &window, "Choose how to use this SVG", &format!(
                "{reason}\n\nOpen keeps the complete source document, including text, images and unsupported content. Select a supported path and press Tab to edit. Native Save preserves the rest. Opening replaces this document through the usual Save / Discard / Cancel workflow.{detail}"), &options).await;
            if answer == 1 {
                start(&ui, Intent::OpenPath(path));
                return;
            }
            if answer == 2 && let Some((candidate, _)) = subset {
                let result = apply_import(&mut ui.state.borrow_mut(), &candidate);
                match result {
                    Ok(count) => { imported = true; ui.state.borrow_mut().status = format!("Imported {count} paths only · original file unchanged · one undo"); }
                    Err(e) => message(&ui, format!("Path subset import stopped: {e}")),
                }
                refresh(&ui);
            }
        }
        if close {
            window.destroy();
            return;
        }
        if let Some(p) = reload {
            start(&ui, Intent::OpenPath(p));
            return;
        }
        let (owned_focus, focus) = {
            let mut s = ui.state.borrow_mut();
            (s.files.owned_focus, s.files.focus.take())
        };
        if !owned_focus {
            return;
        }
        if imported {
            ui.canvas.grab_focus();
            return;
        }
        if let Some(focus) = focus.filter(|f| f.is_visible() && f.is_sensitive()) {
            focus.grab_focus();
        } else {
            ui.canvas.grab_focus();
        }
    });
}
pub fn invoke(ui: &Rc<Ui>, id: &str) -> bool {
    if ui.state.borrow().reference_busy {
        message(ui, "Finish choosing/decoding the tracing image first");
        return false;
    }
    pointer_capture::before_file(ui);
    if ui.state.borrow().quadratics.busy() {
        message(ui, "Finish or cancel the quadratic workflow first");
        return false;
    }
    if ui.state.borrow().compatibility_busy {
        message(ui, "Close Document Compatibility first");
        return false;
    }
    if ui.state.borrow().recovery_busy {
        message(ui, "Finish the node-mode confirmation first");
        return false;
    }
    let intent = match id {
        "new" => Intent::New,
        "open" => Intent::Open,
        "import-svg" => Intent::Import,
        "save" => Intent::Save,
        "save-as" => Intent::SaveAs,
        "close" => Intent::Close,
        "cancel-file" => {
            ui.state.borrow().files.cancel();
            message(ui, "Canceling file operation before publication…");
            return true;
        }
        _ => return false,
    };
    start(ui, intent);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    fn session() -> Session {
        Session::new(
            SvgDocument::parse(format!(
                "<svg xmlns='{SVG_NS}'><path d='M0 0 L10 0'/></svg>"
            ))
            .unwrap(),
        )
    }
    fn edit(s: &mut Session, dx: f64) {
        let id = s.document().objects()[0].id;
        s.set_selection(Selection {
            selected: BTreeSet::from([Ref::Object(id)]),
            active: Some(Ref::Object(id)),
            edit_scope: BTreeSet::new(),
        })
        .unwrap();
        s.begin_transform().unwrap();
        s.preview_transform(bezziator_session::Transform::Move { x: dx, y: 0. })
            .unwrap();
        s.confirm().unwrap();
    }
    fn receipt(name: &str, uncertainty: Option<String>) -> file_io::Published {
        file_io::Published {
            binding: Some(Binding {
                path: PathBuf::from(name),
                expected: None,
            }),
            uncertainty,
        }
    }
    #[test]
    fn saved_ticket_late_edits_and_history_branch_remain_consistent() {
        let mut session = session();
        edit(&mut session, 10.);
        let ticket = session.save_snapshot().unwrap();
        let mut workflow = FileWorkflow::default();
        let stamp = workflow.begin(false).unwrap();
        assert!(workflow.begin(true).is_none());
        edit(&mut session, 20.);
        workflow
            .complete_save(&mut session, stamp, &ticket, receipt("saved.svg", None))
            .unwrap();
        assert!(session.is_dirty());
        assert_eq!(workflow.title(), "saved.svg");
        assert!(workflow.finish(stamp));
        session.undo();
        assert!(!session.is_dirty());
        session.undo();
        assert!(session.is_dirty());
        session.redo();
        assert!(!session.is_dirty());
        edit(&mut session, -5.);
        assert!(session.is_dirty());
    }
    #[test]
    fn stale_foreign_uncertain_completion_and_busy_state() {
        let mut s = session();
        edit(&mut s, 5.);
        let ticket = s.save_snapshot().unwrap();
        let mut workflow = FileWorkflow::default();
        let old = workflow.begin(true).unwrap();
        assert!(workflow.blocks_edits);
        workflow.finish(old);
        let current = workflow.begin(true).unwrap();
        assert!(
            workflow
                .complete_save(&mut s, old, &ticket, receipt("stale.svg", None))
                .is_err()
        );
        assert!(workflow.binding.is_none());
        assert!(s.is_dirty());
        let mut foreign = session();
        assert!(
            workflow
                .complete_save(&mut foreign, current, &ticket, receipt("foreign.svg", None))
                .is_err()
        );
        assert!(workflow.binding.is_none());
        workflow
            .complete_save(
                &mut s,
                current,
                &ticket,
                receipt(
                    "visible.svg",
                    Some("directory sync failed after publish".into()),
                ),
            )
            .unwrap();
        assert!(workflow.uncertain);
        assert!(s.is_dirty());
        assert_eq!(workflow.title(), "visible.svg");
        assert!(workflow.finish(current));
        let replacement = workflow.begin(true).unwrap();
        workflow.replaced();
        assert!(!workflow.accepts(replacement));
    }
    #[test]
    fn failed_candidate_open_keeps_session_binding_and_transient_state() {
        let mut s = session();
        edit(&mut s, 5.);
        let source = s.document().source().to_owned();
        let selected = s.selection().clone();
        let revision = s.revision();
        let mut workflow = FileWorkflow {
            binding: Some(Binding {
                path: PathBuf::from("working.svg"),
                expected: None,
            }),
            ..FileWorkflow::default()
        };
        let stamp = workflow.begin(true).unwrap();
        let invalid = file_io::open(
            std::path::Path::new("/does-not-exist/invalid.svg"),
            &Cancel::default(),
        );
        assert!(invalid.is_err());
        workflow.finish(stamp);
        assert_eq!(s.document().source(), source);
        assert_eq!(s.revision(), revision);
        assert_eq!(s.selection(), &selected);
        assert!(s.is_dirty());
        assert_eq!(workflow.title(), "working.svg");
        assert!(!workflow.blocks_edits);
    }
    #[test]
    fn successful_import_returns_to_select_but_failure_preserves_tool_and_document() {
        let mut s = new_model(blank(), None);
        s.tool = Tool::Pen;
        s.settings = true;
        let valid = SvgDocument::parse(format!(
            "<svg xmlns='{SVG_NS}' width='100' height='100'><path d='M10 10L40 40'/></svg>"
        ))
        .unwrap();
        assert_eq!(apply_import(&mut s, &valid).unwrap(), 1);
        assert_eq!(s.tool, Tool::Select);
        assert!(!s.settings);
        assert_eq!(s.session.selection().selected.len(), 1);
        s.tool = Tool::Pen;
        s.settings = true;
        let before = s.session.document().source().to_string();
        let selection = s.session.selection().clone();
        let revision = s.session.revision();
        let bad = SvgDocument::parse(format!(
            "<svg xmlns='{SVG_NS}'><style>path{{fill:red}}</style><path d='M10 10L40 40'/></svg>"
        ))
        .unwrap();
        assert!(apply_import(&mut s, &bad).is_err());
        assert_eq!(s.tool, Tool::Pen);
        assert!(s.settings);
        assert_eq!(s.session.document().source(), before);
        assert_eq!(s.session.selection(), &selection);
        assert_eq!(s.session.revision(), revision);
    }
}
