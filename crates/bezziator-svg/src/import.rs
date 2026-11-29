// SPDX-License-Identifier: GPL-3.0-or-later
//! Bounded complete-subtree SVG composition; never an Open replacement or d-only import.
use crate::*;
use bezziator_core::{curves::Curve, topology::duplicate_parts};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Debug)]
pub struct ImportedSvg {
    pub document: SvgDocument,
    pub objects: Vec<ObjectId>,
}
const PROPERTIES: &[&str] = &[
    "fill",
    "stroke",
    "color",
    "fill-rule",
    "fill-opacity",
    "stroke-opacity",
    "stroke-width",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-miterlimit",
    "stroke-dasharray",
    "stroke-dashoffset",
    "opacity",
    "display",
    "visibility",
    "paint-order",
    "vector-effect",
    "stop-color",
    "stop-opacity",
    "shape-rendering",
    "color-interpolation",
];
const DEFAULTS: &str = "fill=\"black\" stroke=\"none\" color=\"black\" fill-rule=\"nonzero\" fill-opacity=\"1\" stroke-opacity=\"1\" stroke-width=\"1\" stroke-linecap=\"butt\" stroke-linejoin=\"miter\" stroke-miterlimit=\"4\" stroke-dasharray=\"none\" stroke-dashoffset=\"0\" visibility=\"visible\" display=\"inline\" paint-order=\"normal\" vector-effect=\"none\" stop-color=\"black\" stop-opacity=\"1\" marker-start=\"none\" marker-mid=\"none\" marker-end=\"none\" shape-rendering=\"auto\" color-interpolation=\"sRGB\"";
fn error(s: impl std::fmt::Display) -> Error {
    Error(format!("SVG import: {s}"))
}
fn absolute_length(raw: &str) -> Result<f64> {
    let l = raw
        .parse::<svgtypes::Length>()
        .map_err(|_| error("invalid absolute presentation/gradient length"))?;
    use svgtypes::LengthUnit::*;
    let factor = match l.unit {
        None | Px => 1.,
        In => 96.,
        Cm => 96. / 2.54,
        Mm => 96. / 25.4,
        Pt => 96. / 72.,
        Pc => 16.,
        _ => {
            return Err(error(
                "relative presentation/gradient lengths are unsupported",
            ));
        }
    };
    let n = l.number * factor;
    finite(&[n])?;
    Ok(n)
}
fn properties(node: Node<'_, '_>) -> Result<BTreeMap<String, String>> {
    let mut values: BTreeMap<String, String> = BTreeMap::new();
    for a in node.attributes() {
        if a.namespace().is_none() && PROPERTIES.contains(&a.name()) {
            values.insert(a.name().into(), a.value().trim().into());
        }
    }
    if let Some(style) = attr(node, "style") {
        if style.contains(['\\', '!', '{', '}', '/']) {
            return Err(error("unsupported inline CSS syntax"));
        }
        for declaration in style.split(';').filter(|s| !s.trim().is_empty()) {
            let (k, v) = declaration
                .split_once(':')
                .ok_or_else(|| error("malformed inline style"))?;
            let (k, v) = (k.trim(), v.trim());
            if !PROPERTIES.contains(&k) || v.is_empty() {
                return Err(error(format!("unsupported style property {k}")));
            }
            values.insert(k.into(), v.into());
        }
    }
    for (k, v) in &values {
        if matches!(k.as_str(), "stroke-width" | "stroke-dashoffset") && v != "inherit" {
            absolute_length(v)?;
        }
        if k == "stroke-dasharray" && !matches!(v.as_str(), "none" | "inherit") {
            for item in svgtypes::LengthListParser::from(v.as_str()) {
                let item = item.map_err(|_| error("invalid dash array"))?;
                if !matches!(
                    item.unit,
                    svgtypes::LengthUnit::None
                        | svgtypes::LengthUnit::Px
                        | svgtypes::LengthUnit::In
                        | svgtypes::LengthUnit::Cm
                        | svgtypes::LengthUnit::Mm
                        | svgtypes::LengthUnit::Pt
                        | svgtypes::LengthUnit::Pc
                ) || !item.number.is_finite()
                    || item.number < 0.
                {
                    return Err(error("relative/invalid dash lengths unsupported"));
                }
            }
        }
        if k == "vector-effect" && v != "none" {
            return Err(error(
                "non-scaling stroke needs unsupported viewport semantics",
            ));
        }
        if v.contains('%') && k != "stop-opacity" {
            return Err(error(
                "percentage presentation lengths are viewport-dependent",
            ));
        }
        if v.contains(['\\', ';', '{', '}']) {
            return Err(error("unsupported presentation syntax"));
        }
    }
    Ok(values)
}
fn remap_id(id: &str, ids: &BTreeMap<String, String>) -> Result<String> {
    ids.get(id)
        .cloned()
        .ok_or_else(|| error(format!("unresolved internal reference #{id}")))
}
fn paint(value: &str, ids: &BTreeMap<String, String>) -> Result<String> {
    use svgtypes::{Paint, PaintFallback};
    match Paint::from_str(value).map_err(|_| error("unsupported paint/reference syntax"))? {
        Paint::FuncIRI(id, fallback) => {
            let fallback = match fallback {
                None => String::new(),
                Some(PaintFallback::None) => " none".into(),
                Some(PaintFallback::CurrentColor) => " currentColor".into(),
                Some(PaintFallback::Color(c)) => format!(
                    " rgba({},{},{},{})",
                    c.red,
                    c.green,
                    c.blue,
                    f64::from(c.alpha) / 255.
                ),
            };
            Ok(format!("url(#{}){fallback}", remap_id(id, ids)?))
        }
        Paint::ContextFill | Paint::ContextStroke => {
            Err(error("context paint needs unsupported reference semantics"))
        }
        _ => Ok(value.into()),
    }
}
fn value(name: &str, raw: &str, ids: &BTreeMap<String, String>) -> Result<String> {
    match name {
        "fill" | "stroke" => paint(raw, ids),
        "href" => {
            let id = svgtypes::IRI::from_str(raw)
                .map_err(|_| error("only internal fragment hrefs are supported"))?
                .0;
            Ok(format!("#{}", remap_id(id, ids)?))
        }
        "aria-labelledby" | "aria-describedby" => raw
            .split_ascii_whitespace()
            .map(|s| remap_id(s, ids))
            .collect::<Result<Vec<_>>>()
            .map(|v| v.join(" ")),
        _ => {
            if raw.contains("url(") || raw.contains(['\\', '\n', '\r']) {
                return Err(error("unsupported resource/reference value"));
            }
            Ok(raw.into())
        }
    }
}
fn fresh(base: &str, used: &mut BTreeSet<String>) -> Result<String> {
    for n in 0..=used.len() {
        let id = if n == 0 {
            base.to_string()
        } else {
            format!("{base}-{n}")
        };
        if used.insert(id.clone()) {
            return Ok(id);
        }
    }
    Err(error("public identity allocation failed"))
}
fn rendered(n: Node<'_, '_>) -> bool {
    !n.ancestors().any(|p| p.has_tag_name((SVG_NS, "defs")))
}
fn dimensions(root: Node<'_, '_>) -> Result<(f64, f64)> {
    let size = (
        length(attr(root, "width"), 300.)?,
        length(attr(root, "height"), 150.)?,
    );
    if size.0 <= 0. || size.1 <= 0. {
        return Err(error("positive resolved input viewport required"));
    }
    Ok(size)
}
fn validate_tree(parsed: &roxmltree::Document<'_>) -> Result<()> {
    for n in parsed.descendants() {
        if n.is_pi() {
            return Err(error("processing instructions/stylesheets are unsupported"));
        }
        if n.is_text()
            && !n.text().unwrap_or("").trim().is_empty()
            && !n
                .parent_element()
                .is_some_and(|p| matches!(p.tag_name().name(), "title" | "desc"))
        {
            return Err(error("opaque text content is unsupported"));
        }
        if !n.is_element() {
            continue;
        }
        let tag = n.tag_name().name();
        if n.tag_name().namespace() != Some(SVG_NS)
            || !matches!(
                tag,
                "svg"
                    | "g"
                    | "defs"
                    | "path"
                    | "linearGradient"
                    | "radialGradient"
                    | "stop"
                    | "title"
                    | "desc"
            )
            || tag == "svg" && n != parsed.root_element()
        {
            return Err(error(format!(
                "unsupported element {tag}; source unchanged"
            )));
        }
        properties(n)?;
        for a in n.attributes() {
            let allowed = if a.namespace() == Some(metadata::NS) {
                tag == "path" && a.name() == "edit-state"
            } else if a.namespace() == Some(SODIPODI_NS) {
                tag == "path" && a.name() == "nodetypes"
            } else if a.namespace() == Some("http://www.w3.org/1999/xlink") {
                matches!(tag, "linearGradient" | "radialGradient") && a.name() == "href"
            } else if a.namespace().is_some() {
                false
            } else {
                PROPERTIES.contains(&a.name())
                    || matches!(
                        a.name(),
                        "id" | "style"
                            | "class"
                            | "aria-label"
                            | "aria-labelledby"
                            | "aria-describedby"
                    )
                    || match tag {
                        "svg" => matches!(
                            a.name(),
                            "width"
                                | "height"
                                | "viewBox"
                                | "preserveAspectRatio"
                                | "version"
                                | "transform"
                                | "overflow"
                        ),
                        "g" => a.name() == "transform",
                        "path" => matches!(a.name(), "d" | "transform" | "pathLength"),
                        "linearGradient" | "radialGradient" => matches!(
                            a.name(),
                            "x1" | "y1"
                                | "x2"
                                | "y2"
                                | "cx"
                                | "cy"
                                | "r"
                                | "fx"
                                | "fy"
                                | "fr"
                                | "gradientUnits"
                                | "gradientTransform"
                                | "spreadMethod"
                                | "href"
                        ),
                        "stop" => a.name() == "offset",
                        _ => false,
                    }
            };
            if !allowed {
                return Err(error(format!(
                    "unsupported attribute {} on {tag}",
                    a.name()
                )));
            }
            if a.value().contains(['\\', '{', '}']) && a.name() != "edit-state" {
                return Err(error("escaped/opaque attribute syntax unsupported"));
            }
        }
        if matches!(tag, "linearGradient" | "radialGradient")
            && let Some(units) = attr(n, "gradientUnits")
            && units != "objectBoundingBox"
            && units != "userSpaceOnUse"
        {
            return Err(error("unsupported gradient units"));
        }
    }
    Ok(())
}
fn gradient_property<'a, 'i>(
    n: Node<'a, 'i>,
    key: &str,
    table: &BTreeMap<&str, Node<'a, 'i>>,
    seen: &mut BTreeSet<usize>,
) -> Result<Option<&'a str>> {
    if seen.len() >= 256 {
        return Err(error("gradient reference chain limit exceeded"));
    }
    if !seen.insert(n.range().start) {
        return Err(error("cyclic gradient references"));
    }
    if let Some(v) = attr(n, key) {
        return Ok(Some(v));
    }
    let href = attr(n, "href").or_else(|| n.attribute(("http://www.w3.org/1999/xlink", "href")));
    if let Some(href) = href {
        let id = svgtypes::IRI::from_str(href)
            .map_err(|_| error("external gradient href unsupported"))?
            .0;
        let target = *table
            .get(id)
            .ok_or_else(|| error("dangling gradient reference"))?;
        if !matches!(
            target.tag_name().name(),
            "linearGradient" | "radialGradient"
        ) {
            return Err(error("gradient href must name another gradient"));
        }
        return gradient_property(target, key, table, seen);
    }
    Ok(None)
}
fn validate_gradients(parsed: &roxmltree::Document<'_>) -> Result<()> {
    let table = parsed
        .descendants()
        .filter_map(|n| attr(n, "id").map(|id| (id, n)))
        .collect::<BTreeMap<_, _>>();
    for n in parsed.descendants().filter(|n| n.is_element()) {
        for (key, p) in properties(n)? {
            if matches!(key.as_str(), "fill" | "stroke")
                && let svgtypes::Paint::FuncIRI(id, _) =
                    svgtypes::Paint::from_str(&p).map_err(|_| error("invalid paint"))?
            {
                let t = table
                    .get(id)
                    .ok_or_else(|| error("dangling paint resource"))?;
                if !matches!(t.tag_name().name(), "linearGradient" | "radialGradient") {
                    return Err(error("only gradient paint servers are supported"));
                }
            }
        }
        if !matches!(n.tag_name().name(), "linearGradient" | "radialGradient") {
            continue;
        }
        // Resolve href chains even if this gradient already supplies all coordinates.
        gradient_property(n, "__cycle_check", &table, &mut BTreeSet::new())?;
        if gradient_property(n, "gradientUnits", &table, &mut BTreeSet::new())?
            == Some("userSpaceOnUse")
        {
            let required: &[&str] = if n.tag_name().name() == "linearGradient" {
                &["x1", "y1", "x2", "y2"]
            } else {
                &["cx", "cy", "r"]
            };
            for key in required {
                let raw =
                    gradient_property(n, key, &table, &mut BTreeSet::new())?.ok_or_else(|| {
                        error("user-space gradients require explicit numeric coordinates")
                    })?;
                let l = absolute_length(raw)?;
                finite(&[l])?;
            }
            for key in ["fx", "fy", "fr"] {
                if let Some(raw) = gradient_property(n, key, &table, &mut BTreeSet::new())? {
                    absolute_length(raw)?;
                }
            }
        }
    }
    Ok(())
}
impl SvgDocument {
    /// Explicit path-only import candidate. Original source is never changed.
    /// Remove only complete unsupported subtrees, then apply the full existing
    /// import grammar/dependency checks; unsupported ancestor attributes still fail.
    pub fn path_import_subset(&self) -> Result<(Self, Vec<String>)> {
        let parsed = roxmltree::Document::parse(self.source()).map_err(error)?;
        let mut omitted = Vec::new();
        let mut ranges = Vec::new();
        for n in parsed.descendants().filter(Node::is_element) {
            if n.has_tag_name((SVG_NS, "style")) || n.has_tag_name((SVG_NS, "link")) {
                return Err(error("stylesheets can affect retained paths; use Open"));
            }
            if ranges
                .iter()
                .any(|r: &Range<usize>| r.contains(&n.range().start))
            {
                continue;
            }
            if n.tag_name().namespace() != Some(SVG_NS)
                || !matches!(
                    n.tag_name().name(),
                    "svg"
                        | "g"
                        | "defs"
                        | "path"
                        | "linearGradient"
                        | "radialGradient"
                        | "stop"
                        | "title"
                        | "desc"
                )
                || n.tag_name().name() == "svg" && n != parsed.root_element()
            {
                omitted.push(format!(
                    "{}{}",
                    n.tag_name().name(),
                    attr(n, "id")
                        .map(|id| format!(" #{id}"))
                        .unwrap_or_default()
                ));
                ranges.push(n.range());
            }
        }
        if omitted.is_empty() {
            return Err(error("no independent unsupported subtrees to omit"));
        }
        let candidate = self.patch(ranges.into_iter().map(|r| (r, String::new())).collect())?;
        let parsed = roxmltree::Document::parse(candidate.source()).map_err(error)?;
        validate_tree(&parsed)?;
        validate_gradients(&parsed)?;
        if candidate.objects().is_empty() {
            return Err(error("no paths remain in the subset"));
        }
        Ok((candidate, omitted))
    }
    pub fn import_placement(&self, incoming: &SvgDocument) -> Result<Affine<Viewport, Document>> {
        let parsed = roxmltree::Document::parse(incoming.source()).map_err(error)?;
        let (w, h) = dimensions(parsed.root_element())?;
        let target = self
            .document_to_viewport()
            .ok_or_else(|| error("destination viewport unresolved"))?;
        let center = target.point(self.document_center()?)?;
        let shift = Affine::<Viewport, Viewport>::new([
            1.,
            0.,
            0.,
            1.,
            center.x - w / 2.,
            center.y - h / 2.,
        ])?;
        shift.then(target.inverse()?)
    }
    pub fn import_svg(
        &self,
        incoming: &SvgDocument,
        placement: Affine<Viewport, Document>,
    ) -> Result<ImportedSvg> {
        self.check_append()?;
        placement.inverse()?;
        let parsed = roxmltree::Document::parse(incoming.source()).map_err(error)?;
        let root = parsed.root_element();
        validate_tree(&parsed)?;
        validate_gradients(&parsed)?;
        let target = roxmltree::Document::parse(self.source()).map_err(error)?;
        let target_props = properties(target.root_element())?;
        if target_props
            .get("opacity")
            .is_some_and(|v| v.parse::<f64>().ok() != Some(1.))
            || target_props.get("display").is_some_and(|v| v != "inline")
            || target_props
                .get("visibility")
                .is_some_and(|v| v != "visible")
            || target
                .root_element()
                .attributes()
                .any(|a| matches!(a.name(), "filter" | "mask" | "clip-path") && a.value() != "none")
        {
            return Err(error(
                "destination root compositing/visibility cannot be isolated",
            ));
        }
        let view = incoming
            .document_to_viewport()
            .ok_or_else(|| error("input viewport/root transform unresolved"))?;
        let map = view.then(placement)?;
        let (width, height) = dimensions(root)?;
        let crop = match attr(root, "overflow") {
            Some("visible") => false,
            None | Some("hidden" | "auto" | "scroll") => true,
            _ => return Err(error("unsupported root overflow semantics")),
        };
        let mut used = self
            .nodes
            .iter()
            .flat_map(|n| &n.attributes)
            .filter(|a| {
                a.name == "id"
                    && (a.namespace.is_none()
                        || a.namespace.as_deref() == Some("http://www.w3.org/XML/1998/namespace"))
            })
            .map(|a| a.value.clone())
            .collect::<BTreeSet<_>>();
        let group_id = fresh("bezziator-import", &mut used)?;
        let mut ids = BTreeMap::new();
        for n in parsed.descendants() {
            if let Some(id) = attr(n, "id") {
                if id.is_empty()
                    || !id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b))
                    || ids.contains_key(id)
                {
                    return Err(error("duplicate/unsupported public ID syntax"));
                }
                ids.insert(
                    id.to_string(),
                    fresh(&format!("{group_id}-{}", ids.len()), &mut used)?,
                );
            }
        }
        let mut patches = Vec::new();
        for n in parsed.descendants().filter(Node::is_element) {
            for a in n.attributes() {
                if a.namespace() == Some(metadata::NS) {
                    continue;
                }
                let replacement = if a.namespace().is_none() && a.name() == "id" {
                    Some(ids[a.value()].clone())
                } else if a.name() == "style" {
                    let declarations = a
                        .value()
                        .split(';')
                        .filter(|s| !s.trim().is_empty())
                        .map(|declaration| {
                            let (key, raw) = declaration
                                .split_once(':')
                                .ok_or_else(|| error("malformed inline style"))?;
                            Ok(format!(
                                "{}:{}",
                                key.trim(),
                                value(key.trim(), raw.trim(), &ids)?
                            ))
                        })
                        .collect::<Result<Vec<_>>>()?;
                    Some(declarations.join(";"))
                } else if matches!(
                    a.name(),
                    "fill" | "stroke" | "href" | "aria-labelledby" | "aria-describedby"
                ) {
                    Some(value(a.name(), a.value(), &ids)?)
                } else {
                    None
                };
                if let Some(v) = replacement {
                    patches.push((value_range(incoming.source(), a.range())?, xml_escape(&v)));
                }
            }
        }
        let mut allocator = self.allocator.clone();
        let mut expected = Vec::new();
        let mut selected = Vec::new();
        for o in incoming.objects() {
            let n = parsed
                .descendants()
                .filter(Node::is_element)
                .nth(o.node)
                .unwrap();
            let path = o
                .path
                .as_ref()
                .ok_or_else(|| error("opaque path geometry unsupported"))?;
            if o.metadata_range.is_some()
                && (!o.has_authoritative_state()
                    || !o
                        .metadata
                        .as_ref()
                        .is_some_and(|v| relocation::known_state(v, 0)))
            {
                return Err(error(
                    "stale/unknown private path metadata cannot be safely rekeyed",
                ));
            }
            if o.nodetypes.invalid.is_some()
                || !o.nodetypes.foreign.is_empty() && !o.has_authoritative_state()
            {
                return Err(error("unresolved imported node modes"));
            }
            if rendered(n) && o.visible {
                incoming.check_editable(o.id, false)?;
                let mut p = BTreeMap::new();
                for node in n
                    .ancestors()
                    .filter(Node::is_element)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                {
                    for (key, value) in properties(node)? {
                        if value != "inherit" {
                            p.insert(key, value);
                        }
                    }
                }
                let stroke = p.get("stroke").map(String::as_str).unwrap_or("none");
                let width_stroke = if stroke == "none" {
                    0.
                } else {
                    absolute_length(p.get("stroke-width").map(String::as_str).unwrap_or("1"))?
                };
                if width_stroke < 0. {
                    return Err(error("negative stroke width unsupported"));
                }
                let miter = p
                    .get("stroke-miterlimit")
                    .map(|v| {
                        v.parse::<f64>()
                            .map_err(|_| error("invalid stroke miter limit"))
                    })
                    .transpose()?
                    .unwrap_or(4.);
                if !miter.is_finite() || miter < 1. {
                    return Err(error("invalid stroke miter limit"));
                }
                for clip_view in [viewport(root)?, view] {
                    let cm = o.local_to_document.then(clip_view)?;
                    let [a, b, c, d, _, _] = cm.values();
                    let margin =
                        width_stroke / 2. * miter * (a.abs() + c.abs()).max(b.abs() + d.abs());
                    for seg in path.subpaths.iter().flat_map(|s| &s.segments) {
                        let bounds = Curve::from_segment(path, seg, cm.cast())?.bounds()?;
                        if crop
                            && (bounds.min.x - margin < 0.
                                || bounds.min.y - margin < 0.
                                || bounds.max.x + margin > width
                                || bounds.max.y + margin > height)
                        {
                            return Err(error(
                                "input artwork may depend on viewport cropping; move it inside its page before importing",
                            ));
                        }
                    }
                }
            }
            let copy = duplicate_parts(
                o.id,
                path,
                &BTreeSet::from([Ref::Object(o.id)]),
                &mut allocator,
            )?;
            let state = metadata::write(
                copy.object,
                &copy.path,
                &o.d,
                None,
                o.nodetypes.codes.as_deref(),
            )?;
            if let Some(range) = &o.metadata_range {
                patches.push((range.clone(), xml_escape(&state)));
            } else {
                let p = &o.metadata_prefix;
                patches.push((
                    o.insert_transform..o.insert_transform,
                    format!(
                        " xmlns:{p}=\"{}\" {p}:edit-state=\"{}\"",
                        metadata::NS,
                        xml_escape(&state)
                    ),
                ));
            }
            if o.xml_id.is_none() {
                let id = fresh(&format!("{group_id}-path-{}", copy.object.0), &mut used)?;
                patches.push((
                    o.insert_transform..o.insert_transform,
                    format!(" id=\"{id}\""),
                ));
            }
            if rendered(n) && o.visible && path.subpaths.iter().any(|s| !s.segments.is_empty()) {
                selected.push(copy.object);
            }
            expected.push((copy, o.local_to_document.then(map)?));
        }
        if selected.is_empty() {
            return Err(error("input needs at least one visible editable path"));
        }
        // Keep the complete root content; only explicit identity/reference/state changes are patched.
        let mut content = incoming.source().to_string();
        patches.sort_by_key(|(r, _)| std::cmp::Reverse(r.start));
        for (r, v) in patches {
            content.replace_range(r, &v);
        }
        let reparsed = roxmltree::Document::parse(&content).map_err(error)?;
        let root2 = reparsed.root_element();
        let raw = &content[root2.range()];
        let begin = insertion(&content, root2.range().start)? + 1;
        let close = root2.range().start
            + raw
                .rfind("</")
                .ok_or_else(|| error("input root has no path content"))?;
        let namespaces = root
            .namespaces()
            .map(|n| match n.name() {
                Some(p) => format!(" xmlns:{p}=\"{}\"", xml_escape(n.uri())),
                None => format!(" xmlns=\"{}\"", xml_escape(n.uri())),
            })
            .collect::<String>();
        let mut prefix = "bzimport".to_string();
        while root.namespaces().any(|n| n.name() == Some(prefix.as_str())) {
            prefix.push('x');
        }
        let root_attrs = root2
            .attributes()
            .filter(|a| {
                !matches!(
                    a.name(),
                    "width"
                        | "height"
                        | "viewBox"
                        | "preserveAspectRatio"
                        | "version"
                        | "transform"
                        | "overflow"
                )
            })
            .map(|a| format!(" {}=\"{}\"", a.name(), xml_escape(a.value())))
            .collect::<String>();
        let m = map.values();
        let group = format!(
            "<g xmlns=\"{SVG_NS}\" id=\"{group_id}\" transform=\"matrix({} {} {} {} {} {})\"><g {DEFAULTS}><{prefix}:g xmlns:{prefix}=\"{SVG_NS}\"{namespaces}{root_attrs}>{}</{prefix}:g></g></g>",
            m[0],
            m[1],
            m[2],
            m[3],
            m[4],
            m[5],
            &content[begin..close]
        );
        let next = self.insert_root_child(group)?;
        for old in &self.objects {
            let n = next.object(old.id)?;
            if n.path != old.path || n.local_to_document != old.local_to_document {
                return Err(error("retained document geometry changed"));
            }
        }
        for (copy, map) in expected {
            let n = next.object(copy.object)?;
            if n.path.as_ref() != Some(&copy.path) || !n.has_authoritative_state() {
                return Err(error("import geometry/private identity mismatch"));
            }
            for (a, b) in n.local_to_document.values().into_iter().zip(map.values()) {
                if (a - b).abs() > 256. * f64::EPSILON * a.abs().max(b.abs()).max(1.) {
                    return Err(error("import coordinate mapping mismatch"));
                }
            }
        }
        for id in &selected {
            next.check_editable(*id, false)
                .map_err(|e| error(format!("imported path is not safely editable: {e}")))?;
        }
        Ok(ImportedSvg {
            document: next,
            objects: selected,
        })
    }
}
