// SPDX-License-Identifier: GPL-3.0-or-later
//! Selected path pieces and endpoint growth; no XML, widgets or history.
use crate::*;
use std::collections::{BTreeMap, BTreeSet};
#[derive(Clone, Debug)]
pub struct PathCopy {
    pub object: ObjectId,
    pub path: Path,
    /// New identity -> corresponding original identity (including split subpaths).
    pub origins: BTreeMap<u128, u128>,
}
/// Higher ownership dominates. Segment runs and node-induced edges preserve source orientation.
pub fn duplicate_parts(
    object: ObjectId,
    path: &Path,
    selected: &BTreeSet<Ref>,
    ids: &mut IdAllocator,
) -> Result<PathCopy> {
    path.validate()?;
    ids.observe(object.0)?;
    reserve(path, ids)?;
    let pieces = selected_pieces(object, path, selected)?;
    let new_object = ObjectId(ids.allocate()?);
    let mut origins = BTreeMap::from([(new_object.0, object.0)]);
    let mut output = Path::default();
    for (origin, mut piece) in pieces {
        piece.id = SubpathId(ids.allocate()?);
        origins.insert(piece.id.0, origin.0);
        let mut map = BTreeMap::new();
        for a in &mut piece.anchors {
            let old = a.id;
            a.id = AnchorId(ids.allocate()?);
            map.insert(old, a.id);
            origins.insert(a.id.0, old.0);
        }
        for s in &mut piece.segments {
            let old = s.id;
            s.id = SegmentId(ids.allocate()?);
            origins.insert(s.id.0, old.0);
            s.start = map[&s.start];
            s.end = map[&s.end];
        }
        output.subpaths.push(piece);
    }
    output.validate()?;
    Ok(PathCopy {
        object: new_object,
        path: output,
        origins,
    })
}
/// Resolve ownership into source-identity subpaths/runs and uncovered single nodes.
/// Handles must be covered by a selected node or curve; callers can explicitly
/// normalize actual handles to their owning anchors for topology commands.
pub fn selected_pieces(
    object: ObjectId,
    path: &Path,
    selected: &BTreeSet<Ref>,
) -> Result<Vec<(SubpathId, Subpath)>> {
    path.validate()?;
    let mut known = BTreeSet::from([Ref::Object(object)]);
    for s in &path.subpaths {
        known.insert(Ref::Subpath(object, s.id));
        for a in &s.anchors {
            known.insert(Ref::Anchor(object, a.id));
        }
        for edge in &s.segments {
            known.insert(Ref::Segment(object, edge.id));
            if matches!(edge.kind, SegmentKind::Cubic { .. }) {
                known.insert(Ref::Handle(object, edge.start, Side::Outgoing));
                known.insert(Ref::Handle(object, edge.end, Side::Incoming));
            }
        }
    }
    if selected
        .iter()
        .any(|r| r.object() == object && !known.contains(r))
    {
        return Err(Error("stale duplicate target".into()));
    }
    let whole = selected.contains(&Ref::Object(object));
    let mut pieces = Vec::<(SubpathId, Subpath)>::new();
    for sub in &path.subpaths {
        let piece_start = pieces.len();
        if whole || selected.contains(&Ref::Subpath(object, sub.id)) {
            pieces.push((sub.id, sub.clone()));
            continue;
        }
        let nodes = sub
            .anchors
            .iter()
            .map(|a| selected.contains(&Ref::Anchor(object, a.id)))
            .collect::<Vec<_>>();
        let edges = sub
            .segments
            .iter()
            .enumerate()
            .map(|(i, s)| {
                selected.contains(&Ref::Segment(object, s.id))
                    || nodes[i] && nodes[(i + 1) % nodes.len()]
            })
            .collect::<Vec<_>>();
        if !edges.is_empty() && edges.iter().all(|b| *b) {
            pieces.push((sub.id, sub.clone()));
            continue;
        }
        let n = edges.len();
        let mut used = BTreeSet::<usize>::new();
        let mut runs = Vec::new();
        for start in 0..n {
            if !edges[start]
                || start > 0 && edges[start - 1]
                || start == 0 && sub.closed && edges[n - 1]
            {
                continue;
            }
            let mut run = vec![];
            let mut i = start;
            while edges[i] {
                run.push(i);
                i += 1;
                if i == n {
                    if sub.closed { i = 0 } else { break }
                }
                if i == start {
                    break;
                }
            }
            runs.push(run);
        }
        runs.sort_by_key(|r| *r.iter().min().unwrap());
        for run in runs {
            let first = run[0];
            let mut ordinals = vec![first];
            ordinals.extend(run.iter().map(|i| (i + 1) % sub.anchors.len()));
            used.extend(ordinals.iter().copied());
            let mut anchors = ordinals
                .iter()
                .map(|i| sub.anchors[*i].clone())
                .collect::<Vec<_>>();
            // A newly cut pair has no opposite serialized control. Keep the copied curve;
            // retire only the generated/pair semantics that depended on the missing edge.
            if first > 0 || sub.closed {
                cut_endpoint(&mut anchors[0]);
            }
            let last = *ordinals.last().unwrap();
            if last + 1 < sub.anchors.len() || sub.closed {
                cut_endpoint(anchors.last_mut().unwrap());
            }
            let segments = run
                .iter()
                .map(|i| {
                    let mut s = sub.segments[*i].clone();
                    if matches!(s.kind, SegmentKind::Close) {
                        s.kind = SegmentKind::Line;
                    }
                    s
                })
                .collect();
            pieces.push((
                sub.id,
                Subpath {
                    id: sub.id,
                    anchors,
                    segments,
                    closed: false,
                },
            ));
        }
        for (i, a) in sub.anchors.iter().enumerate() {
            if nodes[i] && !used.contains(&i) {
                let mut a = a.clone();
                if sub.anchors.len() > 1 {
                    cut_endpoint(&mut a)
                }
                pieces.push((
                    sub.id,
                    Subpath {
                        id: sub.id,
                        anchors: vec![a],
                        segments: vec![],
                        closed: false,
                    },
                ));
            }
        }
        let positions = sub
            .anchors
            .iter()
            .enumerate()
            .map(|(i, a)| (a.id, i))
            .collect::<BTreeMap<_, _>>();
        pieces[piece_start..]
            .sort_by_cached_key(|(_, piece)| piece.anchors.iter().map(|a| positions[&a.id]).min());
    }
    let mut covered = BTreeSet::new();
    for (_, p) in &pieces {
        for edge in &p.segments {
            if matches!(edge.kind, SegmentKind::Cubic { .. }) {
                covered.insert(Ref::Handle(object, edge.start, Side::Outgoing));
                covered.insert(Ref::Handle(object, edge.end, Side::Incoming));
            }
        }
    }
    for r in selected {
        if let Ref::Handle(id, a, _) = *r
            && id == object
            && !covered.contains(r)
            && !selected.contains(&Ref::Anchor(object, a))
        {
            return Err(Error(
                "Selected handle has no owning copied node/curve; select its node or segment"
                    .into(),
            ));
        }
    }
    if pieces.is_empty() {
        return Err(Error(
            "Select objects, subpaths, segments or nodes; handles alone have no duplicate topology"
                .into(),
        ));
    }
    Ok(pieces)
}
fn cut_endpoint(a: &mut Anchor) {
    if a.incoming == HandleMode::Automatic {
        a.incoming = HandleMode::Aligned
    }
    if a.outgoing == HandleMode::Automatic {
        a.outgoing = HandleMode::Aligned
    }
    a.symmetrical = false;
}
/// Endpoint IDs are resolved before mutation. A singleton grows once in source-forward direction.
pub fn extrude_endpoints(
    path: &Path,
    targets: &BTreeSet<AnchorId>,
    ids: &mut IdAllocator,
) -> Result<(Path, Vec<AnchorId>)> {
    path.validate()?;
    reserve(path, ids)?;
    let mut result = path.clone();
    let mut found = BTreeSet::new();
    let mut added = vec![];
    for sub in &mut result.subpaths {
        let first = sub.anchors[0].id;
        let last = sub.anchors.last().unwrap().id;
        let front = targets.contains(&first) && sub.anchors.len() > 1;
        let back = targets.contains(&last);
        if !front && !back {
            continue;
        }
        if sub.closed
            || sub
                .segments
                .iter()
                .any(|s| !matches!(s.kind, SegmentKind::Line | SegmentKind::Cubic { .. }))
        {
            return Err(Error("Extrude requires open line/cubic endpoints".into()));
        }
        if front {
            let old = sub.anchors[0].clone();
            let a = AnchorId(ids.allocate()?);
            let segment = Segment {
                id: SegmentId(ids.allocate()?),
                start: a,
                end: old.id,
                kind: SegmentKind::Cubic {
                    first: old.point,
                    second: old.point,
                },
            };
            sub.anchors[0].incoming = HandleMode::Vector;
            sub.anchors[0].symmetrical = false;
            sub.anchors.insert(
                0,
                Anchor {
                    id: a,
                    point: old.point,
                    incoming: HandleMode::Vector,
                    outgoing: HandleMode::Vector,
                    symmetrical: false,
                },
            );
            sub.segments.insert(0, segment);
            added.push(a);
            found.insert(first);
        }
        if back {
            let old = sub.anchors.last().unwrap().clone();
            let a = AnchorId(ids.allocate()?);
            sub.anchors.last_mut().unwrap().outgoing = HandleMode::Vector;
            sub.anchors.last_mut().unwrap().symmetrical = false;
            sub.anchors.push(Anchor {
                id: a,
                point: old.point,
                incoming: HandleMode::Vector,
                outgoing: HandleMode::Vector,
                symmetrical: false,
            });
            sub.segments.push(Segment {
                id: SegmentId(ids.allocate()?),
                start: old.id,
                end: a,
                kind: SegmentKind::Cubic {
                    first: old.point,
                    second: old.point,
                },
            });
            added.push(a);
            found.insert(last);
        }
    }
    if &found != targets {
        return Err(Error("Select only open endpoint nodes for E; chain-strip and disconnected-node extrusion are separate tools".into()));
    }
    result.validate()?;
    Ok((result, added))
}

pub(crate) fn reserve(path: &Path, ids: &mut IdAllocator) -> Result<()> {
    for s in &path.subpaths {
        ids.observe(s.id.0)?;
        for a in &s.anchors {
            ids.observe(a.id.0)?
        }
        for edge in &s.segments {
            ids.observe(edge.id.0)?
        }
    }
    Ok(())
}
