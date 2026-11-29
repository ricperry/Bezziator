// SPDX-License-Identifier: GPL-3.0-or-later
//! CPU raster and disposable edit overlays; sampled picking never changes source geometry.
use super::*;
#[path = "preview_jobs.rs"]
mod preview_jobs;
use bezziator_core::curves::{Bounds, Curve};
use bezziator_svg::{
    PreviewIssue, PreviewObservation, PreviewProfile, PreviewSubject, PreviewToken,
};
pub(super) use preview_jobs::{Scheduler, install_poll};
pub struct PreviewAttempt {
    pub token: PreviewToken,
    pub observations: Vec<PreviewObservation>,
    failed: bool,
    hidden_objects: BTreeSet<ObjectId>,
}
#[derive(Clone, Debug)]
pub struct Viewport {
    pub zoom: f64,
    pub pan: (f64, f64),
    pub initialized: bool,
    pub autofit: bool,
    pub last_size: (i32, i32),
}
impl Default for Viewport {
    fn default() -> Self {
        Self {
            zoom: 1.,
            pan: (40., 40.),
            initialized: false,
            autofit: true,
            last_size: (0, 0),
        }
    }
}
impl Viewport {
    pub fn zoom_at(&mut self, point: (f64, f64), factor: f64) {
        let old = self.zoom;
        self.zoom = (old * factor).clamp(0.02, 100.);
        let ratio = self.zoom / old;
        self.pan = (
            point.0 - (point.0 - self.pan.0) * ratio,
            point.1 - (point.1 - self.pan.1) * ratio,
        );
        self.initialized = true;
        self.autofit = false;
    }
}
#[derive(Clone)]
pub struct Raster {
    surface: cairo::ImageSurface,
    scale: f64,
    size: (f64, f64),
    pub(super) limited: BTreeSet<ObjectId>,
}
fn tree_with_reference(
    source: &str,
    png: Option<std::sync::Arc<Vec<u8>>>,
) -> std::result::Result<resvg::usvg::Tree, PreviewIssue> {
    // Load installed fonts once on the raster worker, never once per pointer frame.
    static FONTS: std::sync::OnceLock<std::sync::Arc<resvg::usvg::fontdb::Database>> =
        std::sync::OnceLock::new();
    let fonts = FONTS.get_or_init(|| {
        let mut db = resvg::usvg::fontdb::Database::new();
        db.load_system_fonts();
        // fontdb's fontconfig reader can select a preferred alias absent from
        // the installed fonts. Supply an installed fallback for generic families.
        use resvg::usvg::fontdb::{Family, Query};
        for (generic, candidates) in [
            (
                Family::SansSerif,
                ["Noto Sans", "DejaVu Sans", "Liberation Sans"],
            ),
            (
                Family::Serif,
                ["Noto Serif", "DejaVu Serif", "Liberation Serif"],
            ),
            (
                Family::Monospace,
                ["Noto Sans Mono", "DejaVu Sans Mono", "Liberation Mono"],
            ),
        ] {
            if db
                .query(&Query {
                    families: &[generic],
                    ..Default::default()
                })
                .is_none()
            {
                let family = candidates
                    .iter()
                    .find(|name| {
                        db.query(&Query {
                            families: &[Family::Name(name)],
                            ..Default::default()
                        })
                        .is_some()
                    })
                    .map(|s| s.to_string())
                    .or_else(|| {
                        db.faces()
                            .next()
                            .and_then(|f| f.families.first().map(|f| f.0.clone()))
                    });
                if let Some(family) = family {
                    match generic {
                        Family::SansSerif => db.set_sans_serif_family(family),
                        Family::Serif => db.set_serif_family(family),
                        Family::Monospace => db.set_monospace_family(family),
                        _ => unreachable!(),
                    }
                }
            }
        }
        std::sync::Arc::new(db)
    });
    let pixels = std::sync::atomic::AtomicU64::new(0);
    let owned_used = std::sync::atomic::AtomicBool::new(false);
    let options = resvg::usvg::Options {
        fontdb: fonts.clone(),
        font_family: "sans-serif".into(),
        image_href_resolver: resvg::usvg::ImageHrefResolver {
            resolve_data: Box::new(move |mime, data, _| {
                if mime == "image/png"
                    && png
                        .as_ref()
                        .is_some_and(|p| p.as_slice() == data.as_slice())
                    && !owned_used.swap(true, std::sync::atomic::Ordering::Relaxed)
                {
                    Some(resvg::usvg::ImageKind::PNG(data))
                } else {
                    bounded_embedded_raster(mime, data, &pixels)
                }
            }),
            resolve_string: Box::new(|_, _| None),
        },
        ..Default::default()
    };
    resvg::usvg::Tree::from_str(source, &options)
        .map_err(|e| PreviewIssue::ParseFailure(e.to_string()))
}
/// Admit only bounded embedded raster headers; the renderer owns actual decoding.
/// No local paths, network, nested SVG, or source mutations enter this resolver.
fn bounded_embedded_raster(
    mime: &str,
    data: std::sync::Arc<Vec<u8>>,
    total: &std::sync::atomic::AtomicU64,
) -> Option<resvg::usvg::ImageKind> {
    use image::ImageDecoder;
    let format = match mime {
        "image/png" => image::ImageFormat::Png,
        "image/jpeg" | "image/jpg" => image::ImageFormat::Jpeg,
        "image/webp" => image::ImageFormat::WebP,
        _ => return None,
    };
    if data.len() > 8 * 1024 * 1024 {
        return None;
    }
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(data.as_slice()), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    limits.max_alloc = Some(72 * 1024 * 1024);
    reader.limits(limits);
    let decoder = reader.into_decoder().ok()?;
    let (w, h) = decoder.dimensions();
    let count = u64::from(w) * u64::from(h);
    if count == 0 || count > 16_000_000 || decoder.total_bytes() > 64_000_000 {
        return None;
    }
    drop(decoder);
    total
        .fetch_update(
            std::sync::atomic::Ordering::Relaxed,
            std::sync::atomic::Ordering::Relaxed,
            |used| used.checked_add(count).filter(|n| *n <= 16_000_000),
        )
        .ok()?;
    Some(match format {
        image::ImageFormat::Png => resvg::usvg::ImageKind::PNG(data),
        image::ImageFormat::Jpeg => resvg::usvg::ImageKind::JPEG(data),
        image::ImageFormat::WebP => resvg::usvg::ImageKind::WEBP(data),
        _ => unreachable!(),
    })
}
fn root_clip_limits(
    doc: &SvgDocument,
    root: Affine<bezziator_core::Viewport, bezziator_core::Viewport>,
    size: (f64, f64),
) -> BTreeSet<ObjectId> {
    let mut result = BTreeSet::new();
    if root.values()
        == Affine::<bezziator_core::Viewport, bezziator_core::Viewport>::identity().values()
    {
        return result;
    }
    let map = doc
        .document_to_viewport()
        .and_then(|map| root.inverse().and_then(|inverse| map.then(inverse)).ok());
    for o in doc.objects() {
        let Some(path) = &o.path else { continue };
        let Some(map) = map else {
            result.insert(o.id);
            continue;
        };
        let unsafe_edge = path.subpaths.iter().flat_map(|s| &s.segments).any(|seg| {
            Curve::from_segment(path, seg, o.local_to_document)
                .and_then(|c| c.transformed(map))
                .and_then(|c| c.bounds())
                .map(|b| {
                    b.min.x < 8. || b.min.y < 8. || b.max.x > size.0 - 8. || b.max.y > size.1 - 8.
                })
                .unwrap_or(true)
        });
        if unsafe_edge {
            result.insert(o.id);
        }
    }
    result
}
impl Raster {
    #[cfg(test)]
    fn new(document: &SvgDocument) -> Result<Self> {
        Self::build(document).map_err(|e| Error(e.detail()))
    }
    #[cfg(test)]
    fn build(document: &SvgDocument) -> std::result::Result<Self, PreviewIssue> {
        Self::build_hidden(document, &BTreeSet::new())
    }
    fn build_hidden(
        document: &SvgDocument,
        hidden: &BTreeSet<ObjectId>,
    ) -> std::result::Result<Self, PreviewIssue> {
        let pixels = std::thread::scope(|scope| {
            std::thread::Builder::new()
                .name("bezziator-preview".into())
                .stack_size(16 * 1024 * 1024)
                .spawn_scoped(scope, || RasterPixels::build(document, hidden))
                .map_err(|e| PreviewIssue::WorkerFailure(e.to_string()))?
                .join()
                .map_err(|_| PreviewIssue::WorkerFailure("worker panicked".into()))?
        })?;
        pixels.into_raster()
    }
}
type ReferencePixels = (std::sync::Arc<Vec<u8>>, u32, u32, Vec<u8>);
struct RasterPixels {
    reference: Option<ReferencePixels>,
    data: Vec<u8>,
    width: u32,
    height: u32,
    stride: i32,
    scale: f64,
    size: (f64, f64),
    limited: BTreeSet<ObjectId>,
}
impl RasterPixels {
    fn build(
        document: &SvgDocument,
        hidden: &BTreeSet<ObjectId>,
    ) -> std::result::Result<Self, PreviewIssue> {
        Self::build_with_reference(document, hidden, false)
    }
    fn build_with_reference(
        document: &SvgDocument,
        hidden: &BTreeSet<ObjectId>,
        decode_reference: bool,
    ) -> std::result::Result<Self, PreviewIssue> {
        let (preview, root) = document
            .preview_projection_hidden(hidden)
            .map_err(|e| PreviewIssue::PrecisionFailure(e.to_string()))?;
        let png = document
            .reference_image()
            .ok()
            .flatten()
            .map(|r| r.png.clone());
        let tree = tree_with_reference(&preview, png)?;
        let size = (tree.size().width() as f64, tree.size().height() as f64);
        let scale = (16_000_000. / (size.0 * size.1)).sqrt().min(1.);
        let width = (size.0 * scale).ceil().clamp(1., 16_000_000.) as u32;
        let height = (size.1 * scale).ceil().clamp(1., 16_000_000.) as u32;
        if width as u64 * height as u64 > 16_000_000 {
            return Err(PreviewIssue::PixelBudget("16 million pixels".into()));
        }
        let mut pixmap = resvg::tiny_skia::Pixmap::new(width, height)
            .ok_or_else(|| PreviewIssue::AllocationFailure("pixmap".into()))?;
        let matrix = root.values().map(|v| (v * scale) as f32);
        if matrix.iter().any(|v| !v.is_finite()) {
            return Err(PreviewIssue::PrecisionFailure(
                "root transform exceeds f32".into(),
            ));
        }
        resvg::render(
            &tree,
            resvg::tiny_skia::Transform::from_row(
                matrix[0], matrix[1], matrix[2], matrix[3], matrix[4], matrix[5],
            ),
            &mut pixmap.as_mut(),
        );
        let limited = root_clip_limits(document, root, size)
            .difference(hidden)
            .copied()
            .collect();
        let (width, height) = (pixmap.width(), pixmap.height());
        let stride = (width * 4) as i32;
        let mut data = vec![0_u8; stride as usize * height as usize];
        for y in 0..height as usize {
            for x in 0..width as usize {
                let input = (y * width as usize + x) * 4;
                let output = y * stride as usize + x * 4;
                let p = &pixmap.data()[input..input + 4];
                let pixel = if cfg!(target_endian = "little") {
                    [p[2], p[1], p[0], p[3]]
                } else {
                    [p[3], p[0], p[1], p[2]]
                };
                data[output..output + 4].copy_from_slice(&pixel);
            }
        }
        let reference = if decode_reference {
            document
                .reference_image()
                .ok()
                .flatten()
                .map(|image| {
                    let rgba =
                        image::load_from_memory_with_format(&image.png, image::ImageFormat::Png)
                            .map_err(|e| PreviewIssue::ParseFailure(e.to_string()))?
                            .to_rgba8();
                    let mut data = rgba.into_raw();
                    for pixel in data.chunks_exact_mut(4) {
                        let a = u16::from(pixel[3]);
                        let r = ((u16::from(pixel[0]) * a + 127) / 255) as u8;
                        let g = ((u16::from(pixel[1]) * a + 127) / 255) as u8;
                        let b = ((u16::from(pixel[2]) * a + 127) / 255) as u8;
                        pixel.copy_from_slice(&if cfg!(target_endian = "little") {
                            [b, g, r, pixel[3]]
                        } else {
                            [pixel[3], r, g, b]
                        });
                    }
                    Ok((image.png.clone(), image.width, image.height, data))
                })
                .transpose()?
        } else {
            None
        };
        Ok(Self {
            reference,
            data,
            width,
            height,
            stride,
            scale,
            size,
            limited,
        })
    }
    fn into_raster(self) -> std::result::Result<Raster, PreviewIssue> {
        let surface = cairo::ImageSurface::create_for_data(
            self.data,
            cairo::Format::ARgb32,
            self.width as i32,
            self.height as i32,
            self.stride,
        )
        .map_err(|e| PreviewIssue::AllocationFailure(e.to_string()))?;
        Ok(Raster {
            surface,
            scale: self.scale,
            size: self.size,
            limited: self.limited,
        })
    }
}
pub fn reset_document_view(s: &mut Model) {
    s.preview_jobs.reset();
    s.reference_adjust = false;
    s.view = Viewport::default();
    s.frame_return = None;
    s.cache = None;
    s.preview_attempt = None;
    s.cycle.clear();
}
pub fn reconcile_frame(s: &mut Model) {
    if s.frame_return
        .as_ref()
        .is_some_and(|(revision, _)| *revision != s.session.revision())
    {
        s.frame_return = None;
    }
}
pub fn frame_or_return(s: &mut Model, width: i32, height: i32) -> Result<()> {
    reconcile_frame(s);
    if let Some((_, view)) = s.frame_return.take() {
        s.view = view;
        s.status = "Returned to previous view".into();
    } else {
        let previous = s.view.clone();
        frame_selection(s, width, height)?;
        s.frame_return = Some((s.session.revision(), previous));
        s.status = "Framed selection · Numpad Decimal returns".into();
    }
    Ok(())
}
pub fn fit(s: &mut Model, width: i32, height: i32) {
    let size = s
        .cache
        .as_ref()
        .or_else(|| s.preview_jobs.backdrop())
        .map(|r| r.size)
        .or_else(|| s.preview_jobs.paper_size())
        .unwrap_or((800., 600.));
    s.view.zoom = ((width as f64 - 64.) / size.0)
        .min((height as f64 - 64.) / size.1)
        .clamp(0.02, 100.);
    s.view.pan = (
        (width as f64 - size.0 * s.view.zoom) / 2.,
        (height as f64 - size.1 * s.view.zoom) / 2.,
    );
    s.view.initialized = true;
    s.view.last_size = (width, height);
}
pub fn frame_selection(s: &mut Model, width: i32, height: i32) -> Result<()> {
    let map = s
        .session
        .document()
        .document_to_viewport()
        .ok_or_else(|| Error("Viewport mapping unresolved".into()))?;
    let mut bounds: Option<Bounds<bezziator_core::Viewport>> = None;
    for r in &s.session.selection().selected {
        if !s.session.is_ref_visible(*r) {
            continue;
        }
        if let Some(p) = control(s, *r) {
            let p = map.point(p)?;
            bounds.get_or_insert(Bounds::point(p)).include(p);
            continue;
        }
        for curve in curves(s, *r) {
            let b = curve.transformed(map)?.bounds()?;
            if let Some(total) = &mut bounds {
                total.union(b)
            } else {
                bounds = Some(b)
            }
        }
        if matches!(r, Ref::Object(..) | Ref::Subpath(..)) {
            let o = s.session.document().object(r.object())?;
            if let Some(path) = &o.path {
                for sub in &path.subpaths {
                    if matches!(r,Ref::Subpath(_,id)if *id!=sub.id) {
                        continue;
                    }
                    for a in &sub.anchors {
                        let p = map.point(o.local_to_document.point(a.point)?)?;
                        bounds.get_or_insert(Bounds::point(p)).include(p);
                    }
                }
            }
        }
    }
    let bounds =
        bounds.ok_or_else(|| Error("Select visible elements with known bounds to frame".into()))?;
    let center = bounds.center()?;
    let (w, h) = (bounds.max.x - bounds.min.x, bounds.max.y - bounds.min.y);
    finite(&[w, h])?;
    let width = width.max(128) as f64;
    let height = height.max(128) as f64;
    let zoom = if w == 0. && h == 0. {
        s.view.zoom
    } else {
        ((width - 96.) / w.max(1e-12))
            .min((height - 96.) / h.max(1e-12))
            .clamp(0.02, 100.)
    };
    let pan = (width / 2. - center.x * zoom, height / 2. - center.y * zoom);
    finite(&[pan.0, pan.1])?;
    s.view.zoom = zoom;
    s.view.pan = pan;
    s.view.initialized = true;
    s.view.autofit = false;
    s.view.last_size = (width as i32, height as i32);
    Ok(())
}
pub fn to_document(s: &Model, p: (f64, f64)) -> Result<Point<Document>> {
    let viewport = Point::new(
        (p.0 - s.view.pan.0) / s.view.zoom,
        (p.1 - s.view.pan.1) / s.view.zoom,
    )?;
    s.session
        .document()
        .document_to_viewport()
        .ok_or_else(|| Error("Viewport mapping unresolved".into()))?
        .inverse()?
        .point(viewport)
}
pub fn screen(s: &Model, p: Point<Document>) -> Result<(f64, f64)> {
    let p = s
        .session
        .document()
        .document_to_viewport()
        .ok_or_else(|| Error("Viewport mapping unresolved".into()))?
        .point(p)?;
    Ok((
        s.view.pan.0 + p.x * s.view.zoom,
        s.view.pan.1 + p.y * s.view.zoom,
    ))
}
fn control(s: &Model, reference: Ref) -> Option<Point<Document>> {
    let o = s.session.document().object(reference.object()).ok()?;
    let path = o.path.as_ref()?;
    match reference {
        Ref::Anchor(_, id) => o.local_to_document.point(path.anchor(id)?.point).ok(),
        Ref::Handle(_, id, side) => o
            .local_to_document
            .point(handles::handle(path, id, side)?)
            .ok(),
        _ => None,
    }
}
pub fn pivot(s: &Model, _kind: u32) -> Result<Point<Document>> {
    Ok(s.session
        .edit_context(&edit_settings(s, None, false)?)?
        .pivot)
}
fn curves(s: &Model, r: Ref) -> Vec<Curve<Document>> {
    let Ok(o) = s.session.document().object(r.object()) else {
        return vec![];
    };
    let Some(path) = &o.path else { return vec![] };
    let mut result = Vec::new();
    for sub in &path.subpaths {
        if let Ref::Subpath(_, sid) = r
            && sid != sub.id
        {
            continue;
        }
        for seg in &sub.segments {
            if let Ref::Segment(_, sid) = r
                && sid != seg.id
            {
                continue;
            }
            if let Ok(c) = Curve::from_segment(path, seg, o.local_to_document) {
                result.push(c);
            }
        }
    }
    result
}
fn ref_lines(s: &Model, r: Ref) -> Vec<Vec<(f64, f64)>> {
    curves(s, r)
        .iter()
        .map(|c| {
            (0..=64)
                .filter_map(|i| c.at(i as f64 / 64.).ok().map(|p| (p.x, p.y)))
                .collect()
        })
        .collect()
}
pub fn path_lines(s: &Model, id: ObjectId) -> Vec<Vec<(f64, f64)>> {
    ref_lines(s, Ref::Object(id))
}
fn screen_map(s: &Model) -> Result<Affine<Document, bezziator_core::Viewport>> {
    Ok(edit_settings(s, None, false)?.screen)
}
/// Host picking eligibility, independent of element filter. Session also checks scope.
pub fn selection_objects(s: &Model) -> BTreeSet<ObjectId> {
    s.session
        .document()
        .objects()
        .iter()
        .filter(|o| {
            s.session.is_ref_visible(Ref::Object(o.id))
                && o.visible
                && !o.locked
                && !s.cache.as_ref().is_some_and(|r| r.limited.contains(&o.id))
        })
        .map(|o| o.id)
        .collect()
}
/// Bulk A keeps nodes/actual handles; direct picking has no type gate.
pub fn eligible(s: &Model) -> Vec<Ref> {
    candidates(s, false, false)
}
fn candidates(s: &Model, segments: bool, subpaths: bool) -> Vec<Ref> {
    let mut refs = Vec::new();
    let allowed = selection_objects(s);
    for o in s.session.document().objects() {
        if !allowed.contains(&o.id) {
            continue;
        }
        if !s.session.edit_mode() {
            refs.push(Ref::Object(o.id));
            continue;
        }
        if !s.session.selection().edit_scope.contains(&o.id) {
            continue;
        }
        let Some(path) = &o.path else { continue };
        for sub in &path.subpaths {
            if subpaths {
                refs.push(Ref::Subpath(o.id, sub.id));
            }
            for a in &sub.anchors {
                refs.push(Ref::Anchor(o.id, a.id));
                for side in [Side::Incoming, Side::Outgoing] {
                    if handles::handle(path, a.id, side).is_some() {
                        refs.push(Ref::Handle(o.id, a.id, side));
                    }
                }
            }
            if segments {
                refs.extend(sub.segments.iter().map(|seg| Ref::Segment(o.id, seg.id)));
            }
        }
    }
    refs.retain(|r| s.session.is_ref_visible(*r));
    refs
}
pub fn invert_refs(s: &Model) -> Vec<Ref> {
    if !s.session.edit_mode() {
        return eligible(s);
    }
    let selected = &s.session.selection().selected;
    let nodes = selected.iter().any(|r| matches!(r, Ref::Anchor(..)));
    let handles = selected.iter().any(|r| matches!(r, Ref::Handle(..)));
    let segments = selected.iter().any(|r| matches!(r, Ref::Segment(..)));
    let subpaths = selected.iter().any(|r| matches!(r, Ref::Subpath(..)));
    let objects = selected.iter().any(|r| matches!(r, Ref::Object(_)));
    if !nodes && !handles && !segments && !subpaths && !objects {
        return eligible(s);
    }
    let mut result = candidates(s, segments, subpaths)
        .into_iter()
        .filter(|r| match r {
            Ref::Anchor(..) => nodes,
            Ref::Handle(..) => handles,
            Ref::Segment(..) => segments,
            Ref::Subpath(..) => subpaths,
            Ref::Object(_) => false,
        })
        .collect::<Vec<_>>();
    if objects {
        let allowed = selection_objects(s);
        result.extend(
            s.session
                .document()
                .objects()
                .iter()
                .filter(|o| {
                    allowed.contains(&o.id) && s.session.selection().edit_scope.contains(&o.id)
                })
                .map(|o| Ref::Object(o.id)),
        );
    }
    result
}
fn filled_hit(s: &Model, id: ObjectId, p: (f64, f64)) -> bool {
    let Ok(o) = s.session.document().object(id) else {
        return false;
    };
    if !o.filled {
        return false;
    }
    let Some(path) = &o.path else { return false };
    let Ok(map) = screen_map(s) else { return false };
    let mut winding = 0_i32;
    let mut work = 0;
    for sub in &path.subpaths {
        let mut ring = Vec::new();
        for seg in &sub.segments {
            let Ok(curve) = Curve::from_segment(path, seg, o.local_to_document)
                .and_then(|c| c.transformed(map))
            else {
                return false;
            };
            let steps = if matches!(curve, Curve::Line(..)) {
                1
            } else {
                64
            };
            for i in 0..steps {
                work += 1;
                if work > 200_000 {
                    return false;
                }
                if let Ok(q) = curve.at(i as f64 / steps as f64) {
                    ring.push(q);
                }
            }
        }
        if let Some(a) = sub
            .segments
            .last()
            .and_then(|seg| path.anchor(seg.end))
            .and_then(|a| o.local_to_document.point(a.point).ok())
            .and_then(|p| map.point(p).ok())
        {
            ring.push(a);
        }
        if ring.len() < 3 {
            continue;
        }
        for i in 0..ring.len() {
            let a = ring[i];
            let b = ring[(i + 1) % ring.len()];
            if (a.y <= p.1 && b.y > p.1) || (b.y <= p.1 && a.y > p.1) {
                let x = a.x + (p.1 - a.y) / (b.y - a.y) * (b.x - a.x);
                if x > p.0 {
                    winding += if b.y > a.y { 1 } else { -1 };
                }
            }
        }
    }
    if o.fill_rule == "evenodd" {
        winding % 2 != 0
    } else {
        winding != 0
    }
}
/// Parameter is captured once at press, in the same screen metric used for picking.
pub fn segment_parameter(s: &Model, reference: Ref, p: (f64, f64)) -> Result<f64> {
    let Ref::Segment(id, sid) = reference else {
        return Err(Error("Select a segment to reshape".into()));
    };
    let o = s.session.document().object(id)?;
    let path = o
        .path
        .as_ref()
        .ok_or_else(|| Error("Opaque path cannot be reshaped".into()))?;
    let segment = path
        .segment(sid)
        .ok_or_else(|| Error("Stale reshape segment".into()))?;
    let curve =
        Curve::from_segment(path, segment, o.local_to_document)?.transformed(screen_map(s)?)?;
    Ok(curve.closest(Point::new(p.0, p.1)?, 0.05)?.1)
}
pub fn pick(s: &Model, p: (f64, f64)) -> Vec<(Ref, f64)> {
    let Ok(map) = screen_map(s) else {
        return vec![];
    };
    let Ok(point) = Point::<bezziator_core::Viewport>::new(p.0, p.1) else {
        return vec![];
    };
    let mut result = Vec::new();
    let mut budget = 0;
    for r in candidates(s, true, false) {
        let distance = if matches!(r,Ref::Object(id)if filled_hit(s,id,p)) {
            0.
        } else if let Some(p) = control(s, r).and_then(|p| map.point(p).ok()) {
            (p.x - point.x).hypot(p.y - point.y)
        } else {
            curves(s, r)
                .iter()
                .filter_map(|c| {
                    budget += 1;
                    if budget > 16384 {
                        return None;
                    }
                    let c = c.transformed(map).ok()?;
                    let bounds = c.bounds().ok()?;
                    if point.x < bounds.min.x - 9.
                        || point.x > bounds.max.x + 9.
                        || point.y < bounds.min.y - 9.
                        || point.y > bounds.max.y + 9.
                    {
                        return None;
                    }
                    let (q, _) = c.closest(point, 0.05).ok()?;
                    Some((q.x - point.x).hypot(q.y - point.y))
                })
                .fold(f64::INFINITY, f64::min)
        };
        if distance <= 9. {
            result.push((r, distance));
        }
    }
    // Parent contours are explicit cycling alternatives only at visible segment hits.
    let mut parents = std::collections::BTreeMap::<Ref, f64>::new();
    for &(r, d) in &result {
        if let Ref::Segment(id, seg) = r
            && let Ok(o) = s.session.document().object(id)
            && let Some(path) = &o.path
            && let Some(sub) = path
                .subpaths
                .iter()
                .find(|sub| sub.segments.iter().any(|s| s.id == seg))
        {
            let r = Ref::Subpath(id, sub.id);
            if s.session.is_ref_visible(r) {
                parents
                    .entry(r)
                    .and_modify(|old| *old = old.min(d))
                    .or_insert(d);
            }
        }
    }
    result.extend(parents);
    let layer = |r: Ref| match r {
        Ref::Anchor(..) | Ref::Handle(..) | Ref::Object(_) => 0,
        Ref::Segment(..) => 1,
        Ref::Subpath(..) => 2,
    };
    result.sort_by(|a, b| {
        layer(a.0)
            .cmp(&layer(b.0))
            .then(a.1.total_cmp(&b.1))
            .then(a.0.cmp(&b.0))
    });
    result
}
/// Crossing selection in screen space. Adaptive visual tolerance is 0.25 logical px.
pub fn box_refs(s: &Model, a: (f64, f64), b: (f64, f64)) -> Vec<Ref> {
    let Ok(map) = screen_map(s) else {
        return vec![];
    };
    let rect: Bounds<bezziator_core::Viewport> = Bounds {
        min: Point::new(a.0.min(b.0), a.1.min(b.1)).unwrap(),
        max: Point::new(a.0.max(b.0), a.1.max(b.1)).unwrap(),
    };
    let inside = |p: Point<bezziator_core::Viewport>| {
        p.x >= rect.min.x && p.x <= rect.max.x && p.y >= rect.min.y && p.y <= rect.max.y
    };
    let crossing = |curve: &Curve<bezziator_core::Viewport>| -> bool {
        let mut stack = vec![(0., 1., 0)];
        let mut work = 0;
        while let Some((a, b, depth)) = stack.pop() {
            work += 1;
            if work > 16384 {
                return false;
            }
            let Ok(bounds) = curve.bounds_between(a, b) else {
                return false;
            };
            if bounds.max.x < rect.min.x
                || bounds.min.x > rect.max.x
                || bounds.max.y < rect.min.y
                || bounds.min.y > rect.max.y
            {
                continue;
            }
            if curve.at(a).is_ok_and(inside) || curve.at(b).is_ok_and(inside) {
                return true;
            }
            if (bounds.max.x - bounds.min.x).hypot(bounds.max.y - bounds.min.y) <= 0.25 {
                return true;
            }
            if depth >= 32 {
                return false;
            }
            let mid = a / 2. + b / 2.;
            stack.extend([(a, mid, depth + 1), (mid, b, depth + 1)]);
        }
        false
    };
    let all = candidates(s, true, false);
    let points = all
        .iter()
        .copied()
        .filter(|r| {
            control(s, *r)
                .and_then(|p| map.point(p).ok())
                .is_some_and(inside)
        })
        .collect::<BTreeSet<_>>();
    all.into_iter()
        .filter(|r| {
            if let Ref::Segment(id, sid) = r
                && let Ok(o) = s.session.document().object(*id)
                && let Some(path) = &o.path
                && let Some(seg) = path.segment(*sid)
                && [
                    Ref::Anchor(*id, seg.start),
                    Ref::Anchor(*id, seg.end),
                    Ref::Handle(*id, seg.start, Side::Outgoing),
                    Ref::Handle(*id, seg.end, Side::Incoming),
                ]
                .iter()
                .any(|r| points.contains(r))
            {
                return false;
            }

            if let Some(p) = control(s, *r).and_then(|p| map.point(p).ok()) {
                inside(p)
            } else {
                curves(s, *r)
                    .iter()
                    .filter_map(|c| c.transformed(map).ok())
                    .any(|c| crossing(&c))
            }
        })
        .collect()
}
pub fn ensure_preview(s: &mut Model) -> Result<()> {
    let profile = PreviewProfile::cpu();
    let hidden_objects = s.session.preview_hidden_objects();
    let hash: [u8; 32] = Sha256::digest(s.session.document().source().as_bytes()).into();
    if s.preview_attempt.as_ref().is_some_and(|a| {
        a.token.source_sha256 == hash
            && a.hidden_objects == hidden_objects
            && a.token.profile == profile.id
            && (s.cache.is_some() || a.failed)
    }) {
        return if s.cache.is_some() {
            Ok(())
        } else {
            Err(Error(
                s.preview_attempt.as_ref().unwrap().observations[0]
                    .issue
                    .detail(),
            ))
        };
    }
    s.render_generation = s.render_generation.wrapping_add(1);
    let token = s
        .session
        .document()
        .preview_token(&profile, s.render_generation);
    let mut observations = Vec::new();
    let result = match Raster::build_hidden(s.session.document(), &hidden_objects) {
        Ok(r) => {
            if r.scale < 1. {
                observations.push(PreviewObservation {
                    token: token.clone(),
                    subject: PreviewSubject::Document,
                    issue: PreviewIssue::Downsample { scale: r.scale },
                })
            }
            for id in &r.limited {
                observations.push(PreviewObservation {
                    token: token.clone(),
                    subject: PreviewSubject::Object(*id),
                    issue: PreviewIssue::RootClip,
                })
            }
            s.cache = Some(r);
            Ok(())
        }
        Err(issue) => {
            let message = issue.detail();
            observations.push(PreviewObservation {
                token: token.clone(),
                subject: PreviewSubject::Document,
                issue,
            });
            s.cache = None;
            Err(Error(message))
        }
    };
    s.preview_attempt = Some(PreviewAttempt {
        failed: result.is_err(),
        hidden_objects,
        token,
        observations,
    });
    result
}
#[cfg(test)]
pub fn draw(s: &mut Model, cr: &cairo::Context, width: i32, height: i32) -> Result<()> {
    ensure_preview(s)?;
    draw_layers(s, cr, width, height)
}
pub fn draw_async(s: &mut Model, cr: &cairo::Context, width: i32, height: i32) -> Result<()> {
    preview_jobs::update(s)?;
    draw_layers(s, cr, width, height)
}
fn live_outline(s: &Model, id: ObjectId, cr: &cairo::Context) -> Result<()> {
    let object = s.session.document().object(id)?;
    let Some(path) = &object.path else {
        return Ok(());
    };
    let map = screen_map(s)?;
    for sub in &path.subpaths {
        for (index, segment) in sub.segments.iter().enumerate() {
            let curve =
                Curve::from_segment(path, segment, object.local_to_document)?.transformed(map)?;
            if index == 0 {
                let p = curve.at(0.)?;
                cr.move_to(p.x, p.y);
            }
            match curve {
                Curve::Line(_, b) => cr.line_to(b.x, b.y),
                Curve::Cubic(p) => cr.curve_to(p[1].x, p[1].y, p[2].x, p[2].y, p[3].x, p[3].y),
                Curve::Quadratic(p) => cr.curve_to(
                    (p[0].x + 2. * p[1].x) / 3.,
                    (p[0].y + 2. * p[1].y) / 3.,
                    (p[2].x + 2. * p[1].x) / 3.,
                    (p[2].y + 2. * p[1].y) / 3.,
                    p[2].x,
                    p[2].y,
                ),
                arc @ Curve::Arc { .. } => {
                    for i in 1..=64 {
                        let p = arc.at(i as f64 / 64.)?;
                        cr.line_to(p.x, p.y);
                    }
                }
            }
        }
        cr.stroke().map_err(|e| Error(e.to_string()))?;
    }
    Ok(())
}
fn draw_layers(s: &mut Model, cr: &cairo::Context, width: i32, height: i32) -> Result<()> {
    if s.cache.as_ref().is_some_and(|r| !r.limited.is_empty())
        && !s.session.operation_active()
        && !s.status.contains("Preview clipping limit")
    {
        s.status
            .push_str(" · Preview clipping limit: affected edge paths cannot be picked");
    }
    if !s.view.initialized || (s.view.autofit && s.view.last_size != (width, height)) {
        fit(s, width, height);
    }
    s.view.last_size = (width, height);
    cr.set_source_rgb(0.27, 0.28, 0.30);
    cr.paint().map_err(|e| Error(e.to_string()))?;
    let raster = if s.preview_jobs.pending {
        s.preview_jobs.backdrop()
    } else {
        s.cache.as_ref()
    };
    if let Some(raster) = raster {
        cr.save().map_err(|e| Error(e.to_string()))?;
        cr.translate(s.view.pan.0, s.view.pan.1);
        cr.scale(s.view.zoom, s.view.zoom);
        cr.set_source_rgb(1., 1., 1.);
        cr.rectangle(0., 0., raster.size.0, raster.size.1);
        cr.fill().map_err(|e| Error(e.to_string()))?;
        cr.scale(1. / raster.scale, 1. / raster.scale);
        cr.set_source_surface(&raster.surface, 0., 0.)
            .map_err(|e| Error(e.to_string()))?;
        cr.paint().map_err(|e| Error(e.to_string()))?;
        cr.restore().map_err(|e| Error(e.to_string()))?;
    } else {
        let size = s.preview_jobs.paper_size().unwrap_or((800., 600.));
        cr.save().map_err(|e| Error(e.to_string()))?;
        cr.translate(s.view.pan.0, s.view.pan.1);
        cr.scale(s.view.zoom, s.view.zoom);
        cr.set_source_rgb(1., 1., 1.);
        cr.rectangle(0., 0., size.0, size.1);
        cr.fill().map_err(|e| Error(e.to_string()))?;
        cr.restore().map_err(|e| Error(e.to_string()))?;
        s.preview_jobs.paint_reference(s, cr)?;
    }
    if s.preview_jobs.pending {
        cr.set_source_rgb(1., 1., 1.);
        cr.rectangle(8., 8., 490., 24.);
        cr.fill().map_err(|e| Error(e.to_string()))?;
        cr.set_source_rgb(0.12, 0.18, 0.25);
        cr.move_to(15., 25.);
        cr.show_text(if s.preview_jobs.failed {
            "SVG appearance unavailable · current paths shown as outlines"
        } else {
            "Updating SVG appearance · current paths shown as outlines"
        })
        .map_err(|e| Error(e.to_string()))?;
    }
    if s.snap {
        cr.set_source_rgba(0.4, 0.5, 0.6, 0.25);
        cr.set_line_width(0.5);
        for x in (0..=800).step_by(10) {
            if let (Ok(a), Ok(b)) = (
                screen(s, Point::new(x as f64, 0.)?),
                screen(s, Point::new(x as f64, 600.)?),
            ) {
                cr.move_to(a.0, a.1);
                cr.line_to(b.0, b.1);
            }
        }
        for y in (0..=600).step_by(10) {
            if let (Ok(a), Ok(b)) = (
                screen(s, Point::new(0., y as f64)?),
                screen(s, Point::new(800., y as f64)?),
            ) {
                cr.move_to(a.0, a.1);
                cr.line_to(b.0, b.1);
            }
        }
        let _ = cr.stroke();
    }
    for o in s.session.document().objects() {
        if !s.session.is_ref_visible(Ref::Object(o.id))
            || !o.visible
            || s.cache.as_ref().is_some_and(|r| r.limited.contains(&o.id))
        {
            continue;
        }
        let object_selected = s.session.selection().selected.contains(&Ref::Object(o.id));
        if object_selected || s.preview_jobs.live_paths.contains(&o.id) {
            cr.set_source_rgb(0.95, 0.35, 0.05);
            cr.set_line_width(2.);
            cr.set_dash(&[6., 3.], 0.);
            if s.preview_jobs.live_paths.contains(&o.id) {
                live_outline(s, o.id, cr)?;
            } else {
                for line in path_lines(s, o.id) {
                    for (i, p) in line.iter().enumerate() {
                        if let Ok(p) = screen(s, Point::new(p.0, p.1)?) {
                            if i == 0 {
                                cr.move_to(p.0, p.1);
                            } else {
                                cr.line_to(p.0, p.1);
                            }
                        }
                    }
                    let _ = cr.stroke();
                }
            }
        }
        cr.set_dash(&[], 0.);
        for reference in &s.session.selection().selected {
            if reference.object() == o.id
                && s.session.is_ref_visible(*reference)
                && matches!(reference, Ref::Subpath(..) | Ref::Segment(..))
            {
                cr.set_source_rgb(0.95, 0.35, 0.05);
                cr.set_line_width(3.);
                cr.set_dash(&[6., 3.], 0.);
                for line in ref_lines(s, *reference) {
                    for (i, p) in line.iter().enumerate() {
                        if let Ok(p) = screen(s, Point::new(p.0, p.1)?) {
                            if i == 0 {
                                cr.move_to(p.0, p.1);
                            } else {
                                cr.line_to(p.0, p.1);
                            }
                        }
                    }
                    let _ = cr.stroke();
                }
            }
        }
        cr.set_dash(&[], 0.);
        if let Some(active) = s.session.selection().active
            && active.object() == o.id
            && s.session.is_ref_visible(active)
            && s.session.selection().selected.contains(&active)
            && matches!(
                active,
                Ref::Object(..) | Ref::Subpath(..) | Ref::Segment(..)
            )
        {
            let p = curves(s, active).first().and_then(|c| c.at(0.5).ok());
            if let Some(p) = p.and_then(|p| screen(s, p).ok()) {
                cr.set_source_rgb(0.12, 0.25, 0.45);
                cr.set_line_width(2.);
                cr.arc(p.0, p.1, 7., 0., std::f64::consts::TAU);
                cr.move_to(p.0 - 10., p.1);
                cr.line_to(p.0 + 10., p.1);
                let _ = cr.stroke();
            }
        }
        if !s.session.edit_mode() || !s.session.selection().edit_scope.contains(&o.id) {
            continue;
        }
        let Some(path) = &o.path else { continue };
        for sub in &path.subpaths {
            for a in &sub.anchors {
                let anchor = screen(s, o.local_to_document.point(a.point)?)?;
                for side in [Side::Incoming, Side::Outgoing] {
                    if s.session.is_ref_visible(Ref::Handle(o.id, a.id, side))
                        && let Some(h) = handles::handle(path, a.id, side)
                    {
                        let hp = screen(s, o.local_to_document.point(h)?)?;
                        cr.set_source_rgba(0.15, 0.35, 0.65, 0.65);
                        cr.set_line_width(1.);
                        cr.move_to(anchor.0, anchor.1);
                        cr.line_to(hp.0, hp.1);
                        let _ = cr.stroke();
                        marker(cr, hp, Ref::Handle(o.id, a.id, side), s);
                    }
                }
                if s.session.is_ref_visible(Ref::Anchor(o.id, a.id)) {
                    marker(cr, anchor, Ref::Anchor(o.id, a.id), s);
                }
            }
        }
    }
    if let Some(feedback) = s.session.snap_feedback()
        && let Ok(p) = screen(s, feedback.point)
    {
        cr.set_source_rgb(0.8, 0.1, 0.6);
        cr.set_line_width(2.);
        cr.rectangle(p.0 - 7., p.1 - 7., 14., 14.);
        let _ = cr.stroke();
    }
    if let Ok(p) = screen(s, s.cursor) {
        cr.set_source_rgb(0.75, 0.15, 0.2);
        cr.set_line_width(1.5);
        cr.arc(p.0, p.1, 7., 0., std::f64::consts::TAU);
        cr.move_to(p.0 - 11., p.1);
        cr.line_to(p.0 + 11., p.1);
        cr.move_to(p.0, p.1 - 11.);
        cr.line_to(p.0, p.1 + 11.);
        let _ = cr.stroke();
    }
    if let Some(start) = s.box_start {
        cr.set_source_rgba(0.1, 0.45, 0.9, 0.2);
        cr.rectangle(
            start.0.min(s.pointer.0),
            start.1.min(s.pointer.1),
            (s.pointer.0 - start.0).abs(),
            (s.pointer.1 - start.1).abs(),
        );
        let _ = cr.fill_preserve();
        cr.set_source_rgb(0.1, 0.4, 0.8);
        let _ = cr.stroke();
    }
    if !s.session.reference_transform_active()
        && s.proportional
        && s.session.has_proportional_seeds().unwrap_or(false)
        && s.modal.as_ref().is_some_and(|m| {
            !matches!(m.kind, Kind::Reshape) && m.anchor_constraint == AnchorMoveConstraint::Free
        })
        && let Ok(p) = pivot(s, s.pivot)
    {
        let [a, b, c, d, e, f] = screen_map(s)?.values();
        cr.save().map_err(|e| Error(e.to_string()))?;
        cr.transform(cairo::Matrix::new(a, b, c, d, e, f));
        cr.arc(p.x, p.y, s.radius, 0., std::f64::consts::TAU);
        cr.restore().map_err(|e| Error(e.to_string()))?;
        cr.set_source_rgba(0.2, 0.4, 0.8, 0.5);
        cr.set_line_width(1.);
        let _ = cr.stroke();
    }
    diagnostics(s);
    Ok(())
}
fn marker(cr: &cairo::Context, p: (f64, f64), r: Ref, s: &Model) {
    let selected = s.session.selection().selected.contains(&r);
    let active = s.session.selection().active == Some(r);
    cr.set_line_width(if active { 2.5 } else { 1.2 });
    match r {
        Ref::Anchor(..) => cr.rectangle(p.0 - 4., p.1 - 4., 8., 8.),
        Ref::Handle(_, _, Side::Incoming) => {
            cr.move_to(p.0, p.1 - 5.);
            cr.line_to(p.0 + 5., p.1);
            cr.line_to(p.0, p.1 + 5.);
            cr.line_to(p.0 - 5., p.1);
            cr.close_path();
        }
        _ => cr.arc(p.0, p.1, 4., 0., std::f64::consts::TAU),
    };
    if selected {
        cr.set_source_rgb(0.98, 0.48, 0.06);
    } else {
        cr.set_source_rgb(1., 1., 1.);
    }
    let _ = cr.fill_preserve();
    cr.set_source_rgb(0.12, 0.25, 0.45);
    let _ = cr.stroke();
    if active {
        cr.arc(p.0, p.1, 7., 0., std::f64::consts::TAU);
        let _ = cr.stroke();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn model(body: &str) -> Model {
        let mut s = new_model(
            SvgDocument::parse(format!(
                "<svg xmlns='{SVG_NS}' width='400' height='300'>{body}</svg>"
            ))
            .unwrap(),
            None,
        );
        s.view.pan = (0., 0.);
        s.view.zoom = 1.;
        s.view.initialized = true;
        s.view.autofit = false;
        s
    }
    #[test]
    fn ref_specific_pick_crossing_and_true_arc() {
        let mut s = model("<path fill='none' d='M0 0L100 0 M0 100L100 100'/>");
        let o = s.session.document().objects()[0].clone();
        s.session.set_edit_mode(true).unwrap();
        s.session
            .set_selection(Selection {
                edit_scope: BTreeSet::from([o.id]),
                ..Default::default()
            })
            .unwrap();
        let expected = Ref::Segment(o.id, o.path.as_ref().unwrap().subpaths[1].segments[0].id);
        let hits = pick(&s, (50., 100.));
        assert_eq!(hits[0].0, expected);
        assert!(hits.iter().any(|h| matches!(h.0, Ref::Subpath(..))));
        assert_eq!(box_refs(&s, (49., 95.), (51., 105.)), vec![expected]);
        assert_eq!(
            pick(&s, (50., 100.)).last().unwrap().0,
            Ref::Subpath(o.id, o.path.as_ref().unwrap().subpaths[1].id)
        );
        let s = model("<path fill='none' d='M100 0A100 100 0 0 1 0 100'/>");
        assert_eq!(pick(&s, (70.710678, 70.710678)).len(), 1);
        assert!(pick(&s, (50., 50.)).is_empty());
    }
    #[test]
    fn compound_fill_holes_and_collapsed_handle_overlap() {
        let s = model(
            "<path fill-rule='evenodd' d='M0 0L100 0L100 100L0 100Z M30 30L70 30L70 70L30 70Z'/>",
        );
        assert_eq!(pick(&s, (15., 15.)).len(), 1);
        assert!(pick(&s, (50., 50.)).is_empty());
        let mut s = model("<path fill='none' d='M0 0C30 0 100 0 100 0C100 0 170 0 200 0'/>");
        let o = s.session.document().objects()[0].clone();
        let a = o.path.as_ref().unwrap().subpaths[0].anchors[1].id;
        s.session.set_edit_mode(true).unwrap();
        s.session
            .set_selection(Selection {
                edit_scope: BTreeSet::from([o.id]),
                ..Default::default()
            })
            .unwrap();
        let hits = pick(&s, (100., 0.))
            .into_iter()
            .map(|h| h.0)
            .collect::<BTreeSet<_>>();
        assert!(
            [
                Ref::Anchor(o.id, a),
                Ref::Handle(o.id, a, Side::Incoming),
                Ref::Handle(o.id, a, Side::Outgoing)
            ]
            .iter()
            .all(|r| hits.contains(r))
        );
        assert!(hits.iter().any(|r| matches!(r, Ref::Segment(..))));
        assert_eq!(pick(&s, (100., 0.))[0].0, Ref::Anchor(o.id, a));
    }
    fn mixed_model() -> Model {
        let mut s = model(
            "<path fill='none' d='M60 80C120 80 180 80 240 80'/><path fill='none' d='M300 180L380 180'/><path fill='none' d='M0 120L390 120'/>",
        );
        s.session.set_edit_mode(true).unwrap();
        s.session
            .set_selection(Selection {
                edit_scope: s
                    .session
                    .document()
                    .objects()
                    .iter()
                    .map(|o| o.id)
                    .collect(),
                ..Default::default()
            })
            .unwrap();
        s
    }
    #[test]
    fn direct_mixed_shift_picking_prioritizes_offset_nodes_and_handles_over_curve() {
        let mut s = mixed_model();
        let source = s.session.document().source().to_string();
        let objects = s.session.document().objects();
        let first = objects[0].id;
        let anchor = objects[0].path.as_ref().unwrap().subpaths[0].anchors[0].id;
        let other = objects[1].id;
        let edge = objects[1].path.as_ref().unwrap().subpaths[0].segments[0].id;
        let expected = [
            Ref::Segment(other, edge),
            Ref::Handle(first, anchor, Side::Outgoing),
            Ref::Anchor(first, anchor),
        ];
        for ((x, y), expected) in [
            ((340., 180.), expected[0]),
            ((122., 80.), expected[1]),
            ((62., 80.), expected[2]),
        ] {
            let hits = pick(&s, (x, y));
            assert_eq!(hits[0].0, expected);
            select_picked_reference(&mut s, &hits, (x, y), gdk::ModifierType::SHIFT_MASK).unwrap();
        }
        assert_eq!(s.session.selection().selected, BTreeSet::from(expected));
        assert_eq!(s.session.selection().active, Some(expected[2]));
        assert_eq!(s.session.document().source(), source);
        assert_eq!(s.session.history_len(), 0);
        select_reference(&mut s, expected[2], true).unwrap();
        assert!(!s.session.selection().selected.contains(&expected[2]));
        assert_eq!(s.session.selection().active, Some(expected[2]));
        let hits = pick(&s, (340., 180.));
        let _ = cycle_reference(&mut s, &hits, (340., 180.), gdk::ModifierType::empty());
        let next =
            cycle_reference(&mut s, &hits, (340., 180.), gdk::ModifierType::ALT_MASK).unwrap();
        assert!(matches!(next, Ref::Subpath(..)));
    }
    #[test]
    fn mixed_box_and_family_invert_do_not_add_parent_owners_or_incident_edges() {
        let mut s = mixed_model();
        let objects = s.session.document().objects();
        let cubic = Ref::Segment(
            objects[0].id,
            objects[0].path.as_ref().unwrap().subpaths[0].segments[0].id,
        );
        let cross = Ref::Segment(
            objects[2].id,
            objects[2].path.as_ref().unwrap().subpaths[0].segments[0].id,
        );
        let refs = box_refs(&s, (58., 76.), (250., 185.));
        assert!(refs.contains(&cross));
        assert!(!refs.contains(&cubic));
        assert!(
            refs.iter().any(|r| matches!(r, Ref::Anchor(..)))
                && refs.iter().any(|r| matches!(r, Ref::Handle(..)))
        );
        assert!(
            !refs
                .iter()
                .any(|r| matches!(r, Ref::Object(_) | Ref::Subpath(..)))
        );
        let all = eligible(&s);
        assert!(
            all.iter()
                .all(|r| matches!(r, Ref::Anchor(..) | Ref::Handle(..)))
        );
        let scope = s.session.selection().edit_scope.clone();
        s.session
            .set_selection(Selection {
                selected: all.into_iter().collect(),
                active: None,
                edit_scope: scope.clone(),
            })
            .unwrap();
        assert!(s.session.check_extrude_selected().is_ok());
        s.session
            .set_selection(Selection {
                selected: BTreeSet::from([cross]),
                active: Some(cross),
                edit_scope: scope,
            })
            .unwrap();
        let universe = invert_refs(&s);
        assert_eq!(universe.len(), 3);
        assert!(universe.iter().all(|r| matches!(r, Ref::Segment(..))));
        let allowed = selection_objects(&s);
        s.session
            .apply_selection_command(SelectionCommand::Invert { universe }, &allowed)
            .unwrap();
        assert!(s.session.selection().selected.contains(&cubic));
        assert!(!s.session.selection().selected.contains(&cross));
        assert_eq!(s.session.history_len(), 0);
    }
    #[test]
    fn shift_reclick_toggles_same_node_segment_and_alt_shift_adds_coincident_handles() {
        let mut s = mixed_model();
        for point in [(62., 80.), (340., 180.)] {
            let hits = pick(&s, point);
            s.cycle.clear();
            let first = select_picked_reference(&mut s, &hits, point, gdk::ModifierType::empty())
                .unwrap()
                .unwrap();
            assert!(s.session.selection().selected.contains(&first));
            let again =
                select_picked_reference(&mut s, &hits, point, gdk::ModifierType::SHIFT_MASK)
                    .unwrap()
                    .unwrap();
            assert_eq!(again, first);
            assert!(s.session.selection().selected.is_empty());
            assert_eq!(s.session.selection().active, Some(first));
        }
        let mut s = model("<path fill='none' d='M0 0C30 0 100 0 100 0C100 0 170 0 200 0'/>");
        s.session.set_edit_mode(true).unwrap();
        let id = s.session.document().objects()[0].id;
        s.session
            .set_selection(Selection {
                edit_scope: BTreeSet::from([id]),
                ..Default::default()
            })
            .unwrap();
        let point = (100., 0.);
        let hits = pick(&s, point);
        let node = select_picked_reference(&mut s, &hits, point, gdk::ModifierType::empty())
            .unwrap()
            .unwrap();
        assert!(matches!(node, Ref::Anchor(..)));
        let incoming = select_picked_reference(
            &mut s,
            &hits,
            point,
            gdk::ModifierType::ALT_MASK | gdk::ModifierType::SHIFT_MASK,
        )
        .unwrap()
        .unwrap();
        let outgoing = select_picked_reference(
            &mut s,
            &hits,
            point,
            gdk::ModifierType::ALT_MASK | gdk::ModifierType::SHIFT_MASK,
        )
        .unwrap()
        .unwrap();
        assert!(matches!(incoming, Ref::Handle(_, _, Side::Incoming)));
        assert!(matches!(outgoing, Ref::Handle(_, _, Side::Outgoing)));
        assert_eq!(
            s.session.selection().selected,
            BTreeSet::from([node, incoming, outgoing])
        );
        assert_eq!(s.session.history_len(), 0);
    }
    #[test]
    fn plain_select_then_repress_keeps_node_or_handle_drag_target_on_curve() {
        for point in [(62., 80.), (122., 80.)] {
            let mut s = mixed_model();
            let hits = pick(&s, point);
            let first = select_picked_reference(&mut s, &hits, point, gdk::ModifierType::empty())
                .unwrap()
                .unwrap();
            let second = select_picked_reference(&mut s, &hits, point, gdk::ModifierType::empty())
                .unwrap()
                .unwrap();
            assert_eq!(second, first);
            assert!(!matches!(second, Ref::Segment(..) | Ref::Subpath(..)));
            let id = first.object();
            let before = s
                .session
                .document()
                .object(id)
                .unwrap()
                .path
                .clone()
                .unwrap();
            let anchor = before.subpaths[0].anchors[0].id;
            let end = before.subpaths[0].anchors[1].id;
            s.session.begin_transform().unwrap();
            s.session
                .preview_transform(bezziator_session::Transform::Move { x: 10., y: 5. })
                .unwrap();
            let after = s
                .session
                .document()
                .object(id)
                .unwrap()
                .path
                .as_ref()
                .unwrap();
            assert_eq!(
                after.anchor(end).unwrap().point,
                before.anchor(end).unwrap().point
            );
            if matches!(first, Ref::Anchor(..)) {
                assert_eq!(
                    after.anchor(anchor).unwrap().point,
                    Point::new(70., 85.).unwrap()
                );
            } else {
                assert_eq!(
                    after.anchor(anchor).unwrap().point,
                    before.anchor(anchor).unwrap().point
                );
                assert_eq!(
                    handles::handle(after, anchor, Side::Outgoing).unwrap(),
                    Point::new(130., 85.).unwrap()
                );
            }
        }
        let mut s = model("<path fill='none' d='M0 0C0 0 80 0 100 0'/>");
        s.session.set_edit_mode(true).unwrap();
        let id = s.session.document().objects()[0].id;
        s.session
            .set_selection(Selection {
                edit_scope: BTreeSet::from([id]),
                ..Default::default()
            })
            .unwrap();
        let point = (0., 0.);
        let hits = pick(&s, point);
        select_picked_reference(&mut s, &hits, point, gdk::ModifierType::empty()).unwrap();
        let handle = select_picked_reference(&mut s, &hits, point, gdk::ModifierType::ALT_MASK)
            .unwrap()
            .unwrap();
        assert!(matches!(handle, Ref::Handle(..)));
        assert_eq!(
            select_picked_reference(&mut s, &hits, point, gdk::ModifierType::empty()).unwrap(),
            Some(handle)
        );
    }
    #[test]
    fn edit_invert_respects_explicit_object_family_without_adding_parents_for_leaf_refs() {
        let mut s = mixed_model();
        let first = s.session.document().objects()[0].id;
        let other = s.session.document().objects()[1].id;
        let anchor = Ref::Anchor(
            other,
            s.session.document().objects()[1]
                .path
                .as_ref()
                .unwrap()
                .subpaths[0]
                .anchors[0]
                .id,
        );
        let scope = s.session.selection().edit_scope.clone();
        s.session
            .set_selection(Selection {
                selected: BTreeSet::from([Ref::Object(first)]),
                active: Some(Ref::Object(first)),
                edit_scope: scope.clone(),
            })
            .unwrap();
        let universe = invert_refs(&s);
        assert_eq!(universe.len(), 3);
        assert!(universe.iter().all(|r| matches!(r, Ref::Object(_))));
        let allowed = selection_objects(&s);
        s.session
            .check_selection_command(
                &SelectionCommand::Invert {
                    universe: universe.clone(),
                },
                &allowed,
            )
            .unwrap();
        s.session
            .apply_selection_command(SelectionCommand::Invert { universe }, &allowed)
            .unwrap();
        assert!(!s.session.selection().selected.contains(&Ref::Object(first)));
        assert_eq!(s.session.selection().selected.len(), 2);
        s.session
            .set_selection(Selection {
                selected: BTreeSet::from([Ref::Object(first), anchor]),
                active: Some(anchor),
                edit_scope: scope.clone(),
            })
            .unwrap();
        let universe = invert_refs(&s);
        assert!(
            universe.iter().any(|r| matches!(r, Ref::Object(_)))
                && universe.iter().any(|r| matches!(r, Ref::Anchor(..)))
        );
        s.session
            .apply_selection_command(SelectionCommand::Invert { universe }, &allowed)
            .unwrap();
        assert!(!s.session.selection().selected.contains(&anchor));
        s.session
            .set_selection(Selection {
                selected: BTreeSet::from([anchor]),
                active: Some(anchor),
                edit_scope: scope,
            })
            .unwrap();
        assert!(invert_refs(&s).iter().all(|r| matches!(r, Ref::Anchor(..))));
        assert_eq!(s.session.history_len(), 0);
    }
}
#[cfg(test)]
mod raster_tests {
    use super::*;
    fn pixel(r: &mut Raster, x: usize, y: usize) -> [u8; 4] {
        r.surface.flush();
        let stride = r.surface.stride() as usize;
        let data = r.surface.data().unwrap();
        let a = &data[y * stride + x * 4..][..4];
        if cfg!(target_endian = "little") {
            [a[2], a[1], a[0], a[3]]
        } else {
            [a[1], a[2], a[3], a[0]]
        }
    }
    #[test]
    fn cpu_channels_root_affine_projection_and_resource_denial() {
        let doc=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='40' height='40' viewBox='0 0 20 20' transform='translate(10 0)'><path fill='red' fill-opacity='.5' d='M0 0H5V5H0Z'/></svg>")).unwrap();
        let source = doc.source().to_string();
        let mut raster = Raster::new(&doc).unwrap();
        assert_eq!(pixel(&mut raster, 15, 5), [128, 0, 0, 128]);
        assert_eq!(pixel(&mut raster, 5, 5), [0, 0, 0, 0]);
        assert_eq!(doc.source(), source);
        let doc=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='40' height='40' viewBox='0 0 20 20' transform='rotate(90 20 20)'><path fill='blue' d='M0 0H5V5H0Z'/></svg>")).unwrap();
        let mut raster = Raster::new(&doc).unwrap();
        assert_eq!(pixel(&mut raster, 35, 5), [0, 0, 255, 255]);
        assert_eq!(pixel(&mut raster, 5, 5), [0, 0, 0, 0]);
        let file =
            std::env::temp_dir().join(format!("bezziator-denied-image-{}.png", std::process::id()));
        let mut image = resvg::tiny_skia::Pixmap::new(2, 2).unwrap();
        image.fill(resvg::tiny_skia::Color::from_rgba8(255, 0, 0, 255));
        image.save_png(&file).unwrap();
        let doc=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='10' height='10'><image href='{}' width='10' height='10'/><image href='https://example.invalid/image.png' width='10' height='10'/></svg>",file.display())).unwrap();
        let mut raster = Raster::new(&doc).unwrap();
        assert_eq!(pixel(&mut raster, 5, 5), [0, 0, 0, 0]);
        std::fs::remove_file(file).unwrap();
    }
    /// Real mixed artwork draws both its live text and embedded raster without
    /// changing source. Resource budgets still deny invalid or excessive images.
    #[test]
    fn mixed_live_text_and_embedded_raster_are_visible_and_bounded() {
        let source = include_str!("../../../fixtures/stabilization/mixed-visible.svg");
        let doc = SvgDocument::parse(source).unwrap();
        let mut raster = Raster::new(&doc).unwrap();
        assert_eq!(pixel(&mut raster, 555, 170), [242, 217, 172, 255]);
        let mut painted = 0;
        for y in 55..90 {
            for x in 55..440 {
                if pixel(&mut raster, x, y)[3] != 0 {
                    painted += 1;
                }
            }
        }
        assert!(painted > 500, "installed-font text must actually paint");
        assert_eq!(doc.source(), source);
        assert!(
            bounded_embedded_raster(
                "image/png",
                std::sync::Arc::new(vec![0]),
                &std::sync::atomic::AtomicU64::new(0)
            )
            .is_none()
        );
        let image = resvg::tiny_skia::Pixmap::new(2, 2)
            .unwrap()
            .encode_png()
            .unwrap();
        let image = std::sync::Arc::new(image);
        let budget = std::sync::atomic::AtomicU64::new(16_000_000 - 4);
        assert!(bounded_embedded_raster("image/png", image.clone(), &budget).is_some());
        assert!(bounded_embedded_raster("image/png", image.clone(), &budget).is_none());
        assert!(
            bounded_embedded_raster(
                "image/svg+xml",
                image,
                &std::sync::atomic::AtomicU64::new(0)
            )
            .is_none()
        );
    }
    #[test]
    fn accepted_deep_source_renders_off_small_caller_stack() {
        let mut source = format!("<svg xmlns='{SVG_NS}' width='20' height='20'>");
        for _ in 0..230 {
            source.push_str("<g>");
        }
        source.push_str("<path d='M0 0L10 10'/>");
        for _ in 0..230 {
            source.push_str("</g>");
        }
        source.push_str("</svg>");
        let doc = SvgDocument::parse(source).unwrap();
        assert!(
            std::thread::Builder::new()
                .stack_size(128 * 1024)
                .spawn(move || Raster::new(&doc).is_ok())
                .unwrap()
                .join()
                .unwrap()
        );
    }
}
#[cfg(test)]
mod clip_tests {
    use super::*;
    #[test]
    fn transformed_viewport_edge_cases_are_reported_and_unpickable() {
        for overflow in ["hidden", "visible"] {
            let mut s=new_model(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='100' height='100' viewBox='0 0 50 50' transform='translate(10 0)' overflow='{overflow}'><path fill='red' d='M-10 0H10V10H-10Z'/></svg>")).unwrap(),None);
            let source = s.session.document().source().to_string();
            let raster = Raster::new(s.session.document()).unwrap();
            assert!(
                raster
                    .limited
                    .contains(&s.session.document().objects()[0].id)
            );
            s.cache = Some(raster);
            assert!(eligible(&s).is_empty());
            assert_eq!(s.session.document().source(), source);
        }
    }
}
#[cfg(test)]
mod radius_tests {
    use super::*;
    #[test]
    fn radius_guide_uses_complete_document_to_screen_affine() {
        let mut s=new_model(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='400' height='300' viewBox='0 0 200 100' preserveAspectRatio='none'><path d='M50 30L60 30'/></svg>")).unwrap(),None);
        s.view.pan = (0., 0.);
        s.view.zoom = 1.;
        s.view.initialized = true;
        s.view.autofit = false;
        let o = s.session.document().objects()[0].clone();
        let a = o.path.as_ref().unwrap().subpaths[0].anchors[0].id;
        s.session
            .set_selection(Selection {
                selected: BTreeSet::from([Ref::Anchor(o.id, a)]),
                active: Some(Ref::Anchor(o.id, a)),
                edit_scope: BTreeSet::from([o.id]),
            })
            .unwrap();
        s.session.begin_transform().unwrap();
        s.proportional = true;
        s.radius = 10.;
        s.modal = Some(Modal {
            move_basis: None,
            kind: Kind::Move,
            handle_constraint: HandleMoveConstraint::Free,
            anchor_constraint: AnchorMoveConstraint::Free,
            start: (100., 90.),
            numeric: NumericFields::default(),
            axis: None,
            drag: false,
            invalid: false,
            last: (100., 90.),
            rebase_pointer: false,
            raw: (0., 0.),
            angle: 0.,
            factor: 1.,
        });
        let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 400, 300).unwrap();
        let cr = cairo::Context::new(&surface).unwrap();
        draw(&mut s, &cr, 400, 300).unwrap();
        drop(cr);
        surface.flush();
        let stride = surface.stride() as usize;
        let data = surface.data().unwrap();
        assert_ne!(&data[120 * stride + 100 * 4..][..4], &[255, 255, 255, 255]);
    }
}
#[cfg(test)]
mod report_observation_tests {
    use super::*;
    fn model(attrs: &str) -> Model {
        new_model(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='100' height='100' {attrs}><path d='M0 0 L20 0'/></svg>")).unwrap(),None)
    }
    #[test]
    fn render_attempt_persists_through_ui_refresh_and_changes_on_undo_return() {
        let mut s = model("");
        ensure_preview(&mut s).unwrap();
        let first = s.preview_attempt.as_ref().unwrap().token.clone();
        s.generation += 100;
        ensure_preview(&mut s).unwrap();
        assert_eq!(s.preview_attempt.as_ref().unwrap().token, first);
        s.cache = None;
        ensure_preview(&mut s).unwrap();
        assert!(s.render_generation > first.generation);
        let id = s.session.document().objects()[0].id;
        s.session
            .set_selection(Selection {
                selected: BTreeSet::from([Ref::Object(id)]),
                ..Default::default()
            })
            .unwrap();
        s.session.begin_transform().unwrap();
        s.session
            .preview_transform(bezziator_session::Transform::Move { x: 1., y: 0. })
            .unwrap();
        ensure_preview(&mut s).unwrap();
        let preview = s.render_generation;
        s.session.cancel();
        ensure_preview(&mut s).unwrap();
        let now = s.preview_attempt.as_ref().unwrap().token.clone();
        assert_eq!(now.source_sha256, first.source_sha256);
        assert!(now.generation > preview && preview > first.generation);
    }
    #[test]
    fn real_renderer_precision_and_root_clip_observations_are_typed() {
        let mut s = model("transform='scale(1e100)'");
        assert!(ensure_preview(&mut s).is_err());
        assert!(matches!(
            s.preview_attempt.as_ref().unwrap().observations[0].issue,
            PreviewIssue::PrecisionFailure(_)
        ));
        let attempt = s.render_generation;
        assert!(ensure_preview(&mut s).is_err());
        assert_eq!(s.render_generation, attempt);
        let mut s = model("transform='translate(10 5)'");
        ensure_preview(&mut s).unwrap();
        assert!(
            s.preview_attempt
                .as_ref()
                .unwrap()
                .observations
                .iter()
                .any(|o| matches!(o.issue, PreviewIssue::RootClip))
        );
    }
    #[test]
    fn actual_downsample_and_rounded_pixel_budget_failures_are_typed() {
        let source = |h| format!("<svg xmlns='{SVG_NS}' width='5000' height='{h}'/>");
        let mut s = new_model(SvgDocument::parse(source(5000)).unwrap(), None);
        ensure_preview(&mut s).unwrap();
        assert!(
            s.preview_attempt
                .as_ref()
                .unwrap()
                .observations
                .iter()
                .any(|o| matches!(o.issue,PreviewIssue::Downsample{scale}if scale<1.))
        );
        let mut s = new_model(SvgDocument::parse(source(5001)).unwrap(), None);
        assert!(ensure_preview(&mut s).is_err());
        assert!(matches!(
            s.preview_attempt.as_ref().unwrap().observations[0].issue,
            PreviewIssue::PixelBudget(_)
        ));
    }
}

#[cfg(test)]
mod reshape_tests {
    use super::*;
    #[test]
    fn screen_parameter_is_captured_and_numeric_reshape_has_its_own_readout() {
        let doc=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='400' height='200' viewBox='0 0 400 200'><g transform='matrix(-1 .2 .3 1 180 20)'><path d='M0 0C20 60 80 -20 100 0'/></g></svg>")).unwrap();
        let mut s = new_model(doc, None);
        s.session.set_edit_mode(true).unwrap();
        s.view.zoom = 2.;
        s.view.pan = (30., 20.);
        s.view.autofit = false;
        s.view.initialized = true;
        let o = &s.session.document().objects()[0];
        let r = Ref::Segment(o.id, o.path.as_ref().unwrap().subpaths[0].segments[0].id);
        s.session
            .set_selection(Selection {
                selected: BTreeSet::from([r]),
                active: Some(r),
                edit_scope: BTreeSet::from([o.id]),
            })
            .unwrap();
        let curve = &curves(&s, r)[0];
        let screen = curve
            .transformed(screen_map(&s).unwrap())
            .unwrap()
            .at(0.25)
            .unwrap();
        let t = segment_parameter(&s, r, (screen.x, screen.y)).unwrap();
        assert!((t - 0.25).abs() < 0.001);
        let grabbed = curve.at(t).unwrap();
        s.session.begin_segment_reshape(r, t).unwrap();
        let mut numeric = NumericFields::default();
        for c in "20".chars() {
            numeric.push(c)
        }
        s.modal = Some(Modal {
            move_basis: None,
            kind: Kind::Reshape,
            start: (screen.x, screen.y),
            last: (screen.x, screen.y),
            rebase_pointer: false,
            numeric,
            handle_constraint: HandleMoveConstraint::Free,
            anchor_constraint: AnchorMoveConstraint::Free,
            axis: Some('X'),
            drag: true,
            invalid: false,
            raw: (0., 0.),
            angle: 0.,
            factor: 1.,
        });
        s.proportional = true;
        s.snap = true;
        s.pivot = 2;
        update_modal(&mut s, (screen.x, screen.y), gdk::ModifierType::empty());
        assert!(!s.modal.as_ref().unwrap().invalid);
        let point = curves(&s, r)[0].at(t).unwrap();
        assert!((point.x - grabbed.x - 20.).abs() < 1e-10);
        assert!((point.y - grabbed.y).abs() < 1e-10);
        assert!(s.status.contains("fixed endpoints"));
        assert!(!s.status.contains("pivot"));
        assert!(!s.status.contains("snap"));
        assert!(
            handle_move_key(
                gdk::Key::g,
                gdk::ModifierType::empty(),
                Kind::Reshape,
                HandleMoveConstraint::Free
            )
            .is_none()
        );
        s.session.cancel();
    }
}

#[cfg(test)]
mod settings_rebase_tests {
    use super::*;
    #[test]
    fn first_canvas_motion_sets_origin_then_next_motion_moves_and_numeric_survives() {
        let mut s = new_model(
            SvgDocument::parse(format!(
                "<svg xmlns='{SVG_NS}' width='400' height='200'><path d='M0 0L50 0L100 0'/></svg>"
            ))
            .unwrap(),
            None,
        );
        s.view.zoom = 1.;
        s.view.pan = (0., 0.);
        s.view.autofit = false;
        s.view.initialized = true;
        s.session.set_edit_mode(true).unwrap();
        let o = &s.session.document().objects()[0];
        let r = Ref::Anchor(o.id, o.path.as_ref().unwrap().subpaths[0].anchors[1].id);
        s.session
            .set_selection(Selection {
                selected: BTreeSet::from([r]),
                active: Some(r),
                edit_scope: BTreeSet::from([o.id]),
            })
            .unwrap();
        let before = s.session.document().clone();
        s.session.begin_transform().unwrap();
        s.modal = Some(Modal {
            move_basis: None,
            kind: Kind::Move,
            start: (10., 10.),
            last: (10., 10.),
            numeric: NumericFields::default(),
            handle_constraint: HandleMoveConstraint::Free,
            anchor_constraint: AnchorMoveConstraint::CurveSlide,
            axis: None,
            drag: false,
            invalid: false,
            rebase_pointer: true,
            raw: (0., 0.),
            angle: 0.,
            factor: 1.,
        });
        assert!(s.modal.as_mut().unwrap().rebase_pointer((300., 150.)));
        update_modal(&mut s, (300., 150.), gdk::ModifierType::empty());
        assert_eq!(s.session.document(), &before);
        assert_eq!(s.modal.as_ref().unwrap().raw, (0., 0.));
        assert!(!s.modal.as_mut().unwrap().rebase_pointer((310., 150.)));
        update_modal(&mut s, (310., 150.), gdk::ModifierType::empty());
        assert_eq!(s.modal.as_ref().unwrap().raw, (10., 0.));
        let Ref::Anchor(id, a) = r else { panic!() };
        assert_eq!(
            s.session
                .document()
                .object(id)
                .unwrap()
                .path
                .as_ref()
                .unwrap()
                .anchor(a)
                .unwrap()
                .point
                .x,
            60.
        );
        let m = s.modal.as_mut().unwrap();
        m.numeric.push('2');
        m.numeric.push('0');
        m.rebase_pointer = true;
        assert!(m.rebase_pointer((80., 40.)));
        assert_eq!(m.numeric.current(), "20");
        update_modal(&mut s, (80., 40.), gdk::ModifierType::empty());
        assert_eq!(
            s.session
                .document()
                .object(id)
                .unwrap()
                .path
                .as_ref()
                .unwrap()
                .anchor(a)
                .unwrap()
                .point
                .x,
            70.
        );
        s.session.cancel();
        assert_eq!(s.session.document(), &before);
    }
}

#[cfg(test)]
mod selection_route_tests {
    use super::*;
    #[test]
    fn ctrl_route_chooses_anchor_before_collapsed_handle_cycle() {
        let mut s=new_model(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='100' height='100'><path d='M20 20C20 20 60 20 80 20'/></svg>")).unwrap(),None);
        s.session.set_edit_mode(true).unwrap();
        s.view.zoom = 1.;
        s.view.pan = (0., 0.);
        s.view.initialized = true;
        s.view.autofit = false;
        let o = &s.session.document().objects()[0];
        let a = Ref::Anchor(o.id, o.path.as_ref().unwrap().subpaths[0].anchors[0].id);
        let Ref::Anchor(id, node) = a else { panic!() };
        let h = Ref::Handle(id, node, Side::Outgoing);
        s.session
            .set_selection(Selection {
                selected: BTreeSet::from([a]),
                active: Some(a),
                edit_scope: BTreeSet::from([id]),
            })
            .unwrap();
        s.cycle = vec![h, a];
        s.cycle_index = 0;
        let hits = pick(&s, (20., 20.));
        assert!(hits.iter().any(|(r, _)| *r == h));
        assert_eq!(
            ctrl_route_target(true, gdk::ModifierType::CONTROL_MASK, &hits),
            Some(a)
        );
        assert_eq!(s.cycle[s.cycle_index], h);
        assert_eq!(
            ctrl_route_target(true, gdk::ModifierType::empty(), &hits),
            None
        );
        assert_eq!(
            ctrl_route_target(false, gdk::ModifierType::CONTROL_MASK, &hits),
            None
        );
        assert_eq!(
            canvas_command_before_numeric(gdk::Key::l, gdk::ModifierType::empty()),
            Some("linked")
        );
        assert_eq!(
            canvas_command_before_numeric(gdk::Key::L, gdk::ModifierType::SHIFT_MASK),
            Some("deselect-linked")
        );
        assert_eq!(
            canvas_command_before_numeric(gdk::Key::l, gdk::ModifierType::CONTROL_MASK),
            None
        );
    }
}

#[cfg(test)]
mod visibility_tests {
    use super::*;
    fn pixel(r: &mut Raster, x: usize, y: usize) -> [u8; 4] {
        r.surface.flush();
        let stride = r.surface.stride() as usize;
        let data = r.surface.data().unwrap();
        let p = &data[y * stride + x * 4..][..4];
        if cfg!(target_endian = "little") {
            [p[2], p[1], p[0], p[3]]
        } else {
            [p[1], p[2], p[3], p[0]]
        }
    }
    #[test]
    fn object_hiding_suppresses_pixels_without_source_change_and_control_hide_keeps_art() {
        let doc=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='100' height='100' transform='translate(3 4)'><style>path{{display:block!important}}</style><path fill='red' style='display:inline!important' d='M20 20H30V30H20Z'/><path fill='blue' d='M60 20H70V30H60Z'/></svg>")).unwrap();
        let mut s = new_model(doc, None);
        let before = s.session.document().clone();
        ensure_preview(&mut s).unwrap();
        assert_eq!(pixel(s.cache.as_mut().unwrap(), 25, 26), [255, 0, 0, 255]);
        let id = s.session.document().objects()[0].id;
        let all = s
            .session
            .document()
            .objects()
            .iter()
            .map(|o| o.id)
            .collect();
        s.session
            .set_selection(Selection {
                selected: BTreeSet::from([Ref::Object(id)]),
                active: Some(Ref::Object(id)),
                ..Default::default()
            })
            .unwrap();
        s.session
            .apply_visibility(VisibilityCommand::HideSelected, &all)
            .unwrap();
        ensure_preview(&mut s).unwrap();
        assert_eq!(pixel(s.cache.as_mut().unwrap(), 25, 26), [0, 0, 0, 0]);
        assert_eq!(pixel(s.cache.as_mut().unwrap(), 65, 26), [0, 0, 255, 255]);
        assert!(!selection_objects(&s).contains(&id));
        s.session
            .apply_visibility(VisibilityCommand::Reveal, &all)
            .unwrap();
        ensure_preview(&mut s).unwrap();
        assert_eq!(pixel(s.cache.as_mut().unwrap(), 25, 26), [255, 0, 0, 255]);
        assert_eq!(s.session.document(), &before);
        assert_eq!(s.session.history_len(), 0);
        let doc=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='100' height='100'><path fill='none' stroke='red' d='M20 20C30 10 60 10 80 20'/></svg>")).unwrap();
        let mut s = new_model(doc, None);
        s.session.set_edit_mode(true).unwrap();
        let o = &s.session.document().objects()[0];
        let id = o.id;
        let a = o.path.as_ref().unwrap().subpaths[0].anchors[0].id;
        s.session
            .set_selection(Selection {
                selected: BTreeSet::from([Ref::Anchor(id, a)]),
                active: Some(Ref::Anchor(id, a)),
                edit_scope: BTreeSet::from([id]),
            })
            .unwrap();
        ensure_preview(&mut s).unwrap();
        let generation = s.render_generation;
        s.session
            .apply_visibility(VisibilityCommand::HideSelected, &BTreeSet::from([id]))
            .unwrap();
        ensure_preview(&mut s).unwrap();
        assert_eq!(s.render_generation, generation);
        assert!(!eligible(&s).contains(&Ref::Anchor(id, a)));
        assert!(!eligible(&s).contains(&Ref::Handle(id, a, Side::Outgoing)));
        assert!(s.session.preview_hidden_objects().is_empty());
    }
    #[test]
    fn frame_uses_resized_allocation_returns_view_and_resets_on_replacement() {
        let mut s=new_model(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='300' height='200'><g transform='matrix(1.5 .2 -.3 1.8 20 10)'><path d='M20 30C30 70 60 80 80 40'/></g></svg>")).unwrap(),None);
        s.session.set_edit_mode(true).unwrap();
        let o = &s.session.document().objects()[0];
        let id = o.id;
        let a = o.path.as_ref().unwrap().subpaths[0].anchors[0].id;
        let r = Ref::Segment(id, o.path.as_ref().unwrap().subpaths[0].segments[0].id);
        s.session
            .set_selection(Selection {
                selected: BTreeSet::from([r]),
                active: Some(r),
                edit_scope: BTreeSet::from([id]),
            })
            .unwrap();
        s.view.zoom = 2.3;
        s.view.pan = (15., 25.);
        s.view.autofit = false;
        s.view.initialized = true;
        s.view.last_size = (400, 300);
        let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 800, 600).unwrap();
        let cr = cairo::Context::new(&surface).unwrap();
        draw(&mut s, &cr, 800, 600).unwrap();
        assert_eq!(s.view.last_size, (800, 600));
        let old = s.view.clone();
        let center = curves(&s, r)[0]
            .transformed(s.session.document().document_to_viewport().unwrap())
            .unwrap()
            .bounds()
            .unwrap()
            .center()
            .unwrap();
        frame_or_return(&mut s, 800, 600).unwrap();
        assert!((s.view.pan.0 + center.x * s.view.zoom - 400.).abs() < 1e-9);
        assert!((s.view.pan.1 + center.y * s.view.zoom - 300.).abs() < 1e-9);
        frame_or_return(&mut s, 800, 600).unwrap();
        assert_eq!(s.view.zoom, old.zoom);
        assert_eq!(s.view.pan, old.pan);
        assert_eq!(s.view.autofit, old.autofit);
        assert_eq!(s.view.last_size, old.last_size);
        s.session
            .set_selection(Selection {
                selected: BTreeSet::from([Ref::Anchor(id, a)]),
                active: Some(Ref::Anchor(id, a)),
                edit_scope: BTreeSet::from([id]),
            })
            .unwrap();
        frame_or_return(&mut s, 800, 600).unwrap();
        assert_eq!(s.view.zoom, old.zoom);
        s.session.begin_transform().unwrap();
        s.session
            .preview_transform(bezziator_session::Transform::Move { x: 1., y: 0. })
            .unwrap();
        s.session.confirm().unwrap();
        reconcile_frame(&mut s);
        assert!(s.frame_return.is_none());
        let document = s.session.document().clone();
        s.session = Session::new(document.clone());
        s.frame_return = Some((s.session.revision(), old));
        s.session = Session::new(document);
        reset_document_view(&mut s);
        assert!(s.frame_return.is_none());
        assert!(s.session.hidden_refs().is_empty());
        assert!(s.session.focus_refs().is_none());
        assert_eq!(s.view.pan, Viewport::default().pan);
        assert!(frame_selection(&mut s, 800, 600).is_err());
    }
    #[test]
    fn visibility_keys_preserve_control_text_and_modal_decimal() {
        let none = gdk::ModifierType::empty();
        assert_eq!(
            visibility_key(gdk::Key::h, none, false),
            Some("hide-selected")
        );
        assert_eq!(
            visibility_key(gdk::Key::H, gdk::ModifierType::SHIFT_MASK, false),
            Some("hide-unselected")
        );
        assert_eq!(
            visibility_key(gdk::Key::h, gdk::ModifierType::ALT_MASK, false),
            Some("reveal")
        );
        assert_eq!(
            visibility_key(gdk::Key::h, gdk::ModifierType::CONTROL_MASK, false),
            None
        );
        assert_eq!(
            visibility_key(gdk::Key::slash, none, false),
            Some("focus-selection")
        );
        assert_eq!(
            visibility_key(gdk::Key::KP_Decimal, none, false),
            Some("frame-selection")
        );
        assert_eq!(visibility_key(gdk::Key::KP_Decimal, none, true), None);
        assert_eq!(visibility_key(gdk::Key::period, none, false), None);
    }
    #[test]
    fn only_validated_owned_reference_renders_behind_paths_above_background() {
        let doc=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='100' height='100'><rect width='100' height='100' fill='white'/><path d='M40 40H60V60H40Z' fill='blue'/></svg>")).unwrap();
        let mut session = Session::new(doc);
        session
            .replace_reference(
                include_bytes!("../../../fixtures/reference/tiny.png").to_vec(),
                Point::new(50., 50.).unwrap(),
                (80., 80.),
            )
            .unwrap();
        let mut r = Raster::new(session.document()).unwrap();
        assert_eq!(pixel(&mut r, 20, 20), [255, 102, 102, 255]);
        assert_eq!(pixel(&mut r, 50, 50), [0, 0, 255, 255]);
        assert_eq!(pixel(&mut r, 2, 2), [255, 255, 255, 255]);
        let mut pose = session.document().reference_image().unwrap().unwrap().pose;
        pose.visible = false;
        session.set_reference_pose(pose).unwrap();
        let mut r = Raster::new(session.document()).unwrap();
        assert_eq!(pixel(&mut r, 20, 20), [255, 255, 255, 255]);
    }
    #[test]
    fn imported_groups_match_source_pixels_and_isolate_destination_presentation() {
        let source=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='200' height='160' viewBox='10 20 100 80' transform='translate(3 4)'><defs><linearGradient id='g'><stop offset='0' stop-color='red'/><stop offset='1' stop-color='blue'/></linearGradient><linearGradient id='paint' href='#g'/></defs><g transform='translate(2 3)'><path fill-rule='evenodd' d='M20 30H45V60H20Z M25 35V55H40V35Z'/><path fill='url(#paint)' stroke='black' stroke-width='1' d='M55 40C60 25 75 25 85 40L80 65H55Z'/></g></svg>")).unwrap();
        let target=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='200' height='160' fill='none' stroke='purple' stroke-width='12' color='green' fill-opacity='.2' shape-rendering='crispEdges' color-interpolation='linearRGB' marker-end='url(#marker)'><defs><marker id='marker' markerWidth='10' markerHeight='10'><path fill='lime' marker-end='none' d='M0 0L10 5L0 10Z'/></marker></defs></svg>")).unwrap();
        let imported = target
            .import_svg(&source, target.import_placement(&source).unwrap())
            .unwrap();
        let mut a = Raster::new(&source).unwrap();
        let mut b = Raster::new(&imported.document).unwrap();
        let mut colored = 0;
        for y in (3..157).step_by(4) {
            for x in (3..197).step_by(4) {
                let pa = pixel(&mut a, x, y);
                let pb = pixel(&mut b, x, y);
                assert_eq!(pb, pa, "pixel {x},{y}");
                if pa[3] != 0 {
                    colored += 1;
                }
            }
        }
        assert!(colored > 100);
    }
}
