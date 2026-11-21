// SPDX-License-Identifier: GPL-3.0-or-later
//! Canvas-only relative pointer capture. GDK remains the sole reader/owner of its display.
use super::*;
use std::{
    ffi::c_void,
    time::{Duration, Instant},
};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle,
    backend::{Backend, ObjectId},
    protocol::{
        wl_compositor::WlCompositor,
        wl_pointer::WlPointer,
        wl_region::WlRegion,
        wl_registry::{self, WlRegistry},
        wl_surface::WlSurface,
    },
};
use wayland_protocols::wp::{
    pointer_constraints::zv1::client::{
        zwp_locked_pointer_v1::{self, ZwpLockedPointerV1},
        zwp_pointer_constraints_v1::{self, ZwpPointerConstraintsV1},
    },
    relative_pointer::zv1::client::{
        zwp_relative_pointer_manager_v1::ZwpRelativePointerManagerV1,
        zwp_relative_pointer_v1::{self, ZwpRelativePointerV1},
    },
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Arming,
    Pending,
    Locked,
    Bounded,
}
#[derive(Clone, Debug)]
pub struct Motion {
    pub phase: Phase,
    pub epoch: u64,
    pub position: (f64, f64),
    pub physical: (f64, f64),
    pub size: (f64, f64),
    pub relative_events: u64,
    pub relative_total: (f64, f64),
    pub reason: Option<String>,
}
impl Default for Motion {
    fn default() -> Self {
        Self {
            phase: Phase::Idle,
            epoch: 0,
            position: (0., 0.),
            physical: (0., 0.),
            size: (1., 1.),
            relative_events: 0,
            relative_total: (0., 0.),
            reason: None,
        }
    }
}
impl Motion {
    pub fn absolute(&mut self, p: (f64, f64)) -> Option<(f64, f64)> {
        self.physical = p;
        if self.phase == Phase::Locked {
            None
        } else {
            self.position = p;
            Some(p)
        }
    }
    pub fn arm(&mut self, epoch: u64, p: (f64, f64), size: (f64, f64)) {
        self.phase = Phase::Arming;
        self.epoch = epoch;
        self.position = p;
        self.physical = p;
        self.size = size;
        self.relative_events = 0;
        self.relative_total = (0., 0.);
        self.reason = None;
    }
    pub fn activate(&mut self, last: (f64, f64)) {
        self.phase = Phase::Locked;
        self.position = last;
        self.reason = None;
    }
    pub fn relative(&mut self, d: (f64, f64)) -> Result<Option<(f64, f64)>> {
        finite(&[d.0, d.1])?;
        if self.phase != Phase::Locked {
            return Ok(None);
        }
        let p = (self.position.0 + d.0, self.position.1 + d.1);
        finite(&[p.0, p.1])?;
        self.position = p;
        self.relative_events += 1;
        self.relative_total.0 += d.0;
        self.relative_total.1 += d.1;
        Ok(Some(p))
    }
    pub fn event_point(&self, p: (f64, f64)) -> (f64, f64) {
        if self.phase == Phase::Locked {
            self.position
        } else {
            p
        }
    }
    pub fn wrapped(&self) -> (f64, f64) {
        (
            self.position.0.rem_euclid(self.size.0.max(1.)),
            self.position.1.rem_euclid(self.size.1.max(1.)),
        )
    }
    pub fn finish(&mut self) -> (f64, f64) {
        self.phase = Phase::Idle;
        self.physical
    }
    pub fn diagnostic(&self) -> serde_json::Value {
        serde_json::json!({"phase":format!("{:?}",self.phase),"epoch":self.epoch,"virtual":self.position,"physical":self.physical,"wrapped":self.wrapped(),"size":self.size,"relative_events":self.relative_events,"relative_total":self.relative_total,"reason":self.reason})
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct SurfaceInfo {
    id: usize,
    width: i32,
    height: i32,
    scale: i32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}
impl SurfaceInfo {
    fn same_surface(self, b: Self) -> bool {
        self.id == b.id && self.width == b.width && self.height == b.height && self.scale == b.scale
    }
}
#[derive(Clone, Debug)]
enum Signal {
    Locked(u64),
    Unlocked(u64),
    Relative(u64, f64, f64),
    GlobalLost,
}
#[derive(Default)]
struct WireState {
    compositor: Option<WlCompositor>,
    constraints: Option<ZwpPointerConstraintsV1>,
    relative: Option<ZwpRelativePointerManagerV1>,
    globals: BTreeSet<u32>,
    signals: Vec<Signal>,
}
impl Dispatch<WlRegistry, ()> for WireState {
    fn event(
        s: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } => {
                if interface == WlCompositor::interface().name {
                    s.compositor = Some(registry.bind(name, version.min(1), qh, ()));
                    s.globals.insert(name);
                } else if interface == ZwpPointerConstraintsV1::interface().name {
                    s.constraints = Some(registry.bind(name, version.min(1), qh, ()));
                    s.globals.insert(name);
                } else if interface == ZwpRelativePointerManagerV1::interface().name {
                    s.relative = Some(registry.bind(name, version.min(1), qh, ()));
                    s.globals.insert(name);
                }
            }
            wl_registry::Event::GlobalRemove { name } if s.globals.remove(&name) => {
                s.signals.push(Signal::GlobalLost);
            }
            _ => (),
        }
    }
}
impl Dispatch<ZwpLockedPointerV1, u64> for WireState {
    fn event(
        s: &mut Self,
        _: &ZwpLockedPointerV1,
        event: zwp_locked_pointer_v1::Event,
        epoch: &u64,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwp_locked_pointer_v1::Event::Locked => s.signals.push(Signal::Locked(*epoch)),
            zwp_locked_pointer_v1::Event::Unlocked => s.signals.push(Signal::Unlocked(*epoch)),
            _ => (),
        }
    }
}
impl Dispatch<ZwpRelativePointerV1, u64> for WireState {
    fn event(
        s: &mut Self,
        _: &ZwpRelativePointerV1,
        event: zwp_relative_pointer_v1::Event,
        epoch: &u64,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwp_relative_pointer_v1::Event::RelativeMotion { dx, dy, .. } = event {
            s.signals.push(Signal::Relative(*epoch, dx, dy));
        }
    }
}
wayland_client::delegate_noop!(WireState:ignore WlCompositor);
wayland_client::delegate_noop!(WireState:ignore WlRegion);
wayland_client::delegate_noop!(WireState:ignore ZwpPointerConstraintsV1);
wayland_client::delegate_noop!(WireState:ignore ZwpRelativePointerManagerV1);
unsafe extern "C" {
    fn gdk_wayland_display_get_type() -> usize;
    fn gdk_wayland_surface_get_type() -> usize;
    fn gdk_wayland_device_get_type() -> usize;
    fn gdk_wayland_display_get_wl_display(display: *mut gdk::ffi::GdkDisplay) -> *mut c_void;
    fn gdk_wayland_surface_get_wl_surface(surface: *mut gdk::ffi::GdkSurface) -> *mut c_void;
    fn gdk_wayland_device_get_wl_pointer(device: *mut gdk::ffi::GdkDevice) -> *mut c_void;
}
fn wayland_type(object: &impl IsA<glib::Object>, get: unsafe extern "C" fn() -> usize) -> bool {
    let t: glib::Type = unsafe { glib::translate::from_glib(get()) };
    object.type_().is_a(t)
}
struct Guest {
    connection: Connection,
    queue: EventQueue<WireState>,
    state: WireState,
    registry: WlRegistry,
    _display: gdk::Display,
}
impl Guest {
    fn new(display: &gdk::Display) -> Result<Self> {
        if !wayland_type(display, gdk_wayland_display_get_type) {
            return Err(Error(
                "Continuous pointer needs a Wayland display; using bounded motion".into(),
            ));
        }
        // SAFETY: runtime-checked GDK Wayland display remains strongly held by Guest. This
        // guest backend neither reads nor disconnects the foreign display; GDK owns it.
        let ptr = unsafe { gdk_wayland_display_get_wl_display(display.as_ptr()) };
        if ptr.is_null() {
            return Err(Error("Wayland display handle unavailable".into()));
        }
        let connection =
            Connection::from_backend(unsafe { Backend::from_foreign_display(ptr.cast()) });
        let queue = connection.new_event_queue();
        let registry = connection.display().get_registry(&queue.handle(), ());
        let guest = Self {
            connection,
            queue,
            state: WireState::default(),
            registry,
            _display: display.clone(),
        };
        guest.flush()?;
        Ok(guest)
    }
    fn flush(&self) -> Result<()> {
        match self.connection.flush() {
            Ok(()) => Ok(()),
            Err(wayland_client::backend::WaylandError::Io(e))
                if e.kind() == std::io::ErrorKind::WouldBlock =>
            {
                Ok(())
            }
            Err(e) => Err(Error(format!("Pointer backend: {e}"))),
        }
    }
    fn drain(&mut self) -> Result<Vec<Signal>> {
        self.queue
            .dispatch_pending(&mut self.state)
            .map_err(|e| Error(format!("Pointer events: {e}")))?;
        self.flush()?;
        Ok(std::mem::take(&mut self.state.signals))
    }
    fn region(&self, info: SurfaceInfo) -> Result<WlRegion> {
        let c = self
            .state
            .compositor
            .as_ref()
            .ok_or_else(|| Error("Wayland compositor interface unavailable".into()))?;
        let r = c.create_region(&self.queue.handle(), ());
        r.add(info.x, info.y, info.w, info.h);
        Ok(r)
    }
}
impl Drop for Guest {
    fn drop(&mut self) {
        if let Some(m) = self.state.relative.take() {
            m.destroy();
        }
        if let Some(m) = self.state.constraints.take() {
            m.destroy();
        }
        if let Some(c) = self.state.compositor.take() {
            let _ = self.connection.backend().destroy_object(&c.id());
        }
        let _ = self
            .connection
            .backend()
            .destroy_object(&self.registry.id());
        let _ = self.flush();
    }
}
struct Gesture {
    locked: bool,
    epoch: u64,
    token: u64,
    entry_serial: u64,
    info: SurfaceInfo,
    lock: ZwpLockedPointerV1,
    relative: ZwpRelativePointerV1,
    since: Instant,
    pending_reported: bool,
    _surface: gdk::Surface,
    _device: gdk::Device,
}
impl Drop for Gesture {
    fn drop(&mut self) {
        self.lock.destroy();
        self.relative.destroy();
    }
}
#[derive(Default)]
pub struct Controller {
    guest: Option<Guest>,
    failed: Option<String>,
    gesture: Option<Gesture>,
    arming: Option<(u64, SurfaceInfo, Instant)>,
    attempted: Option<u64>,
    saved_cursor: Option<Option<gdk::Cursor>>,
    reentry: Reentry,
    next_token: u64,
    dead: bool,
}
#[derive(Default)]
struct Reentry {
    inside: bool,
    serial: u64,
}
impl Reentry {
    fn enter(&mut self) {
        if !self.inside {
            self.serial = self.serial.wrapping_add(1);
            self.inside = true;
        }
    }
    fn leave(&mut self) {
        self.inside = false;
    }
    fn retry(&self, locked: bool, pending_reported: bool, request_entry: u64) -> bool {
        !locked && pending_reported && self.inside && self.serial != request_entry
    }
}
enum Action {
    Arm(u64, (f64, f64), (f64, f64)),
    Pending,
    Locked,
    Size((f64, f64)),
    Relative(f64, f64),
    Bounded(String),
    End,
    Lost(String),
}
/// Reporting a delayed grant is separate from ending its request. The same
/// one-shot request remains eligible when the pointer returns to the canvas.
fn pending_feedback(locked: bool, elapsed: Duration, reported: &mut bool) -> bool {
    if !locked && !*reported && elapsed > Duration::from_secs(2) {
        *reported = true;
        true
    } else {
        false
    }
}
fn incoming(signals: Vec<Signal>, epoch: u64, locked: &mut bool) -> (Vec<Action>, bool) {
    let mut out = vec![];
    for signal in signals {
        match signal {
            Signal::Locked(id) if id == epoch => {
                *locked = true;
                out.push(Action::Locked);
            }
            Signal::Relative(id, x, y) if id == epoch && *locked => {
                out.push(Action::Relative(x, y))
            }
            Signal::Unlocked(id) if id == epoch => {
                out.push(if *locked {
                    Action::Lost("Pointer capture lost · edit canceled".into())
                } else {
                    Action::Bounded("Compositor declined pointer capture; bounded motion".into())
                });
                return (out, true);
            }
            Signal::GlobalLost => {
                out.push(Action::Lost(
                    "Pointer interface disappeared · edit canceled".into(),
                ));
                return (out, true);
            }
            _ => (),
        }
    }
    (out, false)
}
fn surface(ui: &Ui) -> Result<(gdk::Surface, gdk::Device, SurfaceInfo)> {
    let window = ui
        .window
        .upgrade()
        .ok_or_else(|| Error("Window closed".into()))?;
    let surface = window
        .surface()
        .ok_or_else(|| Error("Canvas surface unavailable".into()))?;
    let display = surface.display();
    let device = display
        .default_seat()
        .and_then(|s| s.pointer())
        .ok_or_else(|| Error("Pointer device unavailable".into()))?;
    if !wayland_type(&surface, gdk_wayland_surface_get_type)
        || !wayland_type(&device, gdk_wayland_device_get_type)
    {
        return Err(Error(
            "Continuous pointer needs Wayland surface/device; using bounded motion".into(),
        ));
    }
    let rect = ui
        .canvas
        .compute_bounds(&window)
        .ok_or_else(|| Error("Canvas allocation unresolved".into()))?;
    let (tx, ty) = window.surface_transform();
    let origin = canvas_to_surface((0., 0.), (tx, ty), (rect.x() as f64, rect.y() as f64));
    let x = origin.0.floor() as i32;
    let y = origin.1.floor() as i32;
    // SAFETY: checked Wayland surface remains alive in the Gesture; only its identity
    // and a borrowed wl_surface are used, never listeners/queues/destruction/commit.
    let ptr = unsafe { gdk_wayland_surface_get_wl_surface(surface.as_ptr()) };
    if ptr.is_null() {
        return Err(Error("Wayland surface handle unavailable".into()));
    }
    let info = SurfaceInfo {
        id: ptr as usize,
        width: surface.width(),
        height: surface.height(),
        scale: surface.scale_factor(),
        x,
        y,
        w: ui.canvas.width(),
        h: ui.canvas.height(),
    };
    if info.w <= 0 || info.h <= 0 {
        return Err(Error("Canvas has no pointer region".into()));
    }
    Ok((surface, device, info))
}
/// Sample only this window's surface. Canvas motion does not update while a wide
/// inspector/menu owns the pointer, so its last event is not an invocation origin.
pub fn invocation_point(ui: &Ui) -> Option<(f64, f64)> {
    if !ui.canvas.is_mapped() {
        return None;
    }
    let window = ui.window.upgrade()?;
    let surface = window.surface()?;
    let device = surface.display().default_seat()?.pointer()?;
    let (x, y, _) = surface.device_position(&device)?;
    let rect = ui.canvas.compute_bounds(&window)?;
    let (tx, ty) = window.surface_transform();
    let point = surface_to_canvas((x, y), (tx, ty), (f64::from(rect.x()), f64::from(rect.y())));
    (point.0.is_finite() && point.1.is_finite()).then_some(point)
}
// GtkWindow's native offset locates the widget inside its CSD surface, including
// the invisible resize/shadow margin. Use inverse mappings for pointer positions
// and the Wayland capture region. All values are logical pixels, including HiDPI.
fn surface_to_canvas(point: (f64, f64), native: (f64, f64), canvas: (f64, f64)) -> (f64, f64) {
    (point.0 - native.0 - canvas.0, point.1 - native.1 - canvas.1)
}
fn canvas_to_surface(point: (f64, f64), native: (f64, f64), canvas: (f64, f64)) -> (f64, f64) {
    (point.0 + native.0 + canvas.0, point.1 + native.1 + canvas.1)
}
impl Controller {
    fn end(&mut self) {
        self.gesture = None;
        self.arming = None;
        if let Some(g) = &self.guest {
            let _ = g.flush();
        }
    }
    fn step(&mut self, ui: &Ui) -> Vec<Action> {
        if self.dead {
            return vec![];
        }
        let mut actions = vec![];
        let (wanted, epoch, p) = {
            let s = ui.state.borrow();
            (s.modal.is_some() || s.pen_drag, s.pointer_epoch, s.pointer)
        };
        let available = ui.canvas.is_mapped()
            && ui.canvas.has_focus()
            && !ui.state.borrow().settings
            && !ui
                .state
                .borrow()
                .modal
                .as_ref()
                .is_some_and(|m| m.rebase_pointer)
            && ui.window.upgrade().is_some_and(|w| w.is_active());
        // Discover protocols before editing begins. GDK still reads the display;
        // this guest only dispatches events already delivered to its private queue.
        if self.guest.is_none() && self.failed.is_none() {
            match Guest::new(&ui.canvas.display()) {
                Ok(g) => self.guest = Some(g),
                Err(e) => self.failed = Some(e.to_string()),
            }
        }
        if !wanted {
            if self.gesture.is_some()
                || self.arming.is_some()
                || ui.state.borrow().pointer_motion.phase != Phase::Idle
            {
                self.end();
                actions.push(Action::End);
            }
            if let Some(g) = &mut self.guest {
                match g.drain() {
                    Ok(signals) if signals.iter().any(|s| matches!(s, Signal::GlobalLost)) => {
                        self.failed = Some("Pointer interface disappeared; bounded motion".into());
                    }
                    Err(e) => self.failed = Some(e.to_string()),
                    _ => (),
                }
            }
            return actions;
        }
        if self.gesture.as_ref().is_some_and(|g| g.epoch != epoch) {
            self.end();
            actions.push(Action::End);
            // Re-arm only after End has restored the fresh operation's physical baseline.
            return actions;
        }
        if !available {
            if self.gesture.is_some() {
                self.end();
                actions.push(Action::Lost("Pointer capture ended outside canvas".into()));
            }
            return actions;
        }
        if let Some(g) = &mut self.guest {
            match g.drain() {
                Ok(signals) => {
                    if let Some(gesture) = &mut self.gesture {
                        let (mut events, terminal) =
                            incoming(signals, gesture.token, &mut gesture.locked);
                        actions.append(&mut events);
                        if terminal {
                            self.end();
                            return actions;
                        }
                    }
                }
                Err(e) => {
                    self.failed = Some(e.to_string());
                    self.end();
                    actions.push(Action::Lost(format!("{e} · edit canceled")));
                    return actions;
                }
            }
        }

        let current = match surface(ui) {
            Ok(s) => s,
            Err(e) => {
                if self.attempted != Some(epoch) {
                    self.attempted = Some(epoch);
                    actions.push(Action::Arm(
                        epoch,
                        p,
                        (ui.canvas.width() as f64, ui.canvas.height() as f64),
                    ));
                    actions.push(Action::Bounded(e.to_string()));
                }
                return actions;
            }
        };
        let mut retrying = false;
        if let Some(g) = &mut self.gesture {
            if !g.info.same_surface(current.2) {
                self.end();
                actions.push(Action::Lost("Canvas window resized · edit canceled".into()));
                return actions;
            }
            if g.info != current.2
                && let Some(guest) = &self.guest
            {
                match guest.region(current.2) {
                    Ok(r) => {
                        g.lock.set_region(Some(&r));
                        r.destroy();
                        g.info = current.2;
                        actions.push(Action::Size((current.2.w as f64, current.2.h as f64)));
                        let _ = guest.flush();
                    }
                    Err(e) => {
                        self.end();
                        actions.push(Action::Lost(e.to_string()));
                        return actions;
                    }
                }
            }
            if pending_feedback(g.locked, g.since.elapsed(), &mut g.pending_reported) {
                // A one-shot constraint can activate when the pointer re-enters
                // its region. Keep that request alive instead of making a fast
                // initial edge crossing permanently bounded for this edit.
                actions.push(Action::Bounded("Pointer capture pending; re-enter canvas to continue · bounded motion until granted".into()));
            }
            if self
                .reentry
                .retry(g.locked, g.pending_reported, g.entry_serial)
            {
                // Mutter can leave an unactivated one-shot permanently dormant.
                // Recreate only on a fresh canvas entry, without ending/rebasing
                // the edit or retrying repeatedly while the pointer stays inside.
                self.end();
                self.attempted = None;
                retrying = true;
            } else {
                return actions;
            }
        }
        if self.attempted == Some(epoch) {
            return actions;
        }
        if self
            .arming
            .as_ref()
            .is_none_or(|(id, info, _)| *id != epoch || *info != current.2)
        {
            self.arming = Some((epoch, current.2, Instant::now()));
            if !retrying {
                actions.push(Action::Arm(
                    epoch,
                    p,
                    (current.2.w as f64, current.2.h as f64),
                ));
            }
        }
        let since = self.arming.as_ref().unwrap().2;
        if let Some(reason) = &self.failed {
            self.attempted = Some(epoch);
            self.arming = None;
            actions.push(Action::Bounded(reason.clone()));
            return actions;
        }
        let Some(guest) = &self.guest else {
            return actions;
        };
        if guest.state.constraints.is_none()
            || guest.state.relative.is_none()
            || guest.state.compositor.is_none()
        {
            if since.elapsed() > Duration::from_secs(1) {
                self.attempted = Some(epoch);
                self.arming = None;
                actions.push(Action::Bounded(
                    "Relative pointer/lock protocol unavailable; bounded motion".into(),
                ));
            }
            return actions;
        }
        self.attempted = Some(epoch);
        self.arming = None;
        let Some(token) = self.next_token.checked_add(1) else {
            actions.push(Action::Bounded(
                "Pointer request identity exhausted; bounded motion".into(),
            ));
            return actions;
        };
        self.next_token = token;
        // SAFETY: runtime checked borrowed GDK proxies stay strongly held in Gesture.
        // from_id only wraps them: never set queue/listeners, send destroy, or commit.
        let attempt = (|| -> Result<Gesture> {
            let sp = unsafe { gdk_wayland_surface_get_wl_surface(current.0.as_ptr()) };
            let pp = unsafe { gdk_wayland_device_get_wl_pointer(current.1.as_ptr()) };
            if pp.is_null() || sp.is_null() {
                return Err(Error("Borrowed Wayland pointer unavailable".into()));
            }
            let ws = WlSurface::from_id(
                &guest.connection,
                unsafe { ObjectId::from_ptr(WlSurface::interface(), sp.cast()) }
                    .map_err(|e| Error(e.to_string()))?,
            )
            .map_err(|e| Error(e.to_string()))?;
            let wp = WlPointer::from_id(
                &guest.connection,
                unsafe { ObjectId::from_ptr(WlPointer::interface(), pp.cast()) }
                    .map_err(|e| Error(e.to_string()))?,
            )
            .map_err(|e| Error(e.to_string()))?;
            let region = guest.region(current.2)?;
            let relative = guest.state.relative.as_ref().unwrap().get_relative_pointer(
                &wp,
                &guest.queue.handle(),
                token,
            );
            let lock = guest.state.constraints.as_ref().unwrap().lock_pointer(
                &ws,
                &wp,
                Some(&region),
                zwp_pointer_constraints_v1::Lifetime::Oneshot,
                &guest.queue.handle(),
                token,
            );
            region.destroy();
            guest.flush()?;
            Ok(Gesture {
                locked: false,
                epoch,
                token,
                entry_serial: self.reentry.serial,
                info: current.2,
                lock,
                relative,
                since: Instant::now(),
                pending_reported: false,
                _surface: current.0,
                _device: current.1,
            })
        })();
        match attempt {
            Ok(g) => {
                self.gesture = Some(g);
                actions.push(Action::Pending)
            }
            Err(e) => actions.push(Action::Bounded(e.to_string())),
        }
        actions
    }
}
fn transparent_cursor() -> gdk::Cursor {
    let bytes = glib::Bytes::from_static(&[0, 0, 0, 0]);
    let t = gdk::MemoryTexture::new(1, 1, gdk::MemoryFormat::R8g8b8a8, &bytes, 4);
    gdk::Cursor::from_texture(&t, 0, 0, None)
}
fn apply(ui: &Rc<Ui>, actions: Vec<Action>) {
    let refresh_needed = actions.iter().any(|a| !matches!(a, Action::Relative(..)));
    let redraw = !actions.is_empty();
    let mut actions = actions.into_iter().peekable();
    while let Some(a) = actions.next() {
        match a {
            Action::Arm(epoch, p, size) => ui.state.borrow_mut().pointer_motion.arm(epoch, p, size),
            Action::Pending => {
                let mut s = ui.state.borrow_mut();
                s.pointer_motion.phase = Phase::Pending;
                s.pointer_motion.reason = None;
            }
            Action::Locked => {
                let last = ui.state.borrow().pointer;
                ui.state.borrow_mut().pointer_motion.activate(last);
                let mut c = ui.pointer_capture.borrow_mut();
                if c.saved_cursor.is_none() {
                    c.saved_cursor = Some(ui.canvas.cursor());
                }
                drop(c);
                ui.canvas.set_cursor(Some(&transparent_cursor()));
            }
            Action::Size(size) => {
                ui.state.borrow_mut().pointer_motion.size = size;
                ui.canvas.queue_draw();
            }
            Action::Relative(dx, dy) => {
                let p = ui.state.borrow_mut().pointer_motion.relative((dx, dy));
                match p {
                    Ok(Some(p)) => {
                        // Offset is a captured scalar displacement, so intermediate
                        // relative samples in one dispatch batch cannot affect its
                        // result. Accumulate every sample but fit only the final one.
                        // Other tools retain their path-dependent motion handling.
                        if offset_active(&ui.state.borrow())
                            && matches!(actions.peek(), Some(Action::Relative(..)))
                        {
                            continue;
                        }
                        let mods = ui.state.borrow().pointer_modifiers;
                        super::pointer_motion_impl(ui, p.0, p.1, mods);
                    }
                    Ok(None) => (),
                    Err(e) => {
                        files::cancel_preview(&mut ui.state.borrow_mut());
                        ui.state.borrow_mut().status = e.to_string();
                    }
                }
            }
            Action::Bounded(reason) => {
                let cursor = ui.pointer_capture.borrow_mut().saved_cursor.take();
                if let Some(cursor) = cursor {
                    ui.canvas.set_cursor(cursor.as_ref());
                    let mut s = ui.state.borrow_mut();
                    files::cancel_preview(&mut s);
                    s.pointer = s.pointer_motion.finish();
                    s.status = format!("{reason} · edit canceled");
                } else {
                    let mut s = ui.state.borrow_mut();
                    s.pointer_motion.phase = Phase::Bounded;
                    s.pointer_motion.reason = Some(reason);
                }
            }
            Action::End | Action::Lost(_) => {
                let lost = if let Action::Lost(message) = a {
                    Some(message)
                } else {
                    None
                };
                let cursor = ui.pointer_capture.borrow_mut().saved_cursor.take();
                if let Some(cursor) = cursor {
                    ui.canvas.set_cursor(cursor.as_ref());
                }
                if let Some(click) = ui.canvas_click.borrow().as_ref() {
                    click.reset();
                }
                let mut s = ui.state.borrow_mut();
                if let Some(message) = lost {
                    files::cancel_preview(&mut s);
                    s.status = message;
                }
                let changed_epoch = s.pointer_motion.epoch != s.pointer_epoch;
                s.pointer = s.pointer_motion.finish();
                if changed_epoch {
                    let p = s.pointer;
                    if let Some(m) = s.modal.as_mut() {
                        m.start = p;
                        m.last = p;
                    }
                }
            }
        }
    }
    if refresh_needed {
        super::refresh(ui);
    } else if redraw {
        ui.canvas.queue_draw();
    }
}
pub fn sync(ui: &Rc<Ui>) {
    let actions = ui.pointer_capture.borrow_mut().step(ui);
    apply(ui, actions);
}
pub fn enter(ui: &Rc<Ui>) {
    ui.pointer_capture.borrow_mut().reentry.enter();
    sync(ui);
}
pub fn leave(ui: &Rc<Ui>) {
    ui.pointer_capture.borrow_mut().reentry.leave();
}
pub fn install(ui: &Rc<Ui>) {
    // Start asynchronous registry discovery now, before a user can initiate a
    // transform next to the canvas edge. No pointer constraint is requested idle.
    sync(ui);
    let legacy = gtk::EventControllerLegacy::new();
    legacy.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = Rc::downgrade(ui);
    legacy.connect_event(move |_, event| {
        let Some(ui) = weak.upgrade() else {
            return glib::Propagation::Proceed;
        };
        if !matches!(
            event.event_type(),
            gdk::EventType::ButtonPress | gdk::EventType::ButtonRelease | gdk::EventType::Scroll
        ) {
            return glib::Propagation::Proceed;
        }
        sync(&ui);
        if ui.state.borrow().pointer_motion.phase != Phase::Locked {
            return glib::Propagation::Proceed;
        }
        if let Some(scroll) = event.downcast_ref::<gdk::ScrollEvent>() {
            let dy = match scroll.direction() {
                gdk::ScrollDirection::Up => -1.,
                gdk::ScrollDirection::Down => 1.,
                _ => scroll.deltas().1,
            };
            super::pointer_scroll(&ui, dy, event.modifier_state());
            return glib::Propagation::Stop;
        }
        let Some(button) = event.downcast_ref::<gdk::ButtonEvent>() else {
            return glib::Propagation::Proceed;
        };
        let p = ui.state.borrow().pointer_motion.position;
        let mods = event.modifier_state();
        ui.state.borrow_mut().pointer_modifiers = mods;
        if event.event_type() == gdk::EventType::ButtonPress {
            super::pointer_press(&ui, button.button(), p.0, p.1, mods);
        } else {
            super::pointer_release(&ui, button.button(), p.0, p.1, mods);
        }
        glib::Propagation::Stop
    });
    if let Some(w) = ui.window.upgrade() {
        w.add_controller(legacy);
    }
    let weak = Rc::downgrade(ui);
    glib::timeout_add_local(Duration::from_millis(8), move || {
        let Some(ui) = weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        if ui.pointer_capture.borrow().dead {
            return glib::ControlFlow::Break;
        }
        sync(&ui);
        glib::ControlFlow::Continue
    });
}
pub fn shutdown(ui: &Rc<Ui>) {
    let mut c = ui.pointer_capture.borrow_mut();
    c.dead = true;
    c.end();
    c.guest = None;
    drop(c);
    apply(ui, vec![Action::End]);
}

pub fn status(s: &Model) -> String {
    if s.pointer_motion.phase == Phase::Bounded && (s.modal.is_some() || s.pen_drag) {
        format!("{} · bounded pointer", s.status)
    } else {
        s.status.clone()
    }
}

pub fn tooltip(s: &Model) -> String {
    match (&s.pointer_motion.phase, &s.pointer_motion.reason) {
        (Phase::Bounded, Some(reason)) => format!("{}\n{}", status(s), reason),
        _ => status(s),
    }
}
pub fn before_file(ui: &Rc<Ui>) {
    if ui.state.borrow().pointer_motion.phase != Phase::Idle {
        files::cancel_preview(&mut ui.state.borrow_mut());
        sync(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_shadow_offset_maps_pointer_and_capture_region_as_inverses() {
        let native = (20., 20.);
        let canvas = (0., 113.);
        assert_eq!(
            surface_to_canvas((620., 470.), native, canvas),
            (600., 337.)
        );
        assert_eq!(canvas_to_surface((0., 0.), native, canvas), (20., 133.));
        for (native, canvas, point) in [
            ((0., 0.), (0., 113.), (100., 200.)),
            ((20., 20.), (0., 113.), (1151., 825.)),
            ((10.5, 12.25), (8.5, 95.75), (501.25, -20.5)),
        ] {
            assert_eq!(
                surface_to_canvas(canvas_to_surface(point, native, canvas), native, canvas),
                point
            );
        }
    }
    #[test]
    fn modulo_overshoot_reverse_absolute_ownership_and_fresh_gesture() {
        let mut p = Motion::default();
        p.arm(1, (10., 20.), (320., 200.));
        p.activate((10., 20.));
        assert_eq!(p.relative((1000., -450.)).unwrap(), Some((1010., -430.)));
        assert_eq!(p.wrapped(), (50., 170.));
        assert_eq!(p.relative((-1700., 800.)).unwrap(), Some((-690., 370.)));
        assert_eq!(p.wrapped(), (270., 170.));
        assert_eq!(p.absolute((50., 60.)), None);
        assert_eq!(p.event_point((0., 0.)), (-690., 370.));
        assert_eq!(p.finish(), (50., 60.));
        assert_eq!(p.event_point((51., 61.)), (51., 61.));
        p.arm(2, (51., 61.), (320., 200.));
        p.activate((51., 61.));
        assert_eq!(p.relative((4., 5.)).unwrap(), Some((55., 66.)));
        assert_eq!(p.relative_events, 1);
        assert_eq!(p.relative_total, (4., 5.));
    }
    #[test]
    fn pending_rebase_uses_last_processed_absolute_without_inventing_motion() {
        let mut p = Motion::default();
        p.arm(3, (10., 10.), (100., 100.));
        p.phase = Phase::Pending;
        assert_eq!(p.relative((900., 900.)).unwrap(), None);
        assert_eq!(p.absolute((40., 50.)), Some((40., 50.)));
        p.activate((40., 50.));
        assert_eq!(p.relative((3., 4.)).unwrap(), Some((43., 54.)));
        assert_eq!(p.relative_events, 1);
    }
    #[test]
    fn pending_retry_requires_fresh_entry_and_retired_request_tokens_cannot_attach() {
        let mut reentry = Reentry::default();
        reentry.enter();
        let first_entry = reentry.serial;
        assert!(!reentry.retry(false, true, first_entry));
        reentry.leave();
        assert!(!reentry.retry(false, true, first_entry));
        reentry.enter();
        assert!(!reentry.retry(false, false, first_entry));
        assert!(reentry.retry(false, true, first_entry));
        assert!(!reentry.retry(true, true, first_entry)); // locked loss never rearms
        let second_entry = reentry.serial;
        reentry.enter(); // duplicate enter is not another retry opportunity
        assert_eq!(reentry.serial, second_entry);
        assert!(!reentry.retry(false, true, second_entry));
        let mut locked = false;
        let (events, terminal) = incoming(
            vec![
                Signal::Locked(40),
                Signal::Relative(40, 900., 0.),
                Signal::Unlocked(40),
            ],
            41,
            &mut locked,
        );
        assert!(events.is_empty());
        assert!(!terminal);
        assert!(!locked);
        let (events, terminal) = incoming(
            vec![Signal::Locked(41), Signal::Relative(41, 5., 0.)],
            41,
            &mut locked,
        );
        assert!(matches!(
            events.as_slice(),
            [Action::Locked, Action::Relative(5., 0.)]
        ));
        assert!(!terminal);
        assert!(locked);
    }
    #[test]
    fn delayed_grant_reports_once_then_continues_same_capture_without_resetting_input() {
        let start = (396., 80.);
        let mut s = model(Kind::Move, start);
        s.pointer_motion.arm(11, start, (400., 200.));
        s.pointer_motion.phase = Phase::Pending;
        s.pointer = s.pointer_motion.absolute((399., 80.)).unwrap();
        let p = s.pointer;
        update_modal(&mut s, p, gdk::ModifierType::empty());
        let bounded = s.session.document().clone();
        s.modal.as_mut().unwrap().numeric.push('2');
        update_modal(&mut s, p, gdk::ModifierType::empty());
        let numeric = s.session.document().clone();
        let mut reported = false;
        assert!(!pending_feedback(
            false,
            Duration::from_millis(100),
            &mut reported
        ));
        assert!(pending_feedback(
            false,
            Duration::from_secs(3),
            &mut reported
        ));
        assert!(!pending_feedback(
            false,
            Duration::from_secs(30),
            &mut reported
        ));
        s.pointer_motion.phase = Phase::Bounded;
        s.pointer_motion.reason = Some("grant pending".into());
        let (events, terminal) = incoming(
            vec![Signal::Locked(11), Signal::Relative(11, 1000., 0.)],
            11,
            &mut false,
        );
        assert!(!terminal); // delayed grant is still the original request/epoch
        assert!(matches!(
            events.as_slice(),
            [Action::Locked, Action::Relative(1000., 0.)]
        ));
        s.pointer_motion.activate(s.pointer);
        assert!(s.pointer_motion.reason.is_none());
        for delta in [(1000., 0.), (-1000., 0.)] {
            s.pointer = s.pointer_motion.relative(delta).unwrap().unwrap();
            let p = s.pointer;
            update_modal(&mut s, p, gdk::ModifierType::empty());
            assert_eq!(s.session.document(), &numeric);
            assert_eq!(s.modal.as_ref().unwrap().numeric.current(), "2");
        }
        s.modal.as_mut().unwrap().numeric.backspace();
        let p = s.pointer;
        update_modal(&mut s, p, gdk::ModifierType::empty());
        assert_eq!(s.session.document(), &bounded);
        assert_eq!(s.session.history_len(), 0);
        s.session.confirm().unwrap();
        assert_eq!(s.session.history_len(), 1);
        assert!(!pending_feedback(true, Duration::from_secs(30), &mut false));
    }
    #[test]
    fn same_batch_lock_relative_unlock_is_loss_not_bounded_and_old_tokens_are_ignored() {
        let mut active = false;
        let (actions, terminal) = incoming(
            vec![
                Signal::Locked(7),
                Signal::Relative(7, 20., -5.),
                Signal::Unlocked(7),
            ],
            7,
            &mut active,
        );
        assert!(terminal);
        assert!(active);
        assert!(matches!(
            actions.as_slice(),
            [Action::Locked, Action::Relative(20., -5.), Action::Lost(_)]
        ));
        let (old, terminal) = incoming(
            vec![Signal::Locked(7), Signal::Relative(7, 99., 99.)],
            8,
            &mut false,
        );
        assert!(old.is_empty());
        assert!(!terminal);
        let (declined, terminal) = incoming(vec![Signal::Unlocked(8)], 8, &mut false);
        assert!(terminal);
        assert!(matches!(declined.as_slice(), [Action::Bounded(_)]));
    }
    #[test]
    fn internal_canvas_reflow_preserves_virtual_input_but_true_surface_resize_is_distinct() {
        let a = SurfaceInfo {
            id: 5,
            width: 600,
            height: 800,
            scale: 1,
            x: 0,
            y: 100,
            w: 600,
            h: 600,
        };
        let b = SurfaceInfo {
            y: 120,
            h: 550,
            ..a
        };
        assert!(a.same_surface(b));
        assert!(!a.same_surface(SurfaceInfo { width: 700, ..b }));
        assert!(!a.same_surface(SurfaceInfo { scale: 2, ..b }));
        let mut p = Motion::default();
        p.arm(1, (10., 20.), (600., 600.));
        p.activate((10., 20.));
        p.relative((1000., 900.)).unwrap();
        let before = p.position;
        p.size = (600., 550.);
        assert_eq!(p.position, before);
        assert_eq!(p.wrapped(), (410., 370.));
    }
    fn model(kind: Kind, start: (f64, f64)) -> Model {
        let doc = SvgDocument::parse(format!(
            "<svg xmlns='{SVG_NS}' width='400' height='200'><path d='M40 40L80 40'/></svg>"
        ))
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
        s.session.begin_transform().unwrap();
        s.view.pan = (0., 0.);
        s.view.zoom = 1.;
        s.view.initialized = true;
        s.view.autofit = false;
        s.pointer = start;
        s.modal = Some(Modal {
            move_basis: None,
            kind,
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
        s
    }
    #[test]
    fn unbounded_move_applies_zoom_and_precision_once_and_release_keeps_last_virtual_preview() {
        let mut s = model(Kind::Move, (100., 100.));
        s.view.zoom = 2.;
        s.pointer_motion.arm(1, s.pointer, (200., 100.));
        s.pointer_motion.activate(s.pointer);
        for (delta, mods) in [
            ((600., 0.), gdk::ModifierType::empty()),
            ((-400., 200.), gdk::ModifierType::SHIFT_MASK),
        ] {
            let p = s.pointer_motion.relative(delta).unwrap().unwrap();
            s.pointer = p;
            update_modal(&mut s, p, mods);
        }
        assert_eq!(s.modal.as_ref().unwrap().raw, (280., 10.));
        let preview = s.session.document().clone();
        let release = s.pointer_motion.event_point((100., 100.));
        update_modal(&mut s, release, gdk::ModifierType::empty());
        assert_eq!(s.session.document(), &preview);
        s.session.confirm().unwrap();
        assert_eq!(s.session.history_len(), 1);
        s.modal = None;
        s.pointer = s.pointer_motion.finish();
        assert_eq!(s.pointer, (100., 100.));
    }
    #[test]
    fn relative_batch_preserves_full_rotational_path_even_when_final_position_returns_to_start() {
        let mut s = model(Kind::Rotate, (100., 40.));
        s.pointer_motion.arm(1, s.pointer, (100., 100.));
        s.pointer_motion.activate(s.pointer);
        let (actions, terminal) = incoming(
            vec![
                Signal::Locked(1),
                Signal::Relative(1, -40., 40.),
                Signal::Relative(1, -40., -40.),
                Signal::Relative(1, 40., -40.),
                Signal::Relative(1, 40., 40.),
            ],
            1,
            &mut false,
        );
        assert!(!terminal);
        for action in actions {
            if let Action::Relative(x, y) = action {
                let p = s.pointer_motion.relative((x, y)).unwrap().unwrap();
                s.pointer = p;
                update_modal(&mut s, p, gdk::ModifierType::empty());
            }
        }
        assert!((s.modal.as_ref().unwrap().angle - 360.).abs() < 1e-8);
        assert_eq!(s.pointer_motion.position, (100., 40.));
    }
    #[test]
    fn zoom_uses_visible_anchor_without_changing_accumulated_input_or_scale_start_radius() {
        let mut s = model(Kind::Scale, (100., 40.));
        s.pointer_motion.arm(1, s.pointer, (100., 100.));
        s.pointer_motion.activate(s.pointer);
        s.pointer = s.pointer_motion.relative((450., 200.)).unwrap().unwrap();
        let pointer = s.pointer;
        update_modal(&mut s, pointer, gdk::ModifierType::empty());
        let raw = s.modal.as_ref().unwrap().raw;
        let factor = s.modal.as_ref().unwrap().factor;
        let start = view::to_document(&s, s.modal.as_ref().unwrap().start).unwrap();
        let anchor = s.pointer_motion.wrapped();
        let pinned = view::to_document(&s, anchor).unwrap();
        zoom_with_modal(&mut s, anchor, 1.2);
        assert_eq!(s.modal.as_ref().unwrap().raw, raw);
        assert_eq!(s.modal.as_ref().unwrap().factor, factor);
        let next = view::to_document(&s, s.modal.as_ref().unwrap().start).unwrap();
        assert!((start.x - next.x).abs().max((start.y - next.y).abs()) < 1e-10);
        let fixed = view::to_document(&s, anchor).unwrap();
        assert!((pinned.x - fixed.x).abs().max((pinned.y - fixed.y).abs()) < 1e-10);
    }
    #[test]
    fn exact_wrapped_return_at_fractional_zoom_is_source_noop_for_paths_and_reference() {
        for target in 0..3 {
            let start = (600., 401.);
            let mut s = model(Kind::Move, start);
            s.view.zoom = 1.8133333333333332;
            s.view.pan = (32.125, 69.33333333333333);
            if target == 1 {
                s.session.cancel();
                s.session
                    .replace_reference(
                        include_bytes!("../../../fixtures/reference/tiny.png").to_vec(),
                        Point::new(325., 190.).unwrap(),
                        (200., 200.),
                    )
                    .unwrap();
                let mut pose = s
                    .session
                    .document()
                    .reference_image()
                    .unwrap()
                    .unwrap()
                    .pose;
                pose.locked = false;
                s.session.set_reference_pose(pose).unwrap();
                pose.scale = 3.5999999999999996;
                pose.degrees = 15.;
                s.session.set_reference_pose(pose).unwrap();
                s.reference_adjust = true;
                s.session.begin_reference_transform().unwrap();
            } else if target == 2 {
                let doc=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='400' height='200' transform='matrix(1.2 .3 -.2 -.9 30 -50)'><path d='M40 40L80 40'/></svg>")).unwrap();
                let id = doc.objects()[0].id;
                s.session = Session::new(doc);
                s.session
                    .set_selection(Selection {
                        selected: [Ref::Object(id)].into_iter().collect(),
                        active: Some(Ref::Object(id)),
                        ..Default::default()
                    })
                    .unwrap();
                s.session.begin_transform().unwrap();
            }
            let seed = s.session.document().source().to_string();
            let selected = s.session.selection().clone();
            let history = s.session.history_len();
            let revision = s.session.revision();
            s.pointer_motion.arm(1, start, (900., 496.));
            s.pointer_motion.activate(start);
            for delta in [(2400., 1900.), (-2350., -1870.), (-50., -30.)] {
                let p = s.pointer_motion.relative(delta).unwrap().unwrap();
                s.pointer = p;
                update_modal(&mut s, p, gdk::ModifierType::empty());
                assert!(!s.modal.as_ref().unwrap().invalid);
            }
            assert_eq!(s.pointer, start);
            assert_eq!(s.modal.as_ref().unwrap().raw, (0., 0.));
            assert_eq!(s.session.document().source(), seed);
            assert!(!s.session.confirm().unwrap());
            assert_eq!(s.session.history_len(), history);
            assert_eq!(s.session.revision(), revision);
            assert_eq!(s.session.selection(), &selected);
        }
    }
    #[test]
    fn logical_move_precision_epochs_and_zoom_rebase_keep_prior_motion() {
        let start = (600., 401.);
        let mut s = model(Kind::Move, start);
        s.view.zoom = 1.8133333333333332;
        for (p, mods) in [
            ((620., 411.), gdk::ModifierType::empty()),
            ((620., 411.), gdk::ModifierType::SHIFT_MASK),
            ((660., 381.), gdk::ModifierType::SHIFT_MASK),
            ((620., 411.), gdk::ModifierType::SHIFT_MASK),
            ((620., 411.), gdk::ModifierType::empty()),
            (start, gdk::ModifierType::empty()),
        ] {
            s.pointer = p;
            update_modal(&mut s, p, mods);
            assert!(!s.modal.as_ref().unwrap().invalid);
        }
        assert_eq!(s.modal.as_ref().unwrap().raw, (0., 0.));
        s.pointer = (650., 431.);
        let p = s.pointer;
        update_modal(&mut s, p, gdk::ModifierType::empty());
        let raw = s.modal.as_ref().unwrap().raw;
        zoom_with_modal(&mut s, (200., 200.), 1.2);
        let p = s.pointer;
        update_modal(&mut s, p, gdk::ModifierType::empty());
        assert_eq!(s.modal.as_ref().unwrap().raw, raw);
        s.pointer = (670., 441.);
        let p = s.pointer;
        update_modal(&mut s, p, gdk::ModifierType::empty());
        let next = s.modal.as_ref().unwrap().raw;
        assert_eq!(next, (raw.0 + 20. / s.view.zoom, raw.1 + 10. / s.view.zoom));
        s.pointer = (650., 431.);
        let p = s.pointer;
        update_modal(&mut s, p, gdk::ModifierType::empty());
        assert_eq!(s.modal.as_ref().unwrap().raw, raw);
    }
}
