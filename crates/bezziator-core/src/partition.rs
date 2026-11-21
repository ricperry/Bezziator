// SPDX-License-Identifier: GPL-3.0-or-later
//! Edge-preserving node cuts and selected-piece ownership partitioning.
use crate::{
    topology::{PathCopy, reserve, selected_pieces},
    *,
};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Clone, Debug)]
pub struct NodeSplit {
    pub path: Path,
    pub origins: BTreeMap<u128, u128>,
    /// Old boundary -> fresh source-forward/outgoing-side node, in source order.
    pub copies: Vec<(AnchorId, AnchorId)>,
}
fn cut(a: &mut Anchor) {
    if a.incoming == HandleMode::Automatic {
        a.incoming = HandleMode::Aligned
    }
    if a.outgoing == HandleMode::Automatic {
        a.outgoing = HandleMode::Aligned
    }
    a.symmetrical = false;
}
fn identity(path: &Path) -> BTreeMap<u128, u128> {
    let mut map = BTreeMap::new();
    for s in &path.subpaths {
        map.insert(s.id.0, s.id.0);
        for a in &s.anchors {
            map.insert(a.id.0, a.id.0);
        }
        for e in &s.segments {
            map.insert(e.id.0, e.id.0);
        }
    }
    map
}
pub fn split_nodes(
    path: &Path,
    targets: &BTreeSet<AnchorId>,
    ids: &mut IdAllocator,
) -> Result<NodeSplit> {
    path.validate()?;
    reserve(path, ids)?;
    if targets.iter().any(|a| path.anchor(*a).is_none()) {
        return Err(Error("Stale split node".into()));
    }
    let mut out = NodeSplit {
        path: Path::default(),
        origins: identity(path),
        copies: vec![],
    };
    for sub in &path.subpaths {
        let n = sub.anchors.len();
        let cuts = sub
            .anchors
            .iter()
            .enumerate()
            .filter(|(i, a)| targets.contains(&a.id) && (sub.closed || *i > 0 && *i + 1 < n))
            .map(|(i, _)| i)
            .collect::<Vec<_>>();
        if cuts.is_empty() {
            out.path.subpaths.push(sub.clone());
            continue;
        }
        let mut clones = BTreeMap::new();
        for i in &cuts {
            let mut a = sub.anchors[*i].clone();
            let old = a.id;
            a.id = AnchorId(ids.allocate()?);
            cut(&mut a);
            out.origins.insert(a.id.0, old.0);
            out.copies.push((old, a.id));
            clones.insert(*i, a);
        }
        let ranges = if sub.closed {
            cuts.iter()
                .enumerate()
                .map(|(j, start)| {
                    (
                        *start,
                        if j + 1 < cuts.len() {
                            cuts[j + 1]
                        } else {
                            cuts[0] + n
                        },
                    )
                })
                .collect::<Vec<_>>()
        } else {
            let mut bounds = vec![0];
            bounds.extend(cuts.iter().copied());
            bounds.push(n - 1);
            bounds.windows(2).map(|v| (v[0], v[1])).collect()
        };
        for (j, (start, end)) in ranges.into_iter().enumerate() {
            let sid = if j == 0 {
                sub.id
            } else {
                SubpathId(ids.allocate()?)
            };
            out.origins.insert(sid.0, sub.id.0);
            let mut anchors = (start..=end)
                .map(|i| sub.anchors[i % n].clone())
                .collect::<Vec<_>>();
            if let Some(a) = clones.get(&(start % n)) {
                anchors[0] = a.clone();
            }
            if targets.contains(&anchors.last().unwrap().id) {
                cut(anchors.last_mut().unwrap())
            }
            let mut segments = (start..end)
                .map(|i| sub.segments[i % sub.segments.len()].clone())
                .collect::<Vec<_>>();
            for (i, e) in segments.iter_mut().enumerate() {
                e.start = anchors[i].id;
                e.end = anchors[i + 1].id;
                if matches!(e.kind, SegmentKind::Close) {
                    e.kind = SegmentKind::Line
                }
            }
            out.path.subpaths.push(Subpath {
                id: sid,
                anchors,
                segments,
                closed: false,
            });
        }
    }
    out.path.validate()?;
    Ok(out)
}
#[derive(Clone, Debug)]
pub struct Separation {
    pub remaining: Path,
    pub remaining_origins: BTreeMap<u128, u128>,
    pub copy: PathCopy,
    /// Transferred anchor -> fresh coincident twin retained by unselected source edges.
    pub source_twins: BTreeMap<AnchorId, AnchorId>,
}
pub fn separate_parts(
    object: ObjectId,
    path: &Path,
    selected: &BTreeSet<Ref>,
    ids: &mut IdAllocator,
) -> Result<Option<Separation>> {
    path.validate()?;
    ids.observe(object.0)?;
    reserve(path, ids)?;
    if selected.is_empty() {
        return Ok(None);
    }
    let chosen = selected_pieces(object, path, selected)?;
    if chosen.is_empty() {
        return Ok(None);
    }
    let moved = chosen
        .iter()
        .flat_map(|(_, s)| s.anchors.iter().map(|a| a.id))
        .collect::<BTreeSet<_>>();
    let moved_edges = chosen
        .iter()
        .flat_map(|(_, s)| s.segments.iter().map(|e| e.id))
        .collect::<BTreeSet<_>>();
    // A complete selected SVG path already owns its geometry; avoid a rename-only edit.
    if path.subpaths.iter().all(|s| {
        s.anchors.iter().all(|a| moved.contains(&a.id))
            && s.segments.iter().all(|e| moved_edges.contains(&e.id))
    }) {
        return Ok(None);
    }
    let mut unselected = BTreeSet::new();
    for sub in &path.subpaths {
        for a in &sub.anchors {
            if !moved.contains(&a.id) {
                unselected.insert(Ref::Anchor(object, a.id));
            }
        }
        for e in &sub.segments {
            if !moved_edges.contains(&e.id) {
                unselected.insert(Ref::Segment(object, e.id));
            }
        }
    }
    let kept = selected_pieces(object, path, &unselected)?;
    let mut remaining = Path::default();
    let mut origins = identity(path);
    let mut source_twins = BTreeMap::new();
    let mut kept_sids = BTreeSet::new();
    for (origin, mut sub) in kept {
        sub.id = if kept_sids.insert(origin) {
            origin
        } else {
            SubpathId(ids.allocate()?)
        };
        origins.insert(sub.id.0, origin.0);
        for a in &mut sub.anchors {
            if moved.contains(&a.id) {
                let old = a.id;
                let fresh = if let Some(fresh) = source_twins.get(&old) {
                    *fresh
                } else {
                    let fresh = AnchorId(ids.allocate()?);
                    source_twins.insert(old, fresh);
                    fresh
                };
                a.id = fresh;
                origins.insert(fresh.0, old.0);
            }
        }
        for e in &mut sub.segments {
            e.start = source_twins.get(&e.start).copied().unwrap_or(e.start);
            e.end = source_twins.get(&e.end).copied().unwrap_or(e.end);
        }
        remaining.subpaths.push(sub);
    }
    let output_object = ObjectId(ids.allocate()?);
    let mut output = Path::default();
    let mut copied = BTreeMap::from([(output_object.0, object.0)]);
    let mut output_sids = BTreeSet::new();
    for (origin, mut sub) in chosen {
        sub.id = if !kept_sids.contains(&origin) && output_sids.insert(origin) {
            origin
        } else {
            SubpathId(ids.allocate()?)
        };
        copied.insert(sub.id.0, origin.0);
        for a in &sub.anchors {
            copied.insert(a.id.0, a.id.0);
        }
        for e in &sub.segments {
            copied.insert(e.id.0, e.id.0);
        }
        output.subpaths.push(sub);
    }
    remaining.validate()?;
    output.validate()?;
    let mut all = BTreeSet::new();
    for p in [&remaining, &output] {
        for sub in &p.subpaths {
            if !all.insert(sub.id.0) {
                return Err(Error("Separate repeated a subpath identity".into()));
            }
            for a in &sub.anchors {
                if !all.insert(a.id.0) {
                    return Err(Error("Separate repeated a boundary identity".into()));
                }
            }
        }
    }
    Ok(Some(Separation {
        remaining,
        remaining_origins: origins,
        copy: PathCopy {
            object: output_object,
            path: output,
            origins: copied,
        },
        source_twins,
    }))
}
#[cfg(test)]
mod tests {
    use super::*;
    fn path() -> Path {
        Path {
            subpaths: vec![Subpath {
                id: SubpathId(1),
                anchors: [2, 3, 4]
                    .into_iter()
                    .enumerate()
                    .map(|(i, id)| Anchor {
                        id: AnchorId(id),
                        point: Point::new(i as f64 * 20., 0.).unwrap(),
                        incoming: HandleMode::Free,
                        outgoing: HandleMode::Free,
                        symmetrical: false,
                    })
                    .collect(),
                segments: vec![
                    Segment {
                        id: SegmentId(5),
                        start: AnchorId(2),
                        end: AnchorId(3),
                        kind: SegmentKind::Line,
                    },
                    Segment {
                        id: SegmentId(6),
                        start: AnchorId(3),
                        end: AnchorId(4),
                        kind: SegmentKind::Line,
                    },
                    Segment {
                        id: SegmentId(7),
                        start: AnchorId(4),
                        end: AnchorId(2),
                        kind: SegmentKind::Close,
                    },
                ],
                closed: true,
            }],
        }
    }
    #[test]
    fn all_closed_nodes_split_every_edge_once_with_distinct_boundary_ids() {
        let p = path();
        let selected = p.subpaths[0].anchors.iter().map(|a| a.id).collect();
        let result = split_nodes(&p, &selected, &mut IdAllocator::default()).unwrap();
        assert_eq!(result.copies.len(), 3);
        assert_eq!(result.path.subpaths.len(), 3);
        assert!(
            result
                .path
                .subpaths
                .iter()
                .all(|s| !s.closed && s.anchors.len() == 2 && s.segments.len() == 1)
        );
        let edges = result
            .path
            .subpaths
            .iter()
            .flat_map(|s| s.segments.iter().map(|e| e.id))
            .collect::<BTreeSet<_>>();
        assert_eq!(
            edges,
            [SegmentId(5), SegmentId(6), SegmentId(7)]
                .into_iter()
                .collect()
        );
        result.path.validate().unwrap();
        assert!(
            result
                .path
                .subpaths
                .iter()
                .flat_map(|s| &s.segments)
                .all(|e| matches!(e.kind, SegmentKind::Line))
        );
    }
    #[test]
    fn public_noops_and_stale_input_do_not_create_empty_sibling() {
        let p = path();
        let mut ids = IdAllocator::default();
        assert!(
            separate_parts(ObjectId(8), &p, &BTreeSet::new(), &mut ids)
                .unwrap()
                .is_none()
        );
        assert!(
            separate_parts(
                ObjectId(8),
                &p,
                &[Ref::Object(ObjectId(8))].into_iter().collect(),
                &mut ids
            )
            .unwrap()
            .is_none()
        );
        assert!(split_nodes(&p, &[AnchorId(99)].into_iter().collect(), &mut ids).is_err());
    }
}
