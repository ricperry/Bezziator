// SPDX-License-Identifier: GPL-3.0-or-later
//! Checked topology joins compose existing geometry/removal patches in one parse.
use super::*;
use bezziator_core::connection::{Connection, MeanMerge};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
const ROOT: &[&str] = &["v", "path_id", "d_sha256", "nodetypes_sha256", "subpaths"];
const SUB: &[&str] = &["id", "closed", "anchors", "segments"];
const ANCHOR: &[&str] = &["id", "in", "out", "symmetrical"];
fn unknown(values: &[&Value], known: &[&str]) -> Result<Value> {
    let mut out = Map::new();
    for value in values {
        if let Some(map) = value.as_object() {
            for (k, v) in map {
                if known.contains(&k.as_str()) {
                    continue;
                }
                if out.get(k).is_some_and(|old| old != v) {
                    return Err(Error(format!(
                        "Conflicting opaque metadata key {k}; source unchanged"
                    )));
                }
                out.insert(k.clone(), v.clone());
            }
        }
    }
    Ok(Value::Object(out))
}
fn records<'a>(values: &[&'a Value], key: &str) -> BTreeMap<u128, &'a Value> {
    values
        .iter()
        .flat_map(|v| v.get(key).and_then(Value::as_array).into_iter().flatten())
        .filter_map(|v| {
            v.get("id")
                .and_then(Value::as_str)
                .and_then(|id| u128::from_str_radix(id, 16).ok())
                .map(|id| (id, v))
        })
        .collect()
}
fn extras(
    values: &[&Value],
    desired: &Path,
    all_paths: &[&Path],
    sub_sources: &BTreeMap<SubpathId, Vec<SubpathId>>,
    merges: &BTreeMap<AnchorId, Vec<AnchorId>>,
) -> Result<Option<Value>> {
    if values.is_empty() {
        return Ok(None);
    }
    let subs = records(values, "subpaths");
    let all_subs = subs.values().copied().collect::<Vec<_>>();
    let anchors = records(&all_subs, "anchors");
    let segments = records(&all_subs, "segments");
    let retained = all_paths
        .iter()
        .flat_map(|p| p.subpaths.iter())
        .flat_map(|s| s.segments.iter().map(|e| e.id.0))
        .collect::<BTreeSet<_>>();
    for (id, v) in &segments {
        if !retained.contains(id) && !unknown(&[v], &["id"])?.as_object().unwrap().is_empty() {
            return Err(Error(
                "Retired connection/merge edge has opaque metadata; source unchanged".into(),
            ));
        }
    }
    let mut root = unknown(values, ROOT)?;
    let mut output = vec![];
    for sub in &desired.subpaths {
        let sources = sub_sources
            .get(&sub.id)
            .cloned()
            .unwrap_or_else(|| vec![sub.id]);
        let old = sources
            .iter()
            .filter_map(|id| subs.get(&id.0).copied())
            .collect::<Vec<_>>();
        let mut v = unknown(&old, SUB)?;
        v["id"] = format!("{:032x}", sub.id.0).into();
        v["anchors"] = Value::Array(
            sub.anchors
                .iter()
                .map(|a| {
                    let source = merges.get(&a.id).cloned().unwrap_or_else(|| vec![a.id]);
                    let old = source
                        .iter()
                        .filter_map(|id| anchors.get(&id.0).copied())
                        .collect::<Vec<_>>();
                    let mut v = unknown(&old, ANCHOR)?;
                    v["id"] = format!("{:032x}", a.id.0).into();
                    Ok(v)
                })
                .collect::<Result<Vec<_>>>()?,
        );
        v["segments"] = Value::Array(
            sub.segments
                .iter()
                .map(|e| {
                    let mut v = unknown(
                        &segments
                            .get(&e.id.0)
                            .copied()
                            .into_iter()
                            .collect::<Vec<_>>(),
                        &["id"],
                    )?;
                    v["id"] = format!("{:032x}", e.id.0).into();
                    Ok(v)
                })
                .collect::<Result<Vec<_>>>()?,
        );
        output.push(v);
    }
    root["subpaths"] = Value::Array(output);
    Ok(Some(root))
}
fn compatible(doc: &SvgDocument, a: &BoundPath, b: &BoundPath) -> Result<()> {
    let first = &doc.nodes[a.node];
    let second = &doc.nodes[b.node];
    if first.parent != second.parent {
        return Err(Error(
            "Cross-object join needs the same SVG parent/style context".into(),
        ));
    }
    let attributes = |n: &SourceNode| {
        n.attributes
            .iter()
            .filter(|v| {
                !((v.namespace.is_none() && matches!(v.name.as_str(), "id" | "d" | "transform"))
                    || (v.namespace.as_deref() == Some(metadata::NS) && v.name == "edit-state")
                    || (v.namespace.as_deref() == Some(SODIPODI_NS) && v.name == "nodetypes"))
            })
            .map(|v| ((v.namespace.clone(), v.name.clone()), v.value.clone()))
            .collect::<BTreeMap<_, _>>()
    };
    if attributes(first) != attributes(second) {
        return Err(Error("Cross-object join needs matching SVG attributes/styles; no style is silently discarded".into()));
    }
    check_reownership_context(doc, a, b)
}
pub(super) fn check_reownership_context(
    doc: &SvgDocument,
    a: &BoundPath,
    b: &BoundPath,
) -> Result<()> {
    let mut contexts = BTreeSet::new();
    for index in [a.node, b.node] {
        let mut next = Some(index);
        while let Some(i) = next {
            contexts.insert(i);
            next = doc.nodes[i].parent;
        }
    }
    for index in contexts {
        let n = &doc.nodes[index];
        for attr in &n.attributes {
            let value = attr.value.to_ascii_lowercase();
            if value.contains("url(")
                || attr.name == "href"
                || attr.name == "pathLength"
                || attr.namespace.as_deref() == Some("http://www.w3.org/XML/1998/namespace")
                    && attr.name == "id"
                    && (index == a.node || index == b.node)
            {
                return Err(Error(
                    "Resource/identity-dependent attributes block moving path ownership".into(),
                ));
            }
            let unsafe_property = |name: &str, v: &str| {
                matches!(name, "opacity" | "fill-opacity" | "stroke-opacity")
                    && v.trim().parse::<f64>().ok() != Some(1.)
                    || matches!(name, "filter" | "mask" | "clip-path" | "vector-effect")
                        && v.trim() != "none"
                    || name == "mix-blend-mode" && v.trim() != "normal"
                    || matches!(name, "fill" | "stroke")
                        && (v
                            .trim()
                            .parse::<svgtypes::Color>()
                            .is_ok_and(|color| color.alpha < 255)
                            || v.contains("var(")
                            || v.contains("context-")
                            || v.contains("currentcolor")
                            || v.contains("rgba(")
                            || v.contains("hsla(")
                            || v.contains('/'))
            };
            if unsafe_property(&attr.name, &value)
                || attr.name == "style"
                    && value
                        .split(';')
                        .filter_map(|v| v.split_once(':'))
                        .any(|(k, v)| unsafe_property(k.trim(), v))
            {
                return Err(Error(
                    "Compositing/effect-dependent style blocks moving path ownership".into(),
                ));
            }
        }
    }
    Ok(())
}
#[derive(Clone, Debug)]
pub struct EndpointJoin {
    pub object: ObjectId,
    pub subpath: SubpathId,
    pub connection: SegmentId,
    pub donor: ObjectId,
    pub moved: BTreeSet<AnchorId>,
    pub moved_segments: BTreeSet<SegmentId>,
    pub donor_subpath: SubpathId,
    pub reversed: BTreeSet<AnchorId>,
    pub recipient_style: bool,
}
impl SvgDocument {
    pub fn connect_endpoints(
        &self,
        first: (ObjectId, AnchorId),
        second: (ObjectId, AnchorId),
    ) -> Result<(Self, EndpointJoin)> {
        if first == second {
            return Err(Error("Select two distinct endpoints".into()));
        }
        for id in [first.0, second.0] {
            self.check_editable(id, true)?;
            self.object(id)?.local_to_document.inverse()?;
        }
        let a = self.object(first.0)?;
        let b = self.object(second.0)?;
        let ap = a
            .path
            .as_ref()
            .ok_or_else(|| Error("Opaque endpoint path".into()))?;
        let bp = b
            .path
            .as_ref()
            .ok_or_else(|| Error("Opaque endpoint path".into()))?;
        let left = ap
            .subpaths
            .iter()
            .find(|s| s.anchors.iter().any(|a| a.id == first.1))
            .ok_or_else(|| Error("Stale first endpoint".into()))?;
        let right = bp
            .subpaths
            .iter()
            .find(|s| s.anchors.iter().any(|a| a.id == second.1))
            .ok_or_else(|| Error("Stale second endpoint".into()))?;
        let cross = first.0 != second.0;
        if cross {
            compatible(self, a, b)?;
        }
        let rebase = b.local_to_document.then(a.local_to_document.inverse()?)?;
        let Connection {
            subpath,
            reversed,
            edge,
        } = bezziator_core::connection::connect(
            left,
            first.1,
            right,
            second.1,
            if cross { rebase } else { Affine::identity() },
            &mut self.allocator.clone(),
        )?;
        let mut desired = ap.clone();
        desired.subpaths = ap
            .subpaths
            .iter()
            .filter_map(|s| {
                if s.id == left.id {
                    Some(subpath.clone())
                } else if !cross && s.id == right.id {
                    None
                } else {
                    Some(s.clone())
                }
            })
            .collect();
        let mut remaining = bp.clone();
        if cross {
            remaining.subpaths.retain(|s| s.id != right.id)
        }
        let values = [a.metadata.as_ref(), b.metadata.as_ref().filter(|_| cross)]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
        let all = if cross {
            vec![&desired, &remaining]
        } else {
            vec![&desired]
        };
        let sources = BTreeMap::from([(
            left.id,
            if left.id == right.id {
                vec![left.id]
            } else {
                vec![left.id, right.id]
            },
        )]);
        let state = extras(&values, &desired, &all, &sources, &BTreeMap::new())?;
        let mut prepared = self.clone();
        prepared
            .objects
            .iter_mut()
            .find(|o| o.id == a.id)
            .unwrap()
            .metadata = state;
        let mut patches = prepared
            .geometry_patch(a.id, &desired, true, None, Some(TopologyPatch::Editing))?
            .patches;
        let mut order = (0..self.objects.len()).map(Some).collect::<Vec<_>>();
        if cross {
            // Guard incoming references before changing which geometry the donor SVG ID owns.
            let removal = self.removal_patch(&[b.id].into_iter().collect())?;
            if remaining.subpaths.is_empty() {
                if self.nodes.iter().any(|n| {
                    n.range.start > self.nodes[b.node].range.start
                        && n.range.end <= self.nodes[b.node].range.end
                }) {
                    return Err(Error(
                        "Cannot retire a donor path with opaque child payloads".into(),
                    ));
                }
                patches.extend(removal.patches);
                order = removal.order;
            } else {
                patches.extend(
                    self.geometry_patch(
                        b.id,
                        &remaining,
                        true,
                        None,
                        Some(TopologyPatch::Editing),
                    )?
                    .patches,
                );
            }
            // Proven transfer only: donor IDs absent from its candidate cannot collide with
            // the receiving authority. Keep the general parser collision policy unchanged.
            prepared
                .objects
                .iter_mut()
                .find(|o| o.id == b.id)
                .unwrap()
                .path = Some(remaining.clone());
        }
        let candidate = prepared.patch_ordered(patches, Some(&order))?;
        for old in &self.objects {
            if cross && old.id == b.id && remaining.subpaths.is_empty() {
                continue;
            }
            let expected = if old.id == a.id {
                Some(&desired)
            } else if cross && old.id == b.id {
                Some(&remaining)
            } else {
                old.path.as_ref()
            };
            let actual = candidate.object(old.id)?;
            if actual.path.as_ref() != expected
                || actual.local_to_document != old.local_to_document
                || ((old.id == a.id || cross && old.id == b.id)
                    && !actual.has_authoritative_state())
            {
                return Err(Error(
                    "Endpoint join source/geometry/identity mismatch".into(),
                ));
            }
        }
        // Document-space correspondence, using component extent rather than world origin.
        if cross {
            let reference = b.local_to_document.point(right.anchors[0].point)?;
            let scale = right
                .anchors
                .iter()
                .map(|p| {
                    b.local_to_document
                        .point(p.point)
                        .map(|p| (p.x - reference.x).abs().max((p.y - reference.y).abs()))
                })
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .fold(1., f64::max);
            for old in &right.anchors {
                let new = desired.anchor(old.id).unwrap();
                let p = b.local_to_document.point(old.point)?;
                let q = a.local_to_document.point(new.point)?;
                if (p.x - q.x).abs().max((p.y - q.y).abs()) > 256. * f64::EPSILON * scale {
                    return Err(Error(
                        "Recipient coordinates cannot preserve donor points at this precision"
                            .into(),
                    ));
                }
                for side in [Side::Incoming, Side::Outgoing] {
                    if let Some(control) = handles::handle(bp, old.id, side) {
                        let expected = b.local_to_document.point(control)?;
                        let actual_side = if reversed.contains(&old.id) {
                            if side == Side::Incoming {
                                Side::Outgoing
                            } else {
                                Side::Incoming
                            }
                        } else {
                            side
                        };
                        let actual = a
                            .local_to_document
                            .point(handles::handle(&desired, old.id, actual_side).unwrap())?;
                        if (expected.x - actual.x)
                            .abs()
                            .max((expected.y - actual.y).abs())
                            > 256. * f64::EPSILON * scale
                        {
                            return Err(Error("Recipient coordinates cannot preserve donor controls at this precision".into()));
                        }
                    }
                }
            }
        }
        Ok((
            candidate,
            EndpointJoin {
                object: a.id,
                subpath: left.id,
                connection: edge,
                donor: b.id,
                moved: if cross {
                    right.anchors.iter().map(|a| a.id).collect()
                } else {
                    BTreeSet::new()
                },
                moved_segments: if cross {
                    right.segments.iter().map(|s| s.id).collect()
                } else {
                    BTreeSet::new()
                },
                donor_subpath: right.id,
                reversed,
                recipient_style: cross,
            },
        ))
    }
    pub fn merge_nodes_at_mean(
        &self,
        id: ObjectId,
        nodes: &BTreeSet<AnchorId>,
        active: Option<AnchorId>,
    ) -> Result<(Self, MeanMerge)> {
        self.check_editable(id, true)?;
        let o = self.object(id)?;
        let path = o
            .path
            .as_ref()
            .ok_or_else(|| Error("Opaque merge path".into()))?;
        let result = bezziator_core::connection::mean_merge(
            path,
            nodes,
            active,
            o.local_to_document,
            &mut self.allocator.clone(),
        )?;
        if result.groups.is_empty() {
            return Ok((self.clone(), result));
        }
        let merges = result
            .groups
            .iter()
            .map(|g| (g.survivor, g.members.iter().copied().collect()))
            .collect();
        let old = o.metadata.as_ref().into_iter().collect::<Vec<_>>();
        let state = extras(
            &old,
            &result.path,
            &[&result.path],
            &BTreeMap::new(),
            &merges,
        )?;
        let mut prepared = self.clone();
        prepared
            .objects
            .iter_mut()
            .find(|o| o.id == id)
            .unwrap()
            .metadata = state;
        let candidate = prepared.replace_geometry_inner(
            id,
            &result.path,
            true,
            None,
            Some(TopologyPatch::Editing),
        )?;
        Ok((candidate, result))
    }
}
