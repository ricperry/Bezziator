// SPDX-License-Identifier: GPL-3.0-or-later
//! A single explicit embedded tracing resource. Unmarked images remain opaque source.
use crate::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use std::{io::Cursor, sync::Arc};
pub const REFERENCE_PNG_LIMIT: usize = 8 * 1024 * 1024;
pub const REFERENCE_PIXEL_LIMIT: u64 = 16_000_000;
pub const REFERENCE_DIMENSION_LIMIT: u32 = 16384;
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReferencePose {
    pub cx: f64,
    pub cy: f64,
    pub scale: f64,
    pub degrees: f64,
    pub opacity: f64,
    pub visible: bool,
    pub locked: bool,
}
impl ReferencePose {
    pub fn validate(self) -> Result<()> {
        finite(&[self.cx, self.cy, self.scale, self.degrees, self.opacity])?;
        if self.scale < 0.01 || self.scale > 10000. || !(0. ..=1.).contains(&self.opacity) {
            return Err(Error(
                "Reference scale must be .01–10000 and opacity 0–1".into(),
            ));
        }
        Ok(())
    }
    pub fn matrix(self) -> Result<Affine<Local, Document>> {
        self.validate()?;
        let (s, c) = self.degrees.to_radians().sin_cos();
        Affine::new([
            self.scale * c,
            self.scale * s,
            -self.scale * s,
            self.scale * c,
            self.cx,
            self.cy,
        ])
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct ReferenceImage {
    pub png: Arc<Vec<u8>>,
    pub width: u32,
    pub height: u32,
    pub pose: ReferencePose,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    v: u8,
    width: u32,
    height: u32,
    pose: ReferencePose,
}
#[derive(Clone, Debug, PartialEq)]
pub(super) enum ReferenceState {
    Absent,
    Ready {
        image: ReferenceImage,
        node: usize,
        encoded: Arc<String>,
    },
    Invalid(String),
}
pub fn validate_reference_png(bytes: &[u8]) -> Result<(u32, u32)> {
    if bytes.len() > REFERENCE_PNG_LIMIT {
        return Err(Error("Reference PNG exceeds 8 MiB".into()));
    }
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_limits(png::Limits {
        bytes: 72 * 1024 * 1024,
    });
    let mut reader = decoder
        .read_info()
        .map_err(|e| Error(format!("Reference PNG: {e}")))?;
    let info = reader.info();
    let (w, h) = (info.width, info.height);
    if w == 0
        || h == 0
        || w > REFERENCE_DIMENSION_LIMIT
        || h > REFERENCE_DIMENSION_LIMIT
        || u64::from(w) * u64::from(h) > REFERENCE_PIXEL_LIMIT
        || info.animation_control.is_some()
        || info.bit_depth != png::BitDepth::Eight
        || !matches!(info.color_type, png::ColorType::Rgb | png::ColorType::Rgba)
    {
        return Err(Error(
            "Reference requires a still RGB/RGBA 8-bit PNG, at most 16 megapixels / 16384 per side"
                .into(),
        ));
    }
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| Error("Reference pixel size overflow".into()))?;
    if size > 64_000_000 {
        return Err(Error("Reference decoded size exceeded".into()));
    }
    let mut data = vec![0; size];
    reader
        .next_frame(&mut data)
        .map_err(|e| Error(format!("Reference PNG decode: {e}")))?;
    reader
        .finish()
        .map_err(|e| Error(format!("Reference PNG end: {e}")))?;
    Ok((w, h))
}
fn number(n: Node<'_, '_>, name: &str) -> Result<f64> {
    attr(n, name)
        .ok_or_else(|| Error(format!("Reference missing {name}")))?
        .parse::<f64>()
        .map_err(|_| Error(format!("Invalid reference {name}")))
}
fn read_owned(
    parsed: &roxmltree::Document<'_>,
    previous: Option<&SvgDocument>,
) -> Result<Option<(ReferenceImage, usize, Arc<String>)>> {
    let marked = parsed
        .descendants()
        .filter(|n| n.attribute((metadata::NS, "reference")).is_some())
        .collect::<Vec<_>>();
    if marked.is_empty() {
        return Ok(None);
    }
    if marked.len() != 1 {
        return Err(Error(
            "Multiple owned tracing references; no reference changes allowed".into(),
        ));
    }
    let n = marked[0];
    if !n.has_tag_name((SVG_NS, "image"))
        || n.parent_element() != Some(parsed.root_element())
        || n.children()
            .any(|c| c.is_element() || c.is_text() && !c.text().unwrap_or("").trim().is_empty())
    {
        return Err(Error(
            "Owned reference must be a single direct-root SVG image without child payload".into(),
        ));
    }
    for a in n.attributes() {
        if !(a.namespace() == Some(metadata::NS) && a.name() == "reference"
            || a.namespace().is_none()
                && [
                    "x",
                    "y",
                    "width",
                    "height",
                    "href",
                    "transform",
                    "opacity",
                    "display",
                    "preserveAspectRatio",
                ]
                .contains(&a.name()))
        {
            return Err(Error(
                "Owned reference contains unsupported attributes".into(),
            ));
        }
    }
    let state: State = serde_json::from_str(n.attribute((metadata::NS, "reference")).unwrap())
        .map_err(|e| Error(format!("Invalid owned reference state: {e}")))?;
    if state.v != 1 {
        return Err(Error("Unsupported reference version".into()));
    }
    state.pose.validate()?;
    let b64 = attr(n, "href")
        .and_then(|v| v.strip_prefix("data:image/png;base64,"))
        .ok_or_else(|| Error("Owned reference requires embedded PNG".into()))?;
    if b64.len() > REFERENCE_PNG_LIMIT.div_ceil(3) * 4 {
        return Err(Error("Reference encoded size exceeded".into()));
    }
    let reuse = previous
        .and_then(|d| {
            if let ReferenceState::Ready { image, encoded, .. } = &d.reference {
                Some((image, encoded))
            } else {
                None
            }
        })
        .filter(|(image, encoded)| {
            encoded.as_str() == b64 && image.width == state.width && image.height == state.height
        });
    let (bytes, encoded, w, h) = if let Some((image, encoded)) = reuse {
        (
            image.png.clone(),
            encoded.clone(),
            image.width,
            image.height,
        )
    } else {
        let bytes = STANDARD
            .decode(b64)
            .map_err(|_| Error("Invalid reference base64".into()))?;
        if STANDARD.encode(&bytes) != b64 {
            return Err(Error("Noncanonical reference base64".into()));
        }
        let (w, h) = validate_reference_png(&bytes)?;
        (Arc::new(bytes), Arc::new(b64.to_string()), w, h)
    };
    if state.width != w
        || state.height != h
        || number(n, "width")? != f64::from(w)
        || number(n, "height")? != f64::from(h)
        || number(n, "x")? != -f64::from(w) / 2.
        || number(n, "y")? != -f64::from(h) / 2.
        || number(n, "opacity")? != state.pose.opacity
        || attr(n, "display") != Some(if state.pose.visible { "inline" } else { "none" })
        || attr(n, "preserveAspectRatio") != Some("none")
        || matrix(attr(n, "transform"))?.values() != state.pose.matrix()?.values()
    {
        return Err(Error("Owned reference geometry/state disagree".into()));
    }
    let node = parsed
        .descendants()
        .filter(Node::is_element)
        .position(|p| p == n)
        .unwrap();
    Ok(Some((
        ReferenceImage {
            png: bytes,
            width: w,
            height: h,
            pose: state.pose,
        },
        node,
        encoded,
    )))
}
pub(super) fn read(
    parsed: &roxmltree::Document<'_>,
    previous: Option<&SvgDocument>,
) -> ReferenceState {
    match read_owned(parsed, previous) {
        Ok(None) => ReferenceState::Absent,
        Ok(Some((image, node, encoded))) => ReferenceState::Ready {
            image,
            node,
            encoded,
        },
        Err(e) => ReferenceState::Invalid(e.to_string()),
    }
}
impl SvgDocument {
    /// Initial root-user-space center and 80%-page fitting rectangle, preserving aspect ratio.
    pub fn reference_initial_placement(&self) -> Result<(Point<Document>, (f64, f64))> {
        let root = &self.nodes[0];
        let get = |name: &str| {
            root.attributes
                .iter()
                .find(|a| a.namespace.is_none() && a.name == name)
                .map(|a| a.value.as_str())
        };
        let (w, h) = if let Some(raw) = get("viewBox") {
            let v = raw
                .parse::<svgtypes::ViewBox>()
                .map_err(|_| Error("Reference needs a resolved viewBox".into()))?;
            (v.w, v.h)
        } else {
            (length(get("width"), 300.)?, length(get("height"), 150.)?)
        };
        if w <= 0. || h <= 0. {
            return Err(Error("Reference needs a positive page size".into()));
        }
        Ok((self.document_center()?, (w * 0.8, h * 0.8)))
    }
    pub fn reference_image(&self) -> Result<Option<&ReferenceImage>> {
        match &self.reference {
            ReferenceState::Absent => Ok(None),
            ReferenceState::Ready { image, .. } => Ok(Some(image)),
            ReferenceState::Invalid(e) => Err(Error(e.clone())),
        }
    }
    pub fn reference_node(&self) -> Option<usize> {
        if let ReferenceState::Ready { node, .. } = self.reference {
            Some(node)
        } else {
            None
        }
    }
    /// Replaces only the validated owned element. None removes it; unmarked images are untouched.
    pub fn set_reference_image(&self, image: Option<&ReferenceImage>) -> Result<Self> {
        let old = self.reference_image()?;
        if old == image {
            return Ok(self.clone());
        }
        let element = if let Some(r) = image {
            r.pose.validate()?;
            let (w, h) = if let Some(old) = old.filter(|old| Arc::ptr_eq(&old.png, &r.png)) {
                (old.width, old.height)
            } else {
                validate_reference_png(&r.png)?
            };
            if (w, h) != (r.width, r.height) {
                return Err(Error("Reference dimensions disagree".into()));
            }
            let state = State {
                v: 1,
                width: w,
                height: h,
                pose: r.pose,
            };
            let m = r.pose.matrix()?.values();
            format!(
                "<image xmlns=\"{SVG_NS}\" xmlns:bzref=\"{}\" bzref:reference=\"{}\" x=\"{}\" y=\"{}\" width=\"{w}\" height=\"{h}\" preserveAspectRatio=\"none\" transform=\"matrix({} {} {} {} {} {})\" opacity=\"{}\" display=\"{}\" href=\"data:image/png;base64,{}\"/>",
                metadata::NS,
                xml_escape(&serde_json::to_string(&state).map_err(|e| Error(e.to_string()))?),
                -f64::from(w) / 2.,
                -f64::from(h) / 2.,
                m[0],
                m[1],
                m[2],
                m[3],
                m[4],
                m[5],
                r.pose.opacity,
                if r.pose.visible { "inline" } else { "none" },
                if let ReferenceState::Ready { image, encoded, .. } = &self.reference {
                    if Arc::ptr_eq(&image.png, &r.png) {
                        encoded.as_str().to_owned()
                    } else {
                        STANDARD.encode(&*r.png)
                    }
                } else {
                    STANDARD.encode(&*r.png)
                }
            )
        } else {
            String::new()
        };
        let next = if let Some(index) = self.reference_node() {
            self.patch(vec![(self.nodes[index].range.clone(), element)])?
        } else if image.is_none() {
            return Ok(self.clone());
        } else {
            let root = &self.nodes[0];
            if self.source[root.range.clone()].ends_with("/>") {
                self.insert_root_child(element)?
            } else {
                let first = self
                    .objects
                    .iter()
                    .filter_map(|o| {
                        let mut i = o.node;
                        while self.nodes[i].parent != Some(0) {
                            i = self.nodes[i].parent?;
                        }
                        Some(self.nodes[i].range.start)
                    })
                    .min();
                if let Some(at) = first {
                    self.patch(vec![(at..at, element)])?
                } else {
                    self.insert_root_child(element)?
                }
            }
        };
        if next.reference_image()? != image
            || self.objects.iter().zip(&next.objects).any(|(a, b)| {
                a.id != b.id || a.path != b.path || a.local_to_document != b.local_to_document
            })
            || self.objects.len() != next.objects.len()
        {
            return Err(Error(
                "Reference edit changed path geometry or state".into(),
            ));
        }
        Ok(next)
    }
}
