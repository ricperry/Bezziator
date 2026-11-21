// SPDX-License-Identifier: GPL-3.0-or-later
//! Dedicated async conversion owner. Workers never receive GTK or mutable Session state.
use super::*;
use bezziator_session::{QuadraticDetails, QuadraticPlan};
use bezziator_svg::ConversionCancel;
use std::{
    cell::Cell,
    collections::VecDeque,
    time::{Duration, Instant},
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Idle,
    Preparing,
    Draining,
    Review,
    Receipt,
}
pub(super) struct Workflow {
    phase: Phase,
    job: u64,
    cancel: ConversionCancel,
    parent_alive: bool,
    worker_running: bool,
    started: Instant,
    window: glib::WeakRef<gtk::Window>,
    progress_label: glib::WeakRef<gtk::Label>,
    cancel_button: glib::WeakRef<gtk::Button>,
    trace: VecDeque<serde_json::Value>,
    details: Option<serde_json::Value>,
}
impl Default for Workflow {
    fn default() -> Self {
        Self {
            phase: Phase::Idle,
            job: 0,
            cancel: ConversionCancel::default(),
            parent_alive: true,
            worker_running: false,
            started: Instant::now(),
            window: glib::WeakRef::new(),
            progress_label: glib::WeakRef::new(),
            cancel_button: glib::WeakRef::new(),
            trace: VecDeque::new(),
            details: None,
        }
    }
}
impl Workflow {
    pub fn busy(&self) -> bool {
        self.phase != Phase::Idle
    }
    fn begin(&mut self) -> Result<(ConversionCancel, u64)> {
        if self.busy() || !self.parent_alive {
            return Err(Error(
                "quadratic workflow already occupied or parent destroyed".into(),
            ));
        }
        self.job = self
            .job
            .checked_add(1)
            .ok_or_else(|| Error("quadratic job space exhausted".into()))?;
        self.cancel = ConversionCancel::default();
        self.details = None;
        self.worker_running = true;
        self.phase(Phase::Preparing);
        Ok((self.cancel.clone(), self.job))
    }
    fn cancel_preparation(&mut self) -> bool {
        self.cancel.cancel();
        let changed = self.worker_running && self.phase == Phase::Preparing;
        if changed {
            self.phase(Phase::Draining)
        }
        changed
    }
    fn reap(&mut self, job: u64) -> bool {
        if self.job != job {
            return false;
        }
        self.worker_running = false;
        true
    }
    fn release(&mut self) -> bool {
        if self.worker_running {
            return false;
        }
        self.phase(Phase::Idle);
        true
    }
    fn phase(&mut self, phase: Phase) {
        self.phase = phase;
        self.trace
            .push_back(serde_json::json!({"job":self.job,"phase":format!("{phase:?}"),"elapsed_ms":self.started.elapsed().as_millis()}));
        if self.trace.len() > 32 {
            self.trace.pop_front();
        }
    }
    pub fn diagnostic(&self) -> serde_json::Value {
        serde_json::json!({"busy":self.busy(),"phase":format!("{:?}",self.phase),"job":self.job,"parent_alive":self.parent_alive,"worker_running":self.worker_running,"cancel_requested":self.cancel.is_cancelled(),"trace":self.trace,"details":self.details})
    }
}
fn clipped(s: &str, n: usize) -> String {
    let mut i = s.chars();
    let mut s: String = i.by_ref().take(n).collect();
    if i.next().is_some() {
        s.push('…')
    }
    s
}
fn label(s: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(s));
    l.set_wrap(true);
    l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    l.set_xalign(0.);
    l.set_selectable(true);
    l
}
fn restore(ui: &Rc<Ui>, focus: Option<glib::WeakRef<gtk::Widget>>) {
    if !ui.state.borrow().quadratics.parent_alive {
        return;
    }
    let Some(parent) = ui.window.upgrade().filter(|w| w.is_visible()) else {
        return;
    };
    let valid = |w: &gtk::Widget| {
        w.is_mapped()
            && w.is_sensitive()
            && w.root().as_ref() == Some(parent.upcast_ref::<gtk::Root>())
    };
    if let Some(w) = focus.and_then(|w| w.upgrade()).filter(&valid)
        && w.grab_focus()
    {
        return;
    }
    if valid(ui.canvas.upcast_ref()) && ui.canvas.grab_focus() {
        return;
    }
    parent.child_focus(gtk::DirectionType::TabForward);
}
fn finish(ui: &Rc<Ui>, focus: Option<glib::WeakRef<gtk::Widget>>, message: &str) {
    let window = {
        let mut s = ui.state.borrow_mut();
        if !s.quadratics.release() {
            return;
        }
        let w = s.quadratics.window.upgrade();
        s.quadratics.window.set(None::<&gtk::Window>);
        s.status = message.into();
        w
    };
    if let Some(w) = window {
        w.destroy()
    }
    if ui.state.borrow().quadratics.parent_alive {
        refresh(ui);
        restore(ui, focus)
    }
}
pub fn parent_destroyed(ui: &Rc<Ui>) {
    let mut s = ui.state.borrow_mut();
    s.quadratics.parent_alive = false;
    s.quadratics.cancel_preparation();
}
fn request_cancel(ui: &Rc<Ui>) {
    let (window, label, button) = {
        let mut s = ui.state.borrow_mut();
        if !s.quadratics.cancel_preparation() {
            return;
        }
        s.status = "Canceling quadratic preparation…".into();
        (
            s.quadratics.window.upgrade(),
            s.quadratics.progress_label.upgrade(),
            s.quadratics.cancel_button.upgrade(),
        )
    };
    if let Some(w) = window {
        w.set_title(Some("Canceling…"))
    }
    if let Some(l) = label {
        l.set_text("Canceling… The document is unchanged.")
    }
    if let Some(b) = button {
        b.set_sensitive(false)
    }
    refresh(ui);
}
fn shell(parent: &gtk::ApplicationWindow, title: &str) -> (gtk::Window, gtk::Box) {
    let w = gtk::Window::builder()
        .title(title)
        .accessible_role(gtk::AccessibleRole::Dialog)
        .modal(true)
        .transient_for(parent)
        .destroy_with_parent(true)
        .default_width(520)
        .default_height(480)
        .build();
    let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
    crate::shell::dialog_header(&w, title);
    b.add_css_class("suite-dialog-content");
    for side in [
        gtk::PositionType::Top,
        gtk::PositionType::Bottom,
        gtk::PositionType::Left,
        gtk::PositionType::Right,
    ] {
        match side {
            gtk::PositionType::Top => b.set_margin_top(12),
            gtk::PositionType::Bottom => b.set_margin_bottom(12),
            gtk::PositionType::Left => b.set_margin_start(12),
            _ => b.set_margin_end(12),
        }
    }
    w.set_child(Some(&b));
    (w, b)
}
fn escape(w: &gtk::Window, callback: impl Fn() + 'static) {
    let cb = Rc::new(callback);
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gdk::Key::Escape {
            cb();
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    w.add_controller(keys);
}
pub fn start(ui: &Rc<Ui>) {
    let Some(parent) = ui.window.upgrade() else {
        return;
    };
    let focus = gtk::prelude::GtkWindowExt::focus(&parent).map(|w| w.downgrade());
    let request = {
        let mut s = ui.state.borrow_mut();
        files::cancel_preview(&mut s);
        match s.session.capture_quadratic_conversion(0.01) {
            Ok(r) => r,
            Err(e) => {
                s.status = e.to_string();
                drop(s);
                refresh(ui);
                return;
            }
        }
    };
    let (cancel, job) = {
        let mut s = ui.state.borrow_mut();
        let q = &mut s.quadratics;
        match q.begin() {
            Ok(job) => job,
            Err(e) => {
                s.status = e.to_string();
                drop(s);
                refresh(ui);
                return;
            }
        }
    };
    let (w, b) = shell(&parent, "Preparing quadratic conversion");
    w.set_default_height(180);
    let progress_label =
        label("Preparing selected paths. The document stays unchanged until you confirm.");
    b.append(&progress_label);
    ui.state
        .borrow_mut()
        .quadratics
        .progress_label
        .set(Some(&progress_label));
    let cancel_button = gtk::Button::with_label("Cancel");
    b.append(&cancel_button);
    ui.state
        .borrow_mut()
        .quadratics
        .cancel_button
        .set(Some(&cancel_button));
    w.set_default_widget(Some(&cancel_button));
    ui.state.borrow_mut().quadratics.window.set(Some(&w));
    let weak = Rc::downgrade(ui);
    cancel_button.connect_clicked(move |_| {
        if let Some(ui) = weak.upgrade() {
            request_cancel(&ui)
        }
    });
    let weak = Rc::downgrade(ui);
    w.connect_close_request(move |_| {
        if let Some(ui) = weak.upgrade() {
            request_cancel(&ui)
        }
        glib::Propagation::Stop
    });
    let weak = Rc::downgrade(ui);
    escape(&w, move || {
        if let Some(ui) = weak.upgrade() {
            request_cancel(&ui)
        }
    });
    refresh(ui);
    w.present();
    cancel_button.grab_focus();
    let ui = ui.clone();
    glib::spawn_future_local(async move {
        // Await the owned handle even after cancellation; dropping it would detach this worker.
        let worker_cancel = cancel.clone();
        let result = gio::spawn_blocking(move || {
            request.compute(worker_cancel, Instant::now() + Duration::from_secs(2))
        })
        .await;
        let valid = {
            let mut s = ui.state.borrow_mut();
            if !s.quadratics.reap(job) {
                return;
            }
            s.quadratics.parent_alive && s.quadratics.job == job && !cancel.is_cancelled()
        };
        if !valid {
            drop(result);
            finish(&ui, focus, "Quadratic conversion canceled");
            return;
        }
        let plan = match result {
            Ok(Ok(plan)) => plan,
            Ok(Err(e)) => {
                finish(&ui, focus, &e.to_string());
                return;
            }
            Err(_) => {
                finish(&ui, focus, "Quadratic worker failed; document unchanged");
                return;
            }
        };
        let current = ui.state.borrow().session.validate_quadratic_plan(&plan);
        if let Err(e) = current {
            drop(plan);
            finish(&ui, focus, &e.to_string());
            return;
        }
        if !plan.changed() {
            drop(plan);
            finish(&ui, focus, "No selected quadratics to convert");
            return;
        }
        let previous = { ui.state.borrow().quadratics.window.upgrade() };
        if let Some(w) = previous {
            w.destroy()
        }
        show_details(&ui, plan.details(), Some(plan), focus, None);
    });
}
struct DetailView {
    ui: std::rc::Weak<Ui>,
    details: QuadraticDetails,
    receipt: Option<(u64, u64, u64)>,
    query: gtk::SearchEntry,
    rows: gtk::Box,
    totals: gtk::Label,
    page: Cell<usize>,
    page_label: gtk::Label,
    previous: gtk::Button,
    next: gtk::Button,
}
impl DetailView {
    fn populate(&self) {
        let (total, mut indices) = self.details.page(&self.query.text(), self.page.get(), 50);
        if indices.is_empty() && self.page.get() > 0 {
            self.page.set(total.saturating_sub(1) / 50);
            indices = self.details.page(&self.query.text(), self.page.get(), 50).1
        }
        while let Some(w) = self.rows.first_child() {
            self.rows.remove(&w)
        }
        for i in &indices {
            let o = &self.details.objects[*i];
            let row = gtk::Box::new(gtk::Orientation::Vertical, 4);
            row.append(&label(&format!(
                "{} · {} converted segments",
                clipped(o.xml_id.as_deref().unwrap_or("Unnamed path"), 70),
                o.segments.len()
            )));
            row.append(&label(&format!("Q: {} · T: {} · dependent rewrites: {}\n{} new Free sides · {}\nBound ≤ {} document units",o.q_count,o.t_count,o.dependency_rewrites,o.materialized_sides,if o.private_updated{"private state updated"}else{"no metadata added"},display_bound(o.bound))));
            let copy = gtk::Button::with_label("Copy full path and segment IDs");
            let details = self.details.clone();
            let index = *i;
            copy.connect_clicked(move |button| {
                let o = &details.objects[index];
                let text = format!(
                    "{}\nObject {}\nSegments {}",
                    o.xml_id.as_deref().unwrap_or("Unnamed path"),
                    o.object.0,
                    o.segments
                        .iter()
                        .map(|id| id.0.to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                button.clipboard().set_text(&text)
            });
            row.append(&copy);
            row.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            self.rows.append(&row)
        }
        self.totals.set_text(&format!(
            "{} matching of {} affected paths",
            total,
            self.details.objects.len()
        ));
        self.page_label.set_text(&format!(
            "Page {} / {}",
            self.page.get() + 1,
            total.div_ceil(50).max(1)
        ));
        self.previous.set_sensitive(self.page.get() > 0);
        self.next.set_sensitive((self.page.get() + 1) * 50 < total);
        if let Some(ui) = self.ui.upgrade() {
            ui.state.borrow_mut().quadratics.details = Some(
                serde_json::json!({"kind":if self.receipt.is_some(){"actual_commit_receipt"}else{"proposal"},"identity_remap":self.details.identity_remap,"receipt":self.receipt.map(|(session,before,after)|serde_json::json!({"session":session,"before_revision":before,"revision":after})),"operation":self.details.operation,"before_sha256":self.details.before_sha256,"after_sha256":self.details.after_sha256,"epsilon":self.details.epsilon,"bound":self.details.certified_bound,"resources":{"model":self.details.resources.model(),"accounted_peak":self.details.resources.accounted_peak,"commands":self.details.resources.visited_commands,"segments":self.details.resources.converted_segments},"query":self.query.text().as_str(),"page":self.page.get(),"total":total,"mounted":indices.len(),"rows":indices.iter().map(|i|{let o=&self.details.objects[*i];serde_json::json!({"object":o.object.0.to_string(),"xml_id":o.xml_id,"segments":o.segments.iter().map(|s|s.0.to_string()).collect::<Vec<_>>(),"q":o.q_count,"t":o.t_count,"dependency_rewrites":o.dependency_rewrites,"materialized_sides":o.materialized_sides,"private_updated":o.private_updated,"bound":o.bound})}).collect::<Vec<_>>()}),
            );
            refresh(&ui)
        }
    }
}
fn show_details(
    ui: &Rc<Ui>,
    details: QuadraticDetails,
    plan: Option<QuadraticPlan>,
    focus: Option<glib::WeakRef<gtk::Widget>>,
    receipt: Option<(u64, u64, u64)>,
) {
    let Some(parent) = ui.window.upgrade() else {
        return;
    };
    let review = plan.is_some();
    ui.state.borrow_mut().quadratics.phase(if review {
        Phase::Review
    } else {
        Phase::Receipt
    });
    let (w, b) = shell(
        &parent,
        if review {
            "Convert quadratics to cubics?"
        } else {
            "Last quadratic conversion"
        },
    );
    // Leave room for window decorations while using the parent's available allocation.
    w.set_default_size(
        parent.width().saturating_sub(32).clamp(320, 680),
        parent.height().saturating_sub(64).clamp(360, 840),
    );
    ui.state.borrow_mut().quadratics.window.set(Some(&w));
    b.append(&label(&format!(
        "{} whole paths · {} segments\nCertified bound ≤ {} document units\nEpsilon: {} document units",
        details.objects.len(),
        details.resources.converted_segments,
        display_bound(details.certified_bound),
        details.epsilon,
    )));
    let advanced = gtk::Expander::new(Some("Certificate and source details"));
    advanced.set_child(Some(&label(&format!("{}\nBefore {}\nAfter {}\n{}: {} accounted bytes; not a process memory limit. Binary64 source/map certificate; painted appearance is not certified.",details.operation,details.before_sha256,details.after_sha256,details.resources.model(),details.resources.accounted_peak))));

    if let Some((session, before, after)) = receipt {
        advanced.set_tooltip_text(Some(&format!(
            "Successful commit · session {session} · revision {before} → {after}"
        )));
    }
    let query = gtk::SearchEntry::new();
    query.set_placeholder_text(Some("Search full path / segment IDs"));
    query.set_hexpand(true);
    b.append(&query);
    let totals = label("");
    b.append(&totals);
    let rows = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    content.append(&label(if review {
        "Converts every quadratic in these paths, including unselected segments. Endpoints and IDs stay unchanged. One undoable edit; no automatic Save."
    } else {
        "Receipt of the successful conversion. Endpoints and IDs stayed unchanged; identity remap is unchanged. Conversion did not save the document."
    }));
    content.append(&advanced);
    content.append(&rows);
    let scroll = gtk::ScrolledWindow::builder()
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&content)
        .build();
    b.append(&scroll);
    let nav = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let previous = gtk::Button::with_label("Previous");
    let next = gtk::Button::with_label("Next");
    let page_label = label("");
    page_label.set_hexpand(true);
    nav.append(&previous);
    nav.append(&page_label);
    nav.append(&next);
    b.append(&nav);
    let view = Rc::new(DetailView {
        ui: Rc::downgrade(ui),
        details,
        receipt,
        query: query.clone(),
        rows,
        totals,
        page: Cell::new(0),
        page_label,
        previous: previous.clone(),
        next: next.clone(),
    });
    let v = Rc::downgrade(&view);
    query.connect_search_changed(move |_| {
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
    let bottom = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let close = gtk::Button::with_label(if review { "Cancel" } else { "Close" });
    bottom.append(&close);
    let plan = Rc::new(RefCell::new(plan));
    let keepalive = Rc::new(RefCell::new(Some(view.clone())));
    let discard = plan.clone();
    let weak_ui = Rc::downgrade(ui);
    w.connect_destroy(move |w| {
        discard.borrow_mut().take();
        keepalive.borrow_mut().take();
        if let Some(ui) = weak_ui.upgrade() {
            let mut s = ui.state.borrow_mut();
            if s.quadratics.window.upgrade().as_ref() == Some(w) {
                s.quadratics.window.set(None::<&gtk::Window>);
                s.quadratics.release();
            }
        }
    });
    if review {
        let accept = gtk::Button::with_label("Convert");
        bottom.append(&accept);
        let ui = ui.clone();
        let plan = plan.clone();
        let focus = focus.clone();
        accept.connect_clicked(move |_| {
            let Some(p) = plan.borrow_mut().take() else {
                return;
            };
            let result = ui.state.borrow_mut().session.commit_quadratic_conversion(p);
            let message = match result {
                Ok(true) => "Quadratics converted · one undoable edit".into(),
                Ok(false) => "No selected quadratics to convert".into(),
                Err(e) => e.to_string(),
            };
            finish(&ui, focus.clone(), &message)
        });
    }
    b.append(&bottom);
    w.set_default_widget(Some(&close));
    let quit = {
        let ui = ui.clone();
        let plan = plan.clone();
        let focus = focus.clone();
        Rc::new(move || {
            plan.borrow_mut().take();
            finish(
                &ui,
                focus.clone(),
                if review {
                    "Quadratic conversion canceled"
                } else {
                    "Conversion receipt closed"
                },
            )
        })
    };
    let quit1 = quit.clone();
    close.connect_clicked(move |_| quit1());
    let quit1 = quit.clone();
    w.connect_close_request(move |_| {
        quit1();
        glib::Propagation::Stop
    });
    let quit1 = quit.clone();
    query.connect_stop_search(move |_| quit1());
    escape(&w, move || quit());
    view.populate();
    w.present();
    close.grab_focus();
}
pub fn receipt(ui: &Rc<Ui>) {
    let Some(parent) = ui.window.upgrade() else {
        return;
    };
    let focus = gtk::prelude::GtkWindowExt::focus(&parent).map(|w| w.downgrade());
    let details = {
        let mut s = ui.state.borrow_mut();
        files::cancel_preview(&mut s);
        s.session.current_quadratic_receipt().map(|r| {
            (
                r.details(),
                (r.session(), r.before_revision().0, r.revision().0),
            )
        })
    };
    if let Some((details, receipt)) = details {
        show_details(ui, details, None, focus, Some(receipt))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn owner_retains_draining_slot_until_reaped() {
        let mut w = Workflow::default();
        let (flag, job) = w.begin().unwrap();
        w.cancel_preparation();
        assert!(flag.is_cancelled());
        assert!(w.begin().is_err());
        assert!(!w.release());
        assert!(w.busy());
        assert!(!w.reap(job + 1));
        assert!(!w.release());
        assert!(w.reap(job));
        assert!(w.release());
        assert!(!w.busy());
        w.parent_alive = false;
        assert!(w.begin().is_err());
    }
    #[test]
    fn trace_is_bounded() {
        let mut w = Workflow::default();
        for _ in 0..100 {
            w.phase(Phase::Preparing)
        }
        assert_eq!(w.trace.len(), 32);
        assert_eq!(clipped("abcdef", 3), "abc…");
    }
}
