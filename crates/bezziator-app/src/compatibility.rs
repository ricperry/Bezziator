// SPDX-License-Identifier: GPL-3.0-or-later
//! Modal read-only adapter for an immutable SVG-owned capability report.
use super::*;
use bezziator_svg::{
    CompatibilityReport, PreviewCapability, PreviewProfile, ReportFilter, Retention,
};
use std::cell::Cell;
const PAGE: usize = 50;
fn clipped(s: &str, n: usize) -> String {
    let mut chars = s.chars();
    let out: String = chars.by_ref().take(n).collect();
    if chars.next().is_some() {
        format!("{out}…")
    } else {
        out
    }
}
fn label(text: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.set_wrap(true);
    l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    l.set_xalign(0.);
    l.set_selectable(true);
    l
}
struct ReportView {
    report: CompatibilityReport,
    revision: u64,
    ui: std::rc::Weak<Ui>,
    query: gtk::SearchEntry,
    filter: gtk::DropDown,
    rows: gtk::Box,
    totals: gtk::Label,
    page_label: gtk::Label,
    previous: gtk::Button,
    next: gtk::Button,
    page: Cell<usize>,
}
impl ReportView {
    fn populate(&self) {
        let filter = match self.filter.selected() {
            1 => ReportFilter::Editing,
            2 => ReportFilter::Preview,
            _ => ReportFilter::All,
        };
        let (total, mut indices) =
            self.report
                .page(filter, &self.query.text(), self.page.get(), PAGE);
        if self.page.get() > 0 && indices.is_empty() {
            self.page.set(total.saturating_sub(1) / PAGE);
            indices = self
                .report
                .page(filter, &self.query.text(), self.page.get(), PAGE)
                .1
        }
        while let Some(child) = self.rows.first_child() {
            self.rows.remove(&child)
        }
        for index in &indices {
            let r = &self.report.rows[*index];
            let l = &r.locator;
            let title = format!(
                "{} · {} · line {}",
                clipped(&l.name, 60),
                clipped(l.xml_id.as_deref().unwrap_or("anonymous"), 80),
                l.line
            );
            let group = gtk::Box::new(gtk::Orientation::Vertical, 4);
            let heading = label(&title);
            heading.add_css_class("heading");
            group.append(&heading);
            let source = match r.retention {
                Retention::BoundPath => "Path geometry binding",
                Retention::PreservedOpaque => "Preserved SVG content",
            };
            let preview = match self.report.effective_preview(r) {
                PreviewCapability::NoKnownLimitation => "no known preview limit",
                PreviewCapability::Limited => "preview limited",
                PreviewCapability::Unavailable => "preview unavailable",
                PreviewCapability::NotApplicable => "not directly drawn",
            };
            let summary = format!(
                "{source}\nObject transforms: {} · Node transforms: {}\n{preview}",
                if r.object_affine {
                    "available"
                } else {
                    "blocked / unsupported"
                },
                if r.partial_geometry && r.node_transform_notice.is_none() {
                    "available"
                } else {
                    "blocked / unsupported"
                }
            );
            group.append(&label(&summary));
            if let Some(notice) = r.node_transform_notice {
                group.append(&label(notice));
            }
            for id in r.local_guards.iter().take(8) {
                let f = &self.report.guards[id.0];
                group.append(&label(&clipped(&f.detail, 220)))
            }
            if r.local_guards.len() > 8 {
                group.append(&label(&format!(
                    "{} further restrictions; search covers every reason",
                    r.local_guards.len() - 8
                )))
            }
            for issue in &r.preview_issues {
                group.append(&label(&clipped(&issue.detail(), 600)))
            }
            let advanced = gtk::Expander::builder().label("Source details").build();
            let details = format!(
                "Snapshot node {} · bytes {}..{} · object {:?}\nNamespace: {}\n{}",
                l.node,
                l.range.start,
                l.range.end,
                l.object,
                clipped(l.namespace.as_deref().unwrap_or("none"), 240),
                clipped(&self.report.row_details(*index), 2200)
            );
            advanced.set_child(Some(&label(&details)));
            group.append(&advanced);
            group.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            self.rows.append(&group);
        }
        self.totals.set_text(&format!(
            "{total} matching of {} source elements",
            self.report.rows.len()
        ));
        self.page_label.set_text(&format!(
            "Page {} of {}",
            self.page.get() + 1,
            total.div_ceil(PAGE).max(1)
        ));
        self.previous.set_sensitive(self.page.get() > 0);
        self.next
            .set_sensitive((self.page.get() + 1) * PAGE < total);
        if let Some(ui) = self.ui.upgrade() {
            let mut s = ui.state.borrow_mut();
            s.compatibility_state = Some(
                serde_json::json!({"open":true,"source_sha256":self.report.token.source_sha256.iter().map(|b|format!("{b:02x}")).collect::<String>(),"profile":self.report.token.profile,"text_enabled":self.report.token.text_enabled,"images_denied":self.report.token.images_denied,"render_generation":self.report.token.generation,"revision":self.revision,"elements":self.report.counts.elements,"bound_paths":self.report.counts.bound_paths,"opaque_elements":self.report.counts.opaque_elements,"object_editable":self.report.counts.object_editable,"partial_editable":self.report.counts.partial_editable,"preview_limited":self.report.counts.preview_limited,"preview_unavailable":self.report.counts.preview_unavailable,"global_findings":self.report.global_guards.len(),"document_preview":self.report.document_preview.iter().map(|i|format!("{i:?}")).collect::<Vec<_>>(),"query":self.query.text().as_str(),"filter":format!("{filter:?}"),"page":self.page.get(),"matched":total,"mounted":indices.len(),"rows":indices.iter().map(|i|{let r=&self.report.rows[*i];serde_json::json!({"node":r.locator.node,"name":r.locator.name,"xml_id":r.locator.xml_id,"object":r.locator.object.map(|o|o.0.to_string()),"line":r.locator.line,"range":[r.locator.range.start,r.locator.range.end],"local_findings":r.local_guards.iter().map(|i|i.0).collect::<Vec<_>>(),"preview":format!("{:?}",self.report.effective_preview(r)),"issues":r.preview_issues.iter().map(|i|format!("{i:?}")).collect::<Vec<_>>()})}).collect::<Vec<_>>()}),
            );
            drop(s);
            refresh(&ui);
        }
    }
}
pub(super) fn document_summary(document: &SvgDocument) -> String {
    let report = document.compatibility_report(PreviewProfile::cpu(), 0);
    format!(
        "{} paths: {} node-editable · {} preserved source elements · {} preview limits. Compatibility… explains each object; Tab edits a selected path.",
        report.counts.bound_paths,
        report.counts.partial_editable,
        report.counts.opaque_elements,
        report.counts.preview_limited + report.counts.preview_unavailable
    )
}
pub fn show(ui: &Rc<Ui>) {
    let Some(parent) = ui.window.upgrade() else {
        return;
    };
    let focus = gtk::prelude::GtkWindowExt::focus(&parent).map(|w| w.downgrade());
    let (report, revision) = {
        let mut s = ui.state.borrow_mut();
        files::cancel_preview(&mut s);
        let _ = view::ensure_preview(&mut s);
        let generation = s.render_generation;
        let mut report = s
            .session
            .document()
            .compatibility_report(PreviewProfile::cpu(), generation);
        if let Some(attempt) = &s.preview_attempt {
            report.merge_many(attempt.observations.clone());
        }
        s.compatibility_busy = true;
        (report, s.session.revision().0)
    };
    let window = gtk::Window::builder()
        .title("Document Compatibility")
        .accessible_role(gtk::AccessibleRole::Dialog)
        .transient_for(&parent)
        .modal(true)
        .destroy_with_parent(true)
        .default_width(560)
        .default_height(640)
        .build();
    ui.state.borrow_mut().compatibility_window = window.downgrade();
    let outer = gtk::Box::new(gtk::Orientation::Vertical, 8);
    crate::shell::dialog_header(&window, "Document Compatibility");
    outer.add_css_class("suite-dialog-content");
    outer.set_margin_start(12);
    outer.set_margin_end(12);
    outer.set_margin_top(12);
    outer.set_margin_bottom(12);
    let counts = report.counts;
    let summary = label(&format!(
        "SVG: {} elements · {} path bindings\nPath transforms: {} object / {} node\nPreview: {} limited / {} unavailable",
        counts.elements,
        counts.bound_paths,
        counts.object_editable,
        counts.partial_editable,
        counts.preview_limited,
        counts.preview_unavailable
    ));
    summary.set_tooltip_text(Some("Editing counts refer to paths. Preview categories are independent of editing permission; no known limitation does not prove fidelity."));
    outer.append(&summary);
    outer.append(&label(
        "SVG source is retained; preview limits do not remove content. Open mixed SVGs to edit supported paths in place. Live text uses installed fonts; bounded embedded PNG/JPEG/WebP images preview. Linked or unsupported images stay preserved with an actionable notice below. Select a path, convert its arcs if needed, then Tab to edit its nodes.",
    ));
    let query = gtk::SearchEntry::new();
    query.set_placeholder_text(Some("Search names, IDs and reasons"));
    query.update_property(&[gtk::accessible::Property::Label("Search compatibility")]);
    outer.append(&query);
    let filter =
        gtk::DropDown::from_strings(&["All source elements", "Editing limits", "Preview limits"]);
    filter.update_property(&[gtk::accessible::Property::Label("Compatibility filter")]);
    outer.append(&filter);
    let totals = label("");
    outer.append(&totals);
    let scroll = gtk::ScrolledWindow::builder()
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    let globals = gtk::Expander::builder()
        .label("Shared document findings and preview profile")
        .build();
    let globalbox = gtk::Box::new(gtk::Orientation::Vertical, 4);
    globalbox.append(&label(&format!(
        "{} preserved opaque elements. No known preview limit does not prove fidelity.",
        report.counts.opaque_elements
    )));
    globalbox.append(&label(&format!(
        "{} · captured revision {}",
        report.profile.id, revision
    )));
    for id in &report.global_guards {
        let f = &report.guards[id.0];
        globalbox.append(&label(&format!(
            "Finding {} · {:?} · {} source origins\n{}",
            id.0,
            f.code,
            f.origins.len(),
            clipped(&f.detail, 300)
        )));
        for origin in f.origins.iter().take(3) {
            globalbox.append(&label(&clipped(&report.origin_details(origin), 260)));
        }
    }
    for i in &report.document_preview {
        globalbox.append(&label(&clipped(&i.detail(), 600)))
    }
    globals.set_child(Some(&globalbox));
    content.append(&globals);
    let rows = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.append(&rows);
    scroll.set_child(Some(&content));
    outer.append(&scroll);
    let paging = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let previous = gtk::Button::with_label("Previous");
    let next = gtk::Button::with_label("Next");
    let page_label = label("");
    page_label.set_hexpand(true);
    paging.append(&previous);
    paging.append(&page_label);
    paging.append(&next);
    outer.append(&paging);
    let close = gtk::Button::with_mnemonic("_Close");
    close.update_property(&[gtk::accessible::Property::Label(
        "Close compatibility report",
    )]);
    outer.append(&close);
    window.set_child(Some(&outer));
    let view = Rc::new(ReportView {
        report,
        revision,
        ui: Rc::downgrade(ui),
        query: query.clone(),
        filter: filter.clone(),
        rows,
        totals,
        page_label,
        previous: previous.clone(),
        next: next.clone(),
        page: Cell::new(0),
    });
    let v = Rc::downgrade(&view);
    query.connect_search_changed(move |_| {
        if let Some(v) = v.upgrade() {
            v.page.set(0);
            v.populate()
        }
    });
    let v = Rc::downgrade(&view);
    filter.connect_selected_notify(move |_| {
        if let Some(v) = v.upgrade() {
            v.page.set(0);
            v.populate()
        }
    });
    let v = Rc::downgrade(&view);
    previous.connect_clicked(move |_| {
        if let Some(v) = v.upgrade() {
            v.page.set(v.page.get().saturating_sub(1));
            v.populate()
        }
    });
    let v = Rc::downgrade(&view);
    next.connect_clicked(move |_| {
        if let Some(v) = v.upgrade() {
            v.page.set(v.page.get() + 1);
            v.populate()
        }
    });
    let owner = RefCell::new(Some(view.clone()));
    window.connect_destroy(move |_| {
        owner.borrow_mut().take();
    });

    let w = window.downgrade();
    close.connect_clicked(move |_| {
        if let Some(w) = w.upgrade() {
            w.close()
        }
    });
    let w = window.downgrade();
    query.connect_stop_search(move |_| {
        if let Some(w) = w.upgrade() {
            w.close()
        }
    });
    let keys = gtk::EventControllerKey::new();
    let w = window.downgrade();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gdk::Key::Escape {
            if let Some(w) = w.upgrade() {
                w.close()
            }
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    window.add_controller(keys);
    let weak = Rc::downgrade(ui);
    let closing = Cell::new(false);
    window.connect_close_request(move |_| {
        if closing.replace(true) {
            return glib::Propagation::Proceed;
        }
        let weak = weak.clone();
        let focus = focus.clone();
        glib::idle_add_local_once(move || {
            if let Some(ui) = weak.upgrade() {
                let mut s = ui.state.borrow_mut();
                s.compatibility_busy = false;
                s.compatibility_window = glib::WeakRef::new();
                if let Some(v) = &mut s.compatibility_state {
                    v["open"] = false.into()
                }
                drop(s);
                refresh(&ui);
                if let Some(w) = focus
                    .and_then(|w| w.upgrade())
                    .filter(|w| w.is_visible() && w.is_sensitive())
                {
                    w.grab_focus();
                } else {
                    ui.canvas.grab_focus();
                }
            }
        });
        glib::Propagation::Proceed
    });
    view.populate();
    window.present();
    query.grab_focus();
}
