// SPDX-License-Identifier: GPL-3.0-or-later
use crate::*;
use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};
#[derive(Clone, Default, Debug)]
pub struct ConversionCancel(Arc<AtomicBool>);
impl ConversionCancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release)
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}
pub struct ConversionControl {
    pub cancel: ConversionCancel,
    pub deadline: Instant,
}
impl ConversionControl {
    pub fn check(&self) -> Result<()> {
        if self.cancel.is_cancelled() {
            return Err(Error("quadratic conversion canceled".into()));
        }
        if Instant::now() > self.deadline {
            return Err(Error(
                "quadratic conversion cooperative deadline exceeded".into(),
            ));
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct QuadraticObjectChange {
    pub object: ObjectId,
    pub xml_id: Option<String>,
    search: String,
    pub materialized_sides: usize,
    pub segments: Vec<SegmentId>,
    pub q_count: usize,
    pub t_count: usize,
    pub dependency_rewrites: usize,
    pub private_updated: bool,
    pub bound: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct QuadraticProposal {
    pub operation: &'static str,
    pub identity_remap: &'static str,
    pub before_sha256: String,
    pub after_sha256: String,
    pub epsilon: f64,
    pub certified_bound: f64,
    pub objects: Vec<QuadraticObjectChange>,
    pub resources: QuadraticResources,
}
impl QuadraticProposal {
    pub fn page(&self, query: &str, page: usize, size: usize) -> (usize, Vec<usize>) {
        let q = query.to_lowercase();
        let mut total = 0;
        let mut rows = Vec::new();
        let size = size.min(50);
        let start = page.saturating_mul(size);
        for (i, o) in self.objects.iter().enumerate() {
            if o.search.contains(&q) {
                if total >= start && rows.len() < size {
                    rows.push(i)
                }
                total += 1
            }
        }
        (total, rows)
    }
}
pub struct QuadraticConversion {
    pub document: Option<SvgDocument>,
    pub proposal: QuadraticProposal,
}
impl SvgDocument {
    pub fn convert_quadratics(
        &self,
        targets: &BTreeSet<ObjectId>,
        epsilon: f64,
        control: &ConversionControl,
        captured_refs: usize,
    ) -> Result<QuadraticConversion> {
        finite(&[epsilon])?;
        if epsilon <= 0. || epsilon / 8. == 0. {
            return Err(Error(
                "conversion epsilon must exceed its numerical floor".into(),
            ));
        }
        control.check()?;
        let mut resources =
            QuadraticResources::admission(self, captured_refs, &mut || control.check())?;
        control.check()?;
        let objects = self
            .objects
            .iter()
            .map(|o| (o.id, o))
            .collect::<BTreeMap<_, _>>();
        let mut expected = BTreeMap::new();
        let mut patches = Vec::new();
        let mut changes = Vec::new();
        let mut bound = 0_f64;
        for id in targets {
            control.check()?;
            let o = objects
                .get(id)
                .ok_or_else(|| Error("unknown quadratic target".into()))?;
            if let Some(f) = self.blocking_for(o, EditAction::PartialGeometry) {
                return Err(Error(format!("object {} blocked: {}", id.0, f.detail)));
            }
            if o.nodetypes.codes.is_some() {
                return Err(Error(
                    "quadratic conversion with host nodetypes is not proven; preserve host source"
                        .into(),
                ));
            }
            let original = o
                .path
                .as_ref()
                .ok_or_else(|| Error("opaque quadratic target".into()))?;
            original.validate()?;
            resources.visited_commands = resources
                .visited_commands
                .checked_add(o.commands.len())
                .filter(|n| *n <= 1_000_000)
                .ok_or_else(|| Error("quadratic selected-command budget exceeded".into()))?;
            let count = original
                .subpaths
                .iter()
                .flat_map(|s| &s.segments)
                .filter(|s| matches!(s.kind, SegmentKind::Quadratic { .. }))
                .count();
            if count > 16384 {
                return Err(Error(
                    "quadratic per-object conversion budget exceeded".into(),
                ));
            }
            resources.converted_segments = resources
                .converted_segments
                .checked_add(count)
                .filter(|n| *n <= 65536)
                .ok_or_else(|| Error("quadratic transaction conversion budget exceeded".into()))?;
            if count == 0 {
                continue;
            }
            let anchors = original
                .subpaths
                .iter()
                .map(|s| s.anchors.len())
                .sum::<usize>();
            let segments = original
                .subpaths
                .iter()
                .map(|s| s.segments.len())
                .sum::<usize>();
            resources.charge(
                1,
                anchors
                    .checked_mul(128)
                    .and_then(|v| v.checked_add(segments.checked_mul(128)?))
                    .and_then(|v| v.checked_add(o.commands.len().checked_mul(160)?))
                    .ok_or_else(|| Error("desired allocation overflow".into()))?,
            )?;
            resources.charge(
                0,
                o.xml_id
                    .as_ref()
                    .map_or(0, String::len)
                    .checked_mul(4)
                    .ok_or_else(|| Error("ID accounting overflow".into()))?,
            )?;
            resources.charge(
                0,
                count
                    .checked_mul(128)
                    .ok_or_else(|| Error("receipt allocation overflow".into()))?,
            )?;
            // Stage each desired path; no intermediate parse or externally visible aggregate.
            let mut desired = original.clone();
            let mut ids = Vec::with_capacity(count);
            let mut object_bound = 0_f64;
            for s in &mut desired.subpaths {
                for i in 0..s.segments.len() {
                    if i % 128 == 0 {
                        control.check()?
                    }
                    let SegmentKind::Quadratic { control: q } = s.segments[i].kind else {
                        continue;
                    };
                    let end = (i + 1) % s.anchors.len();
                    if s.anchors[i].symmetrical || s.anchors[end].symmetrical {
                        return Err(Error(
                            "touched Symmetrical pair requires Aligned sides; cubic conversion requires Free sides".into(),
                        ));
                    }
                    let c = bezziator_core::quadratic::elevate(
                        s.anchors[i].point,
                        q,
                        s.anchors[end].point,
                        o.local_to_document,
                    )?;
                    if c.document_bound > epsilon / 8. {
                        return Err(Error(
                            "quadratic rounding certificate exceeds epsilon/8".into(),
                        ));
                    }
                    object_bound = object_bound.max(c.document_bound);
                    s.segments[i].kind = SegmentKind::Cubic {
                        first: c.first,
                        second: c.second,
                    };
                    s.anchors[i].outgoing = HandleMode::Free;
                    s.anchors[end].incoming = HandleMode::Free;
                    ids.push(s.segments[i].id);
                }
            }
            let ops = path::from_geometry(&desired)?;
            let (rewritten, rewrites) = path::rewrite_bounded(
                &o.d,
                &o.commands,
                &ops,
                &mut || control.check(),
                &mut |len| {
                    resources.charge(
                        2,
                        len.checked_mul(4)
                            .ok_or_else(|| Error("rewrite accounting overflow".into()))?,
                    )
                },
            )?;
            let is_quad = |raw: svgtypes::PathSegment| {
                matches!(
                    raw,
                    svgtypes::PathSegment::Quadratic { .. }
                        | svgtypes::PathSegment::SmoothQuadratic { .. }
                )
            };
            let q_count = o
                .commands
                .iter()
                .filter(|s| matches!(s.raw, svgtypes::PathSegment::Quadratic { .. }))
                .count();
            let t_count = o
                .commands
                .iter()
                .filter(|s| matches!(s.raw, svgtypes::PathSegment::SmoothQuadratic { .. }))
                .count();
            let dependency_rewrites = rewrites
                .iter()
                .filter(|i| !is_quad(o.commands[**i].raw))
                .count();

            patches.push((
                o.d_range
                    .clone()
                    .ok_or_else(|| Error("missing d source range".into()))?,
                rewritten.clone(),
            ));
            if let Some(old) = &o.metadata {
                control.check()?;
                let old_len = self.nodes[o.node]
                    .attributes
                    .iter()
                    .find(|a| {
                        a.namespace.as_deref() == Some(metadata::NS) && a.name == "edit-state"
                    })
                    .map_or(0, |a| a.value.len());
                resources.charge(
                    2,
                    old_len
                        .checked_add(4096)
                        .and_then(|n| n.checked_mul(8))
                        .ok_or_else(|| Error("metadata allocation overflow".into()))?,
                )?;
                let state = metadata::write(*id, &desired, &rewritten, Some(old), None)?;
                // Escape length preflight before allocating the expansion.
                let escaped_len = state
                    .bytes()
                    .try_fold(0usize, |n, b| {
                        n.checked_add(match b {
                            b'&' => 5,
                            b'\"' | b'\'' => 6,
                            b'<' | b'>' => 4,
                            _ => 1,
                        })
                    })
                    .filter(|n| *n <= 1024 * 1024)
                    .ok_or_else(|| Error("converted metadata exceeds attribute budget".into()))?;
                resources.charge(2, state.len() + escaped_len)?;
                patches.push((
                    o.metadata_range
                        .clone()
                        .ok_or_else(|| Error("missing private metadata range".into()))?,
                    xml_escape(&state),
                ));
            }
            let mut search =
                format!("{} {}", id.0, o.xml_id.as_deref().unwrap_or("")).to_lowercase();
            for id in &ids {
                use std::fmt::Write;
                let _ = write!(&mut search, " {}", id.0);
            }
            bound = bound.max(object_bound);
            expected.insert(*id, desired);
            changes.push(QuadraticObjectChange {
                object: *id,
                xml_id: o.xml_id.clone(),
                search,
                materialized_sides: count * 2,
                segments: ids,
                q_count,
                t_count,
                dependency_rewrites,
                private_updated: o.metadata.is_some(),
                bound: object_bound,
            });
        }
        control.check()?;
        let before_sha256 = metadata::fingerprint(&self.source);
        if changes.is_empty() {
            return Ok(QuadraticConversion {
                document: None,
                proposal: QuadraticProposal {
                    operation: "quadratic-degree-elevation-v1",
                    identity_remap: "identity",
                    before_sha256: before_sha256.clone(),
                    after_sha256: before_sha256,
                    epsilon,
                    certified_bound: 0.,
                    objects: changes,
                    resources,
                },
            });
        }
        patches.sort_by_key(|p| p.0.start);
        let mut final_len = self.source.len();
        let mut cursor = 0;
        for (range, value) in &patches {
            if range.start < cursor || range.end > self.source.len() {
                return Err(Error("overlapping conversion source patches".into()));
            }
            cursor = range.end;
            final_len = final_len
                .checked_sub(range.len())
                .and_then(|n| n.checked_add(value.len()))
                .filter(|n| *n <= 32 * 1024 * 1024)
                .ok_or_else(|| Error("converted source budget exceeded".into()))?;
        }
        resources.charge(2, final_len)?;
        let mut source = String::with_capacity(final_len);
        cursor = 0;
        for (range, value) in patches {
            source.push_str(&self.source[cursor..range.start]);
            source.push_str(&value);
            cursor = range.end;
        }
        source.push_str(&self.source[cursor..]);
        control.check()?;
        resources.charge(4, accounting::admit_parser(&source)?)?;
        control.check()?;
        let candidate = Self::parse_reusing(source, Some(self))?;
        control.check()?;
        if candidate.nodes.len() != self.nodes.len()
            || candidate.objects.len() != self.objects.len()
        {
            return Err(Error("conversion changed source hierarchy".into()));
        }
        for (i, (a, b)) in self.nodes.iter().zip(&candidate.nodes).enumerate() {
            if i % 128 == 0 {
                control.check()?;
            }
            if a.name != b.name || a.namespace != b.namespace || a.parent != b.parent {
                return Err(Error("conversion changed element hierarchy".into()));
            }
        }
        for (old, actual) in self.objects.iter().zip(&candidate.objects) {
            control.check()?;
            if old.id != actual.id
                || old.xml_id != actual.xml_id
                || old.fill_rule != actual.fill_rule
                || old.filled != actual.filled
                || old.local_to_document != actual.local_to_document
                || old.nodetypes.codes != actual.nodetypes.codes
            {
                return Err(Error("conversion changed object context".into()));
            }
            if let Some(want) = expected.get(&old.id) {
                if actual.path.as_ref() != Some(want)
                    || actual.has_authoritative_state() != old.has_authoritative_state()
                {
                    return Err(Error(
                        "conversion source/geometry/private authority mismatch".into(),
                    ));
                }
            } else if old.path != actual.path
                || old.d != actual.d
                || old.metadata != actual.metadata
            {
                return Err(Error("conversion changed untargeted geometry".into()));
            }
        }
        let after_sha256 = metadata::fingerprint(&candidate.source);
        control.check()?;
        Ok(QuadraticConversion {
            document: Some(candidate),
            proposal: QuadraticProposal {
                operation: "quadratic-degree-elevation-v1",
                identity_remap: "identity",
                before_sha256,
                after_sha256,
                epsilon,
                certified_bound: bound,
                objects: changes,
                resources,
            },
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn control() -> ConversionControl {
        ConversionControl {
            cancel: ConversionCancel::default(),
            deadline: Instant::now() + std::time::Duration::from_secs(2),
        }
    }
    fn private_doc() -> SvgDocument {
        let d=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path xmlns:b='{}' d='M0 0 C1 0 2 0 3 0 Q6 6 9 0 C10 0 11 0 12 0'/></svg>",metadata::NS)).unwrap();
        let o = &d.objects[0];
        let mut p = o.path.clone().unwrap();
        p.subpaths[0].anchors[1].incoming = HandleMode::Vector;
        p.subpaths[0].anchors[1].outgoing = HandleMode::Automatic;
        p.subpaths[0].anchors[2].incoming = HandleMode::Aligned;
        p.subpaths[0].anchors[2].outgoing = HandleMode::Automatic;
        let raw = metadata::write(o.id, &p, &o.d, None, None).unwrap();
        let mut v: serde_json::Value = serde_json::from_str(&raw).unwrap();
        v["extension"] = serde_json::json!({"number":true});
        v["subpaths"][0]["anchors"][1]["unknown"] = serde_json::json!([{"test":"retained"}]);
        let raw = v
            .to_string()
            .replace("\"number\":true", "\"number\":18446744073709551617");
        SvgDocument::parse(
            d.source
                .replace(" d=", &format!(" b:edit-state='{}' d=", xml_escape(&raw))),
        )
        .unwrap()
    }
    #[test]
    fn accepted_private_nohost_modes_unknown_keys_and_fingerprint_atomic() {
        let d = private_doc();
        let o = &d.objects[0];
        assert!(o.has_authoritative_state());
        let old = o.path.as_ref().unwrap();
        let r = d
            .convert_quadratics(&BTreeSet::from([o.id]), 0.01, &control(), 0)
            .unwrap();
        let n = r.document.unwrap();
        let o = &n.objects[0];
        assert!(o.has_authoritative_state());
        assert_eq!(o.nodetypes.codes, None);
        let p = o.path.as_ref().unwrap();
        assert_eq!(p.subpaths[0].anchors[1].incoming, HandleMode::Vector);
        assert_eq!(p.subpaths[0].anchors[1].outgoing, HandleMode::Free);
        assert_eq!(p.subpaths[0].anchors[2].incoming, HandleMode::Free);
        assert_eq!(p.subpaths[0].anchors[2].outgoing, HandleMode::Automatic);
        assert_eq!(p.subpaths[0].segments[0], old.subpaths[0].segments[0]);
        assert_eq!(p.subpaths[0].segments[2], old.subpaths[0].segments[2]);
        let v = o.metadata.as_ref().unwrap();
        assert_eq!(
            v["subpaths"][0]["anchors"][1]["unknown"][0]["test"],
            "retained"
        );
        assert!(n.source.contains("18446744073709551617"));
        assert_eq!(v["d_sha256"], metadata::fingerprint(&o.d));
    }
    #[test]
    fn full_candidate_nested_json_is_charged_before_prepare() {
        let d = private_doc();
        let r = d
            .convert_quadratics(&BTreeSet::from([d.objects[0].id]), 0.01, &control(), 0)
            .unwrap();
        assert!(r.proposal.resources.parser_scratch > r.proposal.resources.candidate_graph);
        assert!(r.proposal.resources.accounted_peak <= QT_TEMPORARY_LIMIT);
    }
}
