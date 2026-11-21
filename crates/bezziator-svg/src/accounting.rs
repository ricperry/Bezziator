// SPDX-License-Identifier: GPL-3.0-or-later
//! Versioned conservative allocation admission, not a process RSS guarantee.
use crate::*;
pub const PARSER_NODE_ALLOWANCE: usize = 128;
pub const PARSER_ATTRIBUTE_ALLOWANCE: usize = 128;
pub const PARSER_RESERVATION_LIMIT: usize = 128 * 1024 * 1024;
pub const QT_TEMPORARY_LIMIT: usize = 256 * 1024 * 1024;
pub const EXPANDED_OWNED_STRING_LIMIT: usize = 64 * 1024 * 1024;
pub const QT_FIXED_RESERVE: usize = 24 * 1024 * 1024;
fn add(a: usize, b: usize) -> Result<usize> {
    a.checked_add(b)
        .ok_or_else(|| Error("allocation accounting overflow".into()))
}
fn mul(a: usize, b: usize) -> Result<usize> {
    a.checked_mul(b)
        .ok_or_else(|| Error("allocation accounting overflow".into()))
}
/// Pinned roxmltree0.21.1 allocates these capacities from raw delimiters, even in comments.
pub fn parser_reservation_estimate(source: &str) -> Result<usize> {
    let nodes = source.bytes().filter(|b| *b == b'<').count();
    let attributes = source.bytes().filter(|b| *b == b'=').count();
    add(
        add(
            mul(
                nodes
                    .checked_add(1)
                    .ok_or_else(|| Error("node accounting overflow".into()))?,
                PARSER_NODE_ALLOWANCE,
            )?,
            mul(attributes, PARSER_ATTRIBUTE_ALLOWANCE)?,
        )?,
        16 * 1024,
    )
}
pub(crate) fn admit_parser(source: &str) -> Result<usize> {
    let estimate = parser_reservation_estimate(source)?;
    if estimate > PARSER_RESERVATION_LIMIT {
        return Err(Error(
            "XML raw-delimiter parser reservation budget exceeded".into(),
        ));
    }
    Ok(estimate)
}
/// Pre-admit all strings cloned into SourceNode/SourceAttribute, including URI reuse amplification.
pub(crate) fn admit_expanded_strings(doc: &roxmltree::Document<'_>) -> Result<usize> {
    let mut total = 0usize;
    for n in doc.descendants().filter(roxmltree::Node::is_element) {
        total = add(total, n.tag_name().name().len())?;
        total = add(total, n.tag_name().namespace().map_or(0, str::len))?;
        for a in n.attributes() {
            total = add(total, a.name().len())?;
            total = add(total, a.namespace().map_or(0, str::len))?;
            total = add(total, a.value().len())?;
        }
        if total > EXPANDED_OWNED_STRING_LIMIT {
            return Err(Error("XML expanded owned-string budget exceeded".into()));
        }
    }
    Ok(total)
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QuadraticResources {
    pub captured_receipt: usize,
    pub desired_geometry: usize,
    pub rewrite_strings: usize,
    pub candidate_graph: usize,
    pub parser_scratch: usize,
    pub accounted_peak: usize,
    pub visited_commands: usize,
    pub converted_segments: usize,
}
impl QuadraticResources {
    pub fn admit_capture(refs: usize) -> Result<Self> {
        let mut r = Self::default();
        r.charge(0, mul(refs, 256)?)?;
        Ok(r)
    }
    pub fn model(&self) -> &'static str {
        "qt-accounting-v1"
    }
    pub(crate) fn charge(&mut self, category: usize, bytes: usize) -> Result<()> {
        let target = match category {
            0 => &mut self.captured_receipt,
            1 => &mut self.desired_geometry,
            2 => &mut self.rewrite_strings,
            3 => &mut self.candidate_graph,
            _ => &mut self.parser_scratch,
        };
        *target = add(*target, bytes)?;
        let variable = [
            self.captured_receipt,
            self.desired_geometry,
            self.rewrite_strings,
            self.candidate_graph,
            self.parser_scratch,
        ]
        .into_iter()
        .try_fold(0, add)?;
        self.accounted_peak = add(QT_FIXED_RESERVE, mul(2, variable)?)?;
        if self.accounted_peak > QT_TEMPORARY_LIMIT {
            return Err(Error(
                "quadratic temporary allocation budget exceeded".into(),
            ));
        }
        Ok(())
    }
    pub(crate) fn admission(
        doc: &SvgDocument,
        captured_refs: usize,
        check: &mut impl FnMut() -> Result<()>,
    ) -> Result<Self> {
        let mut r = Self::default();
        r.charge(0, mul(captured_refs, 256)?)?;
        let mut graph = doc.source.len();
        let mut json = 0;
        graph = add(graph, mul(doc.allocator.reserved_len(), 128)?)?;
        for (i, n) in doc.nodes.iter().enumerate() {
            if i % 256 == 0 {
                check()?
            }
            graph = add(
                graph,
                add(
                    add(256, n.name.len())?,
                    n.namespace.as_ref().map_or(0, String::len),
                )?,
            )?;
            for a in &n.attributes {
                graph = add(
                    graph,
                    add(
                        add(
                            add(192, a.name.len())?,
                            a.namespace.as_ref().map_or(0, String::len),
                        )?,
                        a.value.len(),
                    )?,
                )?;
                if a.namespace.as_deref() == Some(metadata::NS) && a.name == "edit-state" {
                    json = add(json, mul(a.value.len(), 64)?)?;
                }
            }
        }
        for (i, o) in doc.objects.iter().enumerate() {
            if i % 128 == 0 {
                check()?
            }
            graph = add(
                graph,
                add(
                    add(2048, o.d.len())?,
                    o.xml_id.as_ref().map_or(0, String::len),
                )?,
            )?;
            for reason in o.blocked.iter().chain(&o.partial_blocked) {
                graph = add(graph, add(reason.len(), 64)?)?;
            }
            graph = add(graph, mul(o.commands.len(), 256)?)?;
            for c in &o.commands {
                graph = add(graph, mul(c.operands.len(), 32)?)?;
            }
            if let Some(p) = &o.path {
                for s in &p.subpaths {
                    graph = add(
                        graph,
                        add(
                            add(256, mul(s.anchors.len(), 128)?)?,
                            mul(s.segments.len(), 128)?,
                        )?,
                    )?;
                }
            }
        }
        for (i, f) in doc.guards.facts.iter().enumerate() {
            if i % 128 == 0 {
                check()?;
            }
            graph = add(
                graph,
                add(
                    add(512, mul(f.detail.len(), 3)?)?,
                    mul(f.origins.len(), 256)?,
                )?,
            )?;
        }
        // Candidate + parse authority/namespace/index scratch can retain another full owned graph.
        r.charge(3, graph)?;
        r.charge(4, graph)?;
        r.charge(4, json)?;
        r.charge(4, admit_parser(&doc.source)?)?;
        Ok(r)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn raw_comments_and_text_are_admitted_before_parser_reservation() {
        let s = format!(
            "<svg xmlns='{SVG_NS}'><!--{}--></svg>",
            "=".repeat(1_100_000)
        );
        assert!(
            SvgDocument::parse(s)
                .unwrap_err()
                .0
                .contains("raw-delimiter")
        );
        let s = format!(
            "<svg xmlns='{SVG_NS}'><!--{}--></svg>",
            "<".repeat(1_100_000)
        );
        assert!(
            SvgDocument::parse(s)
                .unwrap_err()
                .0
                .contains("raw-delimiter")
        );
        assert!(
            SvgDocument::parse(format!(
                "<svg xmlns='{SVG_NS}'><!--=====<<<<--><path d='M0 0L1 1'/></svg>"
            ))
            .is_ok()
        );
    }
    #[test]
    fn expanded_uri_strings_are_admitted_before_owned_graph_cloning() {
        let source = |count| {
            format!(
                "<svg xmlns='{SVG_NS}' xmlns:x='urn:{}'>{}</svg>",
                "x".repeat(4096),
                "<x:n x:a='v'/>".repeat(count)
            )
        };
        let small = source(2000);
        let doc = SvgDocument::parse(&small).unwrap();
        assert_eq!(doc.nodes.len(), 2001);
        assert_eq!(doc.source(), small);
        let amplified = source(8200);
        assert!(amplified.len() < 200_000);
        let error = SvgDocument::parse(amplified).unwrap_err();
        assert!(error.0.contains("expanded owned-string"));
    }
    #[test]
    fn checked_categories_never_wrap() {
        let mut r = QuadraticResources::default();
        assert!(r.charge(0, usize::MAX).is_err());
        assert!(mul(usize::MAX, 2).is_err());
    }
}
