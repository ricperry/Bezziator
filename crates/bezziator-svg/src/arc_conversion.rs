// SPDX-License-Identifier: GPL-3.0-or-later
//! Narrow explicit arc conversion through the existing guarded topology patch.
use super::*;
#[derive(Clone, Debug, Default)]
pub struct ArcConversionReport {
    pub arcs: usize,
    pub cubics: usize,
    pub paths: usize,
    pub document_bound: f64,
}
impl SvgDocument {
    pub fn convert_path_arcs(
        &self,
        id: ObjectId,
        tolerance: f64,
    ) -> Result<(Self, ArcConversionReport)> {
        self.check_editable(id, true)?;
        let o = self.object(id)?;
        let original = o
            .path
            .as_ref()
            .ok_or_else(|| Error("Opaque arc target".into()))?;
        let mut desired = original.clone();
        let mut ids = self.allocator.clone();
        let mut report = ArcConversionReport::default();
        for sub in &mut desired.subpaths {
            let mut anchors = Vec::new();
            let mut segments = Vec::new();
            for (index, seg) in sub.segments.iter().enumerate() {
                let mut anchor = sub.anchors[index].clone();
                if !matches!(seg.kind, SegmentKind::Arc { .. }) {
                    anchors.push(anchor);
                    segments.push(seg.clone());
                    continue;
                }
                let converted = bezziator_core::arc_conversion::approximate(
                    original,
                    seg,
                    o.local_to_document,
                    tolerance,
                )?;
                report.arcs += 1;
                report.cubics += converted.pieces.len();
                if report.cubics > 16384 {
                    return Err(Error(
                        "Arc conversion exceeds 16384 cubics per path; increase tolerance".into(),
                    ));
                }
                report.document_bound = report.document_bound.max(converted.document_bound);
                anchor.outgoing = HandleMode::Free;
                anchor.symmetrical = false;
                anchors.push(anchor);
                for (i, c) in converted.pieces.iter().enumerate() {
                    let start = anchors.last().unwrap().id;
                    let end = if i + 1 == converted.pieces.len() {
                        seg.end
                    } else {
                        AnchorId(ids.allocate()?)
                    };
                    segments.push(Segment {
                        id: if i == 0 {
                            seg.id
                        } else {
                            SegmentId(ids.allocate()?)
                        },
                        start,
                        end,
                        kind: SegmentKind::Cubic {
                            first: c[1],
                            second: c[2],
                        },
                    });
                    if i + 1 != converted.pieces.len() {
                        anchors.push(Anchor {
                            id: end,
                            point: c[3],
                            incoming: HandleMode::Free,
                            outgoing: HandleMode::Free,
                            symmetrical: false,
                        });
                    }
                }
            }
            if !sub.closed {
                anchors.push(sub.anchors.last().unwrap().clone());
            }
            for seg in &sub.segments {
                if matches!(seg.kind, SegmentKind::Arc { .. }) {
                    let anchor = anchors.iter_mut().find(|a| a.id == seg.end).unwrap();
                    anchor.incoming = HandleMode::Free;
                    anchor.symmetrical = false;
                }
            }
            sub.anchors = anchors;
            sub.segments = segments;
        }
        if report.arcs == 0 {
            return Ok((self.clone(), report));
        }
        report.paths = 1;
        let candidate =
            self.replace_geometry_inner(id, &desired, true, None, Some(TopologyPatch::Editing))?;
        Ok((candidate, report))
    }
}
