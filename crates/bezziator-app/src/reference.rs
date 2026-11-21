// SPDX-License-Identifier: GPL-3.0-or-later
//! Native tracing controls and bounded decode. SVG and Session own persisted state/history.
use super::*;
use image::{ImageDecoder, ImageEncoder};
use std::{io::Read, os::unix::fs::OpenOptionsExt};
pub struct Controls {
    pub opacity: gtk::SpinButton,
    pub summary: gtk::Label,
}
pub fn controls(inspector: &gtk::Box) -> Controls {
    let expander = gtk::Expander::builder().label("Tracing reference").build();
    let body = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let summary = gtk::Label::new(Some("No tracing reference"));
    summary.set_wrap(true);
    summary.set_xalign(0.);
    body.append(&summary);
    body.append(&button("Load image…", "reference-load"));
    for (label, id) in [
        ("Adjust reference", "reference-adjust"),
        ("Show / hide", "reference-visible"),
        ("Lock / unlock", "reference-lock"),
    ] {
        body.append(&button(label, id));
    }
    let opacity = gtk::SpinButton::with_range(0., 1., 0.05);
    opacity.set_value(0.6);
    opacity.set_digits(2);
    opacity.update_property(&[gtk::accessible::Property::Label("Reference opacity")]);
    opacity.set_tooltip_text(Some("0 is transparent; 1 is opaque. Apply opacity creates one undoable edit. Native field Enter remains text input."));
    body.append(&opacity);
    body.append(&button("Apply opacity", "reference-opacity"));
    body.append(&button("Remove reference", "reference-remove"));
    expander.set_child(Some(&body));
    inspector.append(&expander);
    Controls { opacity, summary }
}
pub fn reason(s: &Model, id: &str) -> Option<String> {
    let image = match s.session.document().reference_image() {
        Ok(v) => v,
        Err(e) => return Some(e.to_string()),
    };
    if id == "reference-load" {
        return None;
    }
    let Some(r) = image else {
        return Some("Load a tracing reference first".into());
    };
    if id == "reference-adjust" && !s.reference_adjust && (r.pose.locked || !r.pose.visible) {
        return Some("Show and unlock the tracing reference to adjust it".into());
    }
    None
}
pub fn refresh(ui: &Rc<Ui>) {
    let s = ui.state.borrow();
    let (label, opacity) = match s.session.document().reference_image() {
        Ok(Some(r)) => (
            format!(
                "{} × {} · {} · {}{}",
                r.width,
                r.height,
                if r.pose.visible { "shown" } else { "hidden" },
                if r.pose.locked { "locked" } else { "unlocked" },
                if s.reference_adjust {
                    " · adjusting"
                } else {
                    ""
                }
            ),
            Some(r.pose.opacity),
        ),
        Ok(None) => ("No tracing reference".into(), None),
        Err(e) => (e.to_string(), None),
    };
    drop(s);
    ui.reference_controls.summary.set_text(&label);
    let editing = ui
        .window
        .upgrade()
        .and_then(|w| gtk::prelude::GtkWindowExt::focus(&w))
        .is_some_and(|focus| {
            focus == ui.reference_controls.opacity
                || focus.is_ancestor(&ui.reference_controls.opacity)
        });
    if !editing && let Some(value) = opacity {
        ui.reference_controls.opacity.set_value(value);
    }
}
struct PngOutput(Vec<u8>);
impl std::io::Write for PngOutput {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() > bezziator_svg::REFERENCE_PNG_LIMIT.saturating_sub(self.0.len()) {
            return Err(std::io::Error::other("Reference PNG exceeds 8 MiB"));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
fn canonical(bytes: &[u8]) -> Result<Vec<u8>> {
    if bytes.len() > 16 * 1024 * 1024 {
        return Err(Error("Reference input exceeds 16 MiB".into()));
    }
    let png = bytes.starts_with(b"\x89PNG\r\n\x1a\n");
    let jpeg = bytes.starts_with(&[255, 216, 255]);
    let webp = bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP");
    if !png && !jpeg && !webp {
        return Err(Error("Choose a PNG, JPEG or WebP image".into()));
    }
    let format = if png {
        image::ImageFormat::Png
    } else if jpeg {
        image::ImageFormat::Jpeg
    } else {
        image::ImageFormat::WebP
    };
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader
        .into_decoder()
        .map_err(|e| Error(format!("Reference decode: {e}")))?;
    let (w, h) = decoder.dimensions();
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > bezziator_svg::REFERENCE_PIXEL_LIMIT {
        return Err(Error("Reference exceeds 16 megapixels".into()));
    }
    let orientation = decoder
        .orientation()
        .map_err(|e| Error(format!("Reference orientation: {e}")))?;
    let mut decoded = image::DynamicImage::from_decoder(decoder)
        .map_err(|e| Error(format!("Reference decode: {e}")))?;
    decoded.apply_orientation(orientation);
    let rgba = decoded.into_rgba8();
    let mut output = PngOutput(Vec::new());
    image::codecs::png::PngEncoder::new(&mut output)
        .write_image(
            &rgba,
            rgba.width(),
            rgba.height(),
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|e| Error(format!("Reference PNG encoding: {e}")))?;
    bezziator_svg::validate_reference_png(&output.0)?;
    Ok(output.0)
}
fn load_file(path: PathBuf) -> Result<Vec<u8>> {
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
        .map_err(|e| Error(format!("Reference open: {e}")))?;
    if !file
        .metadata()
        .map_err(|e| Error(format!("Reference metadata: {e}")))?
        .is_file()
    {
        return Err(Error("Choose a regular local image file".into()));
    }
    let mut bytes = Vec::new();
    file.take(16 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| Error(format!("Reference read: {e}")))?;
    canonical(&bytes)
}
pub fn load(ui: &Rc<Ui>) {
    let Some(window) = ui.window.upgrade() else {
        return;
    };
    {
        let mut s = ui.state.borrow_mut();
        files::cancel_preview(&mut s);
        s.reference_busy = true;
        s.reference_adjust = false;
        s.status = "Choose a tracing image".into();
    }
    pointer_capture::sync(ui);
    super::refresh(ui);
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("PNG, JPEG and WebP images"));
    for mime in ["image/png", "image/jpeg", "image/webp"] {
        filter.add_mime_type(mime);
    }
    for pattern in [
        "*.png", "*.PNG", "*.jpg", "*.jpeg", "*.JPG", "*.JPEG", "*.webp", "*.WEBP",
    ] {
        filter.add_pattern(pattern);
    }
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    let dialog = gtk::FileDialog::builder()
        .title("Load tracing reference")
        .modal(true)
        .filters(&filters)
        .default_filter(&filter)
        .build();
    let weak = Rc::downgrade(ui);
    dialog.open(Some(&window), None::<&gio::Cancellable>, move |result| {
        let Some(ui) = weak.upgrade() else { return };
        let path = match result {
            Ok(file) => match file.path() {
                Some(path) => path,
                None => {
                    finish(&ui, Err(Error("Choose a local image file".into())));
                    return;
                }
            },
            Err(e) => {
                finish(
                    &ui,
                    Err(Error(if e.matches(gio::IOErrorEnum::Cancelled) {
                        "Reference load canceled".into()
                    } else {
                        format!("Reference chooser: {e}")
                    })),
                );
                return;
            }
        };
        ui.state.borrow_mut().status = "Decoding tracing reference…".into();
        super::refresh(&ui);
        let weak = Rc::downgrade(&ui);
        glib::MainContext::default().spawn_local(async move {
            let result = gio::spawn_blocking(move || load_file(path))
                .await
                .unwrap_or_else(|_| Err(Error("Reference decoder worker failed".into())));
            if let Some(ui) = weak.upgrade() {
                finish(&ui, result)
            }
        });
    });
}
fn finish(ui: &Rc<Ui>, result: Result<Vec<u8>>) {
    if !ui.window.upgrade().is_some_and(|w| w.is_visible()) {
        ui.state.borrow_mut().reference_busy = false;
        return;
    }
    let mut s = ui.state.borrow_mut();
    s.reference_busy = false;
    let result = result.and_then(|bytes| {
        let (center, size) = placement(&s)?;
        s.session.replace_reference(bytes, center, size)
    });
    s.status = match result {
        Ok(true) => "Tracing reference loaded · one undo".into(),
        Ok(false) => "Reference unchanged".into(),
        Err(e) => e.to_string(),
    };
    drop(s);
    super::refresh(ui);
}
fn placement(s: &Model) -> Result<(Point<Document>, (f64, f64))> {
    s.session.document().reference_initial_placement()
}

pub fn invoke(ui: &Rc<Ui>, id: &str) {
    if id == "reference-load" {
        load(ui);
        return;
    }
    let opacity = ui.reference_controls.opacity.value();
    let mut s = ui.state.borrow_mut();
    files::cancel_preview(&mut s);
    let result = (|| -> Result<bool> {
        if id == "reference-adjust" {
            s.reference_adjust = !s.reference_adjust;
            s.settings = false;
            s.tool = Tool::Select;
            return Ok(false);
        }
        if id == "reference-remove" {
            s.reference_adjust = false;
            return s.session.remove_reference();
        }
        let mut pose = s
            .session
            .document()
            .reference_image()?
            .ok_or_else(|| Error("No tracing reference".into()))?
            .pose;
        match id {
            "reference-lock" => {
                pose.locked = !pose.locked;
                if pose.locked {
                    s.reference_adjust = false;
                }
            }
            "reference-visible" => {
                pose.visible = !pose.visible;
                if !pose.visible {
                    s.reference_adjust = false;
                }
            }
            "reference-opacity" => pose.opacity = opacity,
            _ => return Err(Error("Unknown reference action".into())),
        }
        s.session.set_reference_pose(pose)
    })();
    s.status = match result {
        Ok(true) => "Reference updated · one undo".into(),
        Ok(false) if s.reference_adjust => "Adjust reference · G / R / S · paths unchanged".into(),
        Ok(false) => "Reference unchanged".into(),
        Err(e) => e.to_string(),
    };
    drop(s);
    super::refresh(ui);
    if id == "reference-adjust" {
        ui.canvas.grab_focus();
    }
}
pub fn diagnostic(s: &Model) -> serde_json::Value {
    match s.session.document().reference_image() {
        Ok(Some(r)) => {
            serde_json::json!({"status":"ready","width":r.width,"height":r.height,"png_sha256":format!("{:x}",Sha256::digest(&*r.png)),"pose":{"cx":r.pose.cx,"cy":r.pose.cy,"scale":r.pose.scale,"degrees":r.pose.degrees},"opacity":r.pose.opacity,"visible":r.pose.visible,"locked":r.pose.locked,"adjust":s.reference_adjust})
        }
        Ok(None) => serde_json::json!({"status":"absent","adjust":s.reference_adjust}),
        Err(e) => {
            serde_json::json!({"status":"invalid","issue":e.to_string(),"adjust":s.reference_adjust})
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decode_canonicalizes_png_jpeg_and_rejects_invalid_oversized_nonregular_inputs() {
        let png = include_bytes!("../../../fixtures/reference/tiny.png");
        let result = canonical(png).unwrap();
        assert_eq!(
            bezziator_svg::validate_reference_png(&result).unwrap(),
            (2, 2)
        );
        let rgb = vec![255, 0, 0, 255, 0, 0, 255, 0, 0, 255, 0, 0];
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut jpeg)
            .encode(&rgb, 2, 2, image::ExtendedColorType::Rgb8)
            .unwrap();
        assert_eq!(
            bezziator_svg::validate_reference_png(&canonical(&jpeg).unwrap()).unwrap(),
            (2, 2)
        );
        let mut webp = Vec::new();
        image::codecs::webp::WebPEncoder::new_lossless(&mut webp)
            .write_image(&rgb, 2, 2, image::ExtendedColorType::Rgb8)
            .unwrap();
        assert_eq!(
            bezziator_svg::validate_reference_png(&canonical(&webp).unwrap()).unwrap(),
            (2, 2)
        );
        assert!(canonical(b"not an image").is_err());
        assert!(canonical(&png[..24]).is_err());
        let mut oversized = png.to_vec();
        oversized[16..20].copy_from_slice(&20000u32.to_be_bytes());
        assert!(canonical(&oversized).is_err());
        assert!(canonical(&vec![0; 16 * 1024 * 1024 + 1]).is_err());
        assert!(
            load_file(PathBuf::from("/dev/null"))
                .unwrap_err()
                .to_string()
                .contains("regular")
        );
    }
    #[test]
    fn reference_modal_numeric_axis_repeat_and_path_selection_are_independent() {
        let mut s = new_model(blank(), None);
        let png = include_bytes!("../../../fixtures/reference/tiny.png").to_vec();
        s.session
            .replace_reference(png, Point::new(400., 300.).unwrap(), (200., 200.))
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
        s.reference_adjust = true;
        assert!(unavailable(&s, "move").is_none());
        assert!(unavailable(&s, "move-values").is_some());
        let paths = s.session.selection().clone();
        s.session.begin_reference_transform().unwrap();
        s.view.initialized = true;
        s.view.zoom = 1.;
        s.view.pan = (0., 0.);
        s.modal = Some(Modal {
            move_basis: None,
            kind: Kind::Move,
            start: (10., 10.),
            last: (10., 10.),
            numeric: NumericFields::default(),
            handle_constraint: HandleMoveConstraint::Free,
            anchor_constraint: AnchorMoveConstraint::Free,
            axis: Some('Y'),
            drag: false,
            invalid: false,
            rebase_pointer: false,
            raw: (0., 0.),
            angle: 0.,
            factor: 1.,
        });
        update_modal(&mut s, (30., 40.), gdk::ModifierType::empty());
        let p = s
            .session
            .document()
            .reference_image()
            .unwrap()
            .unwrap()
            .pose;
        assert_eq!((p.cx, p.cy), (pose.cx, pose.cy + 30.));
        update_modal(&mut s, (30., 40.), gdk::ModifierType::empty());
        assert_eq!(
            s.session
                .document()
                .reference_image()
                .unwrap()
                .unwrap()
                .pose,
            p
        );
        assert_eq!(s.session.selection(), &paths);
        assert!(s.session.cancel());
    }
}

pub fn prepare_path_command(s: &mut Model, id: &str) {
    if matches!(
        id,
        "select"
            | "pen"
            | "draw-straight"
            | "draw-curve"
            | "continue-drawing"
            | "primitive-line"
            | "primitive-triangle"
            | "primitive-square"
            | "primitive-circle"
            | "mode"
            | "duplicate"
            | "extrude"
            | "extrude-chains"
            | "extrude-lines"
            | "reshape-segments"
            | "slide-nodes"
            | "normal-nodes"
            | "move-handles-angle"
            | "move-handles-length"
    ) || selection_action(id)
        || path_edit_command(id).is_some()
        || partition_command(id).is_some()
        || connection_command(id).is_some()
        || utility_command(id).is_some()
        || matches!(id, "offset" | "subdivide" | "simplify")
    {
        if s.reference_adjust {
            files::cancel_preview(s);
        }
        s.reference_adjust = false;
    }
}
pub fn cancel(s: &mut Model) {
    let active = s.session.operation_active();
    files::cancel_preview(s);
    if !active {
        s.reference_adjust = false;
    }
}
pub fn reconcile(s: &mut Model) {
    if s.reference_adjust
        && !s
            .session
            .document()
            .reference_image()
            .ok()
            .flatten()
            .is_some_and(|r| !r.pose.locked && r.pose.visible)
    {
        if s.session.reference_transform_active() {
            files::cancel_preview(s);
        }
        s.reference_adjust = false;
    }
}
#[cfg(test)]
mod mode_tests {
    use super::*;
    fn adjusting() -> Model {
        let mut s = new_model(blank(), None);
        s.session
            .replace_reference(
                include_bytes!("../../../fixtures/reference/tiny.png").to_vec(),
                Point::new(10., 10.).unwrap(),
                (20., 20.),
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
        s.reference_adjust = true;
        s
    }
    #[test]
    fn explicit_path_routes_new_and_idle_escape_leave_adjust_but_modal_escape_only_cancels() {
        let mut s = adjusting();
        let sel = s.session.selection().clone();
        s.session.begin_reference_transform().unwrap();
        s.session
            .preview_reference_transform(bezziator_session::Transform::Move { x: 10., y: 20. })
            .unwrap();
        cancel(&mut s);
        assert!(s.reference_adjust && !s.session.operation_active());
        cancel(&mut s);
        assert!(!s.reference_adjust);
        for id in [
            "select",
            "pen",
            "draw-curve",
            "mode",
            "duplicate",
            "extrude-lines",
        ] {
            s.reference_adjust = true;
            prepare_path_command(&mut s, id);
            assert!(!s.reference_adjust);
            assert_eq!(s.session.selection(), &sel);
        }
        s.reference_adjust = true;
        s.session.remove_reference().unwrap();
        reconcile(&mut s);
        assert!(!s.reference_adjust);
        s.session.undo();
        s.reference_adjust = true;
        s.session = Session::new(blank());
        view::reset_document_view(&mut s);
        assert!(!s.reference_adjust);
    }
}
