// SPDX-License-Identifier: GPL-3.0-or-later
//! Native family shell; document commands retain their existing Session owners.
use super::*;

/// Installs shared presentation and the embedded icon for this display.
pub fn install_style() {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    creatiator::install_styles(&display, None);
    // Native runs and packages read the same icon without a per-launch cache write.
    gio::resources_register_include!("bezziator.gresource")
        .expect("the compiled Bezziator icon resource is valid");
    gtk::IconTheme::for_display(&display).add_resource_path("/org/bezziator/Editor/icons");
}
fn category(id: &str) -> &'static str {
    match id {
        "new" | "open" | "save" | "save-as" | "import-svg" | "close" | "cancel-file" | "quit" => {
            "File"
        }
        "undo" | "redo" | "cancel" | "copy-path" | "copy-local-d" => "Edit",
        "settings" | "back" | "fit" | "zoom-in" | "zoom-out" | "pan-left" | "pan-right"
        | "pan-up" | "pan-down" | "hide-selected" | "hide-unselected" | "reveal"
        | "focus-selection" | "frame-selection" | "return-view" => "View",
        "help" | "shortcuts" | "about" => "Help",
        id if id.starts_with("all")
            || id.starts_with("pattern-")
            || matches!(
                id,
                "none"
                    | "invert-selection"
                    | "same-kind"
                    | "linked"
                    | "deselect-linked"
                    | "shortest-route"
                    | "box"
            ) =>
        {
            "Select"
        }
        id if id.starts_with("reference-")
            || id.starts_with("cursor-")
            || matches!(
                id,
                "search"
                    | "select"
                    | "pen"
                    | "mode"
                    | "draw-straight"
                    | "draw-curve"
                    | "continue-drawing"
                    | "finish"
                    | "close-pen"
                    | "primitive-line"
                    | "primitive-triangle"
                    | "primitive-square"
                    | "primitive-circle"
            ) =>
        {
            "Tools"
        }
        _ => "Path",
    }
}
pub fn menu() -> gio::Menu {
    let root = gio::Menu::new();
    for group in ["File", "Edit", "View", "Select", "Path", "Tools", "Help"] {
        let submenu = gio::Menu::new();
        let first: &[&str] = match group {
            "File" => &[
                "new",
                "open",
                "save",
                "save-as",
                "import-svg",
                "cancel-file",
                "close",
            ],
            "Edit" => &["undo", "redo"],
            "View" => &["settings", "fit", "zoom-in", "zoom-out"],
            "Help" => &["shortcuts", "help", "about"],
            _ => &[],
        };
        let append = |id: &str, label: &str, key: &str| {
            let label = match id {
                "new" => "New",
                "open" => "Open…",
                "save" => "Save",
                "save-as" => "Save As…",
                "close" => "Close",
                "quit" => "Quit",
                _ => label,
            };
            let key = if matches!(
                id,
                "new"
                    | "open"
                    | "save"
                    | "save-as"
                    | "close"
                    | "quit"
                    | "settings"
                    | "fit"
                    | "zoom-in"
                    | "zoom-out"
                    | "help"
                    | "shortcuts"
            ) {
                ""
            } else {
                key
            };
            let text = if key.is_empty() {
                label.into()
            } else {
                format!("{label}    {key}")
            };
            submenu.append(Some(&text), Some(&format!("win.{id}")));
        };
        for id in first {
            if let Some((id, label, key)) = COMMANDS.iter().find(|c| c.0 == *id) {
                append(id, label, key);
            }
        }
        for (id, label, key) in COMMANDS {
            if category(id) == group && !first.contains(id) {
                append(id, label, key);
            }
        }
        root.append_submenu(Some(group), &submenu);
    }
    root
}
// GTK's generated menu item can omit its own name while its visible child label is named.
// Supply that existing label without replacing native menu roles/actions/sensitivity.
pub fn label_menu(button: &gtk::MenuButton) {
    if let Some(popover) = button.popover() {
        popover.connect_map(|p| {
            let p = p.clone();
            glib::idle_add_local_once(move || label_menu_items(p.upcast_ref()));
        });
    }
}
fn label_menu_items(widget: &gtk::Widget) {
    if widget.accessible_role() == gtk::AccessibleRole::MenuItem {
        if let Some(label) = first_label(widget) {
            widget.reset_relation(gtk::AccessibleRelation::LabelledBy);
            widget.update_property(&[gtk::accessible::Property::Label(&label.text())]);
        }
        return;
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        label_menu_items(&current);
        child = current.next_sibling();
    }
}
fn first_label(widget: &gtk::Widget) -> Option<gtk::Label> {
    if let Some(label) = widget.downcast_ref::<gtk::Label>()
        && !label.text().is_empty()
    {
        return Some(label.clone());
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(label) = first_label(&current) {
            return Some(label);
        }
        child = current.next_sibling();
    }
    None
}
pub fn install_navigation(ui: &Rc<Ui>, menu: &gtk::MenuButton) {
    menu.update_property(&[gtk::accessible::Property::Label("Main Menu")]);
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = Rc::downgrade(ui);
    let menu = menu.downgrade();
    keys.connect_key_pressed(move |_, key, _, mods| {
        if mods.contains(gdk::ModifierType::CONTROL_MASK)
            && (key == gdk::Key::question
                || (key == gdk::Key::slash && mods.contains(gdk::ModifierType::SHIFT_MASK)))
            && !mods.intersects(
                gdk::ModifierType::ALT_MASK
                    | gdk::ModifierType::SUPER_MASK
                    | gdk::ModifierType::META_MASK,
            )
        {
            if let Some(ui) = weak.upgrade() {
                invoke(&ui, "shortcuts");
            }
            return glib::Propagation::Stop;
        }
        if !mods.is_empty() {
            return glib::Propagation::Proceed;
        }
        if key == gdk::Key::F10 {
            if let Some(menu) = menu.upgrade() {
                menu.popup();
            }
        } else if key == gdk::Key::F6 {
            if let Some(ui) = weak.upgrade() {
                let canvas_focus = ui.canvas.has_focus();
                if canvas_focus {
                    let mut state = ui.state.borrow_mut();
                    if let Err(error) = prepare_inspector_toggle(&mut state) {
                        state.status = error.to_string();
                        drop(state);
                        refresh(&ui);
                        return glib::Propagation::Stop;
                    }
                    state.inspector_visible = true;
                    state.settings = true;
                    drop(state);
                    refresh(&ui);
                    ui.responsive.focus_settings();
                } else {
                    invoke(&ui, "back");
                    ui.canvas.grab_focus();
                }
            }
        } else {
            return glib::Propagation::Proceed;
        }
        glib::Propagation::Stop
    });
    if let Some(window) = ui.window.upgrade() {
        window.add_controller(keys);
    }
}
pub fn dialog_header(window: &impl IsA<gtk::Window>, title: &str) {
    let window: &gtk::Window = window.as_ref();
    window.add_css_class("creative-suite");
    let header = gtk::HeaderBar::new();
    header.add_css_class("suite-header");
    let label = gtk::Label::new(Some(title));
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    header.set_title_widget(Some(&label));
    window.set_titlebar(Some(&header));
}
/// Presents native help, shortcuts or About without changing document authority.
/// About reads the build's Cargo metadata and exposes its repository as a native link.
pub fn information(ui: &Rc<Ui>, command: &str) {
    let Some(parent) = ui.window.upgrade() else {
        return;
    };
    let focus = gtk::prelude::GtkWindowExt::focus(&parent);
    files::cancel_preview(&mut ui.state.borrow_mut());
    refresh(ui);
    let (title, text) = match command {
        "shortcuts" => (
            "Keyboard Shortcuts",
            format!(
                "Application keys\nCtrl+N New · Ctrl+O Open · Ctrl+S Save · Ctrl+Shift+S Save As\nCtrl+W / Ctrl+Q Close · Ctrl+, Settings · F1 Help · Ctrl+? Shortcuts\nF10 Main Menu · F6 Canvas / Settings · Ctrl+0 Fit · Ctrl++ / Ctrl+− Zoom\n\nCanvas keys (text fields keep native editing)\n{}\nCtrl+Y also redoes on the canvas. Tab navigates native controls; on the canvas it toggles Object/Edit. Escape cancels edits and dismisses dialogs.\n\nThe path canvas exposes a name and keyboard commands. Spatial node/handle editing does not yet provide a complete screen-reader interface.",
                COMMANDS
                    .iter()
                    .filter(|c| !c.2.is_empty())
                    .map(|(_, label, key)| format!("{key}   {label}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            ),
        ),
        "about" => (
            "About Bezziator",
            format!(
                "Bezziator {}\n\nA native path and node editor with Blender-style canvas interaction and source-preserving SVG documents.\n\nCopyright © 2026 Richard Perry\nGNU General Public License version 3 or later ({}).\n\nBuilt with Rust, GTK4, Cairo and resvg.\nApplication ID: org.bezziator.Editor",
                env!("CARGO_PKG_VERSION"),
                env!("CARGO_PKG_LICENSE")
            ),
        ),
        _ => (
            "Bezziator Help",
            include_str!("../../../docs/USING_BEZZIATOR.md")
                .split_once("\n\n")
                .map_or("", |(_, body)| body)
                .to_string(),
        ),
    };
    let window = gtk::Window::builder()
        .title(title)
        .accessible_role(gtk::AccessibleRole::Dialog)
        .destroy_with_parent(true)
        .transient_for(&parent)
        .modal(true)
        .default_width(560)
        .default_height(540)
        .build();
    dialog_header(&window, title);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    content.add_css_class("suite-dialog-content");
    let label = gtk::TextView::new();
    label.buffer().set_text(&text);
    label.set_editable(false);
    label.set_cursor_visible(false);
    label.set_wrap_mode(gtk::WrapMode::WordChar);
    label.update_property(&[gtk::accessible::Property::Label(title)]);
    let scroll = gtk::ScrolledWindow::builder()
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&label)
        .build();
    let heading = gtk::Label::new(Some(title));
    heading.set_xalign(0.);
    heading.add_css_class("suite-section-title");
    content.append(&heading);
    content.append(&scroll);
    if command == "about" {
        let repository =
            gtk::LinkButton::with_label(env!("CARGO_PKG_REPOSITORY"), "GitHub repository");
        repository.set_halign(gtk::Align::Start);
        content.append(&repository);
    }
    let close = gtk::Button::with_mnemonic("_Close");
    close.add_css_class("suite-dialog-actions");
    content.append(&close);
    window.set_child(Some(&content));
    window.set_default_widget(Some(&close));
    let weak = window.downgrade();
    close.connect_clicked(move |_| {
        if let Some(w) = weak.upgrade() {
            w.close();
        }
    });
    let keys = gtk::EventControllerKey::new();
    let weak = window.downgrade();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gdk::Key::Escape {
            if let Some(w) = weak.upgrade() {
                w.close();
            }
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    window.add_controller(keys);
    window.connect_close_request(move |_| {
        if let Some(focus) = &focus {
            focus.grab_focus();
        }
        glib::Propagation::Proceed
    });
    window.present();
    close.grab_focus();
}
