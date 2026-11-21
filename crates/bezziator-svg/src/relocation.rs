// SPDX-License-Identifier: GPL-3.0-or-later
//! Conservative eligibility for exact-byte relocation; never rewrites or loads resources.
use crate::*;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelocationIssue {
    pub node: Option<usize>,
    pub xml_id: Option<String>,
    pub reason: String,
}
pub(super) fn known_state(v: &serde_json::Value, level: usize) -> bool {
    let Some(map) = v.as_object() else {
        return false;
    };
    let keys: &[&str] = match level {
        0 => &["v", "path_id", "d_sha256", "nodetypes_sha256", "subpaths"],
        1 => &["id", "closed", "anchors", "segments"],
        2 => &["id", "in", "out", "symmetrical"],
        _ => &["id"],
    };
    if map.keys().any(|k| !keys.contains(&k.as_str())) {
        return false;
    }
    for (key, next) in if level == 0 {
        vec![("subpaths", 1)]
    } else if level == 1 {
        vec![("anchors", 2), ("segments", 3)]
    } else {
        vec![]
    } {
        let Some(array) = v.get(key).and_then(|v| v.as_array()) else {
            return false;
        };
        if !array.iter().all(|v| known_state(v, next)) {
            return false;
        }
    }
    true
}
fn absolute_or_fragment(v: &str) -> bool {
    let v = v.trim();
    if v.starts_with('#') {
        return true;
    }
    let Some((scheme, _)) = v.split_once(':') else {
        return false;
    };
    !scheme.is_empty()
        && scheme.as_bytes()[0].is_ascii_alphabetic()
        && scheme
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"+-.".contains(&c))
}
fn fragment_url(v: &str) -> bool {
    let v = v.trim();
    let Some(inner) = v.strip_prefix("url(").and_then(|s| s.strip_suffix(')')) else {
        return false;
    };
    let inner = inner.trim().trim_matches(['\'', '"']);
    inner.starts_with('#') && !inner.contains(['(', ')', '\\', '\'', '"'])
}
impl SvgDocument {
    /// Empty means the proven subset is base-independent; nonempty blocks a changed base.
    pub fn relocation_issues(&self) -> Vec<RelocationIssue> {
        let mut issues = vec![];
        let mut reader = quick_xml::Reader::from_str(self.source());
        loop {
            match reader.read_event() {
                Ok(quick_xml::events::Event::PI(_)) => {
                    issues.push(RelocationIssue {
                        node: None,
                        xml_id: None,
                        reason: "Processing instruction may depend on the original base".into(),
                    });
                    break;
                }
                Ok(quick_xml::events::Event::Eof) | Err(_) => break,
                _ => (),
            }
        }
        const ATTRS: &[&str] = &[
            "id",
            "d",
            "transform",
            "version",
            "width",
            "height",
            "viewBox",
            "preserveAspectRatio",
            "x",
            "y",
            "x1",
            "x2",
            "y1",
            "y2",
            "cx",
            "cy",
            "r",
            "rx",
            "ry",
            "points",
            "pathLength",
            "fill",
            "fill-rule",
            "fill-opacity",
            "stroke",
            "stroke-width",
            "stroke-opacity",
            "stroke-linecap",
            "stroke-linejoin",
            "stroke-miterlimit",
            "stroke-dasharray",
            "stroke-dashoffset",
            "opacity",
            "display",
            "visibility",
            "clip-path",
            "mask",
            "filter",
            "marker-start",
            "marker-mid",
            "marker-end",
            "color",
            "offset",
            "stop-color",
            "stop-opacity",
            "gradientUnits",
            "gradientTransform",
            "spreadMethod",
            "clipPathUnits",
            "maskUnits",
            "maskContentUnits",
            "patternUnits",
            "patternContentUnits",
            "patternTransform",
            "text-anchor",
            "font-size",
            "font-family",
            "font-style",
            "font-weight",
            "dominant-baseline",
            "dx",
            "dy",
            "rotate",
            "vector-effect",
            "paint-order",
            "shape-rendering",
            "color-interpolation",
        ];
        for (index, n) in self.nodes().iter().enumerate() {
            let mut reasons = BTreeSet::new();
            const ELEMENTS: &[&str] = &[
                "svg",
                "g",
                "a",
                "path",
                "rect",
                "circle",
                "ellipse",
                "polygon",
                "polyline",
                "line",
                "text",
                "tspan",
                "textPath",
                "use",
                "image",
                "defs",
                "symbol",
                "title",
                "desc",
                "linearGradient",
                "radialGradient",
                "stop",
                "clipPath",
                "mask",
                "pattern",
                "filter",
                "feGaussianBlur",
                "feOffset",
                "feBlend",
                "feComposite",
                "feColorMatrix",
                "feFlood",
                "feMerge",
                "feMergeNode",
                "feComponentTransfer",
                "feFuncR",
                "feFuncG",
                "feFuncB",
                "feFuncA",
                "marker",
            ];
            if !ELEMENTS.contains(&n.name.as_str())
                || n.namespace.as_deref() != Some(SVG_NS)
                || matches!(
                    n.name.as_str(),
                    "style" | "script" | "foreignObject" | "metadata"
                )
            {
                reasons.insert(
                    "Foreign/opaque content or stylesheet may carry base-dependent references"
                        .to_string(),
                );
            }
            for a in &n.attributes {
                let ns = a.namespace.as_deref();
                if ns == Some("http://www.w3.org/XML/1998/namespace") && a.name == "base" {
                    reasons.insert("xml:base requires an explicit relocation policy".into());
                } else if (ns.is_none() || ns == Some("http://www.w3.org/1999/xlink"))
                    && a.name == "href"
                {
                    if !absolute_or_fragment(&a.value) {
                        reasons.insert("Relative href would change meaning at another base".into());
                    }
                } else if ns == Some(metadata::NS)
                    && a.name == "reference"
                    && self.reference_node() == Some(index)
                {
                    // Only the fully validated owned embedded PNG schema is base-independent.
                } else if ns == Some(metadata::NS) && a.name == "edit-state" {
                    if !self
                        .objects()
                        .iter()
                        .find(|o| o.node == index)
                        .and_then(|o| o.metadata.as_ref())
                        .is_some_and(|v| known_state(v, 0))
                    {
                        reasons
                            .insert("Opaque private metadata may carry resource references".into());
                    }
                } else if ns == Some(SODIPODI_NS)
                    && a.name == "nodetypes"
                    && self
                        .objects()
                        .iter()
                        .find(|o| o.node == index)
                        .is_some_and(|o| {
                            o.nodetypes.invalid.is_none() && o.nodetypes.codes.is_some()
                        })
                {
                    // Validated host codes have no resource/base semantics.
                } else if ns.is_some() || !ATTRS.contains(&a.name.as_str()) {
                    reasons.insert(
                        "Unknown attribute/CSS payload has unresolved base semantics".into(),
                    );
                } else if a.value.contains('\\')
                    || (a.value.to_ascii_lowercase().contains("url") && !fragment_url(&a.value))
                {
                    reasons.insert("CSS/resource value requires parsed relocation support".into());
                }
            }
            for reason in reasons {
                issues.push(RelocationIssue {
                    node: Some(index),
                    xml_id: n
                        .attributes
                        .iter()
                        .find(|a| a.namespace.is_none() && a.name == "id")
                        .map(|a| a.value.clone()),
                    reason,
                })
            }
        }
        issues
    }
}
