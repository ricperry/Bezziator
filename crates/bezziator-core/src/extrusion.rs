// SPDX-License-Identifier: GPL-3.0-or-later
//! Exact copied contours and line tips for a captured construction Move.
use crate::topology::{PathCopy, reserve, selected_pieces};
use crate::*;
use std::collections::{BTreeMap, BTreeSet};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtrusionKind {
    Chains,
    NodeLines,
}
#[derive(Clone, Debug)]
pub struct ExtrusionCopy {
    pub copy: PathCopy,
    /// Moving IDs in original source-anchor order.
    pub moving: Vec<AnchorId>,
}
fn anchor(
    source: &Anchor,
    reverse: bool,
    ids: &mut IdAllocator,
    origins: &mut BTreeMap<u128, u128>,
) -> Result<Anchor> {
    let mut a = source.clone();
    a.id = AnchorId(ids.allocate()?);
    origins.insert(a.id.0, source.id.0);
    if reverse {
        std::mem::swap(&mut a.incoming, &mut a.outgoing)
    }
    Ok(a)
}
fn edge(
    source: &Segment,
    start: AnchorId,
    end: AnchorId,
    reverse: bool,
    ids: &mut IdAllocator,
    origins: &mut BTreeMap<u128, u128>,
) -> Result<Segment> {
    let id = SegmentId(ids.allocate()?);
    origins.insert(id.0, source.id.0);
    let kind=match source.kind{SegmentKind::Cubic{first,second}=>if reverse{SegmentKind::Cubic{first:second,second:first}}else{SegmentKind::Cubic{first,second}},SegmentKind::Line|SegmentKind::Close=>SegmentKind::Line,_=>return Err(Error("Chain construction supports line/cubic curves; convert quadratic/arc geometry explicitly".into()))};
    Ok(Segment {
        id,
        start,
        end,
        kind,
    })
}
fn bridge(a: &Anchor, b: &Anchor, ids: &mut IdAllocator) -> Result<Segment> {
    Ok(Segment {
        id: SegmentId(ids.allocate()?),
        start: a.id,
        end: b.id,
        kind: SegmentKind::Cubic {
            first: a.point,
            second: b.point,
        },
    })
}
fn corner(a: &mut Anchor, first: bool) {
    a.symmetrical = false;
    a.incoming = if first {
        HandleMode::Vector
    } else {
        HandleMode::Free
    };
    a.outgoing = if first {
        HandleMode::Free
    } else {
        HandleMode::Vector
    };
}
fn subpath(
    origin: SubpathId,
    ids: &mut IdAllocator,
    origins: &mut BTreeMap<u128, u128>,
) -> Result<Subpath> {
    let id = SubpathId(ids.allocate()?);
    origins.insert(id.0, origin.0);
    Ok(Subpath {
        id,
        anchors: vec![],
        segments: vec![],
        closed: false,
    })
}
fn line(
    source: &Anchor,
    origin: SubpathId,
    ids: &mut IdAllocator,
    origins: &mut BTreeMap<u128, u128>,
) -> Result<(Subpath, AnchorId)> {
    let mut s = subpath(origin, ids, origins)?;
    for _ in 0..2 {
        let mut a = anchor(source, false, ids, origins)?;
        a.incoming = HandleMode::Vector;
        a.outgoing = HandleMode::Vector;
        a.symmetrical = false;
        s.anchors.push(a)
    }
    s.segments.push(bridge(&s.anchors[0], &s.anchors[1], ids)?);
    let tip = s.anchors[1].id;
    Ok((s, tip))
}
/// Segment owners contribute exactly their selected edges; only explicit node pairs induce edges.
pub fn extrude_selection(
    object: ObjectId,
    path: &Path,
    selected: &BTreeSet<Ref>,
    kind: ExtrusionKind,
    ids: &mut IdAllocator,
) -> Result<ExtrusionCopy> {
    if selected.contains(&Ref::Object(object)) {
        return Err(Error(
            "Select nodes, curves or subpaths in Edit Mode for this construction".into(),
        ));
    }
    path.validate()?;
    ids.observe(object.0)?;
    reserve(path, ids)?;
    let pieces = selected_pieces(object, path, selected)?;
    let new_object = ObjectId(ids.allocate()?);
    let mut origins = BTreeMap::from([(new_object.0, object.0)]);
    let mut result = Path::default();
    let mut moving_by_source = BTreeMap::new();
    if kind == ExtrusionKind::NodeLines {
        let targets = pieces
            .iter()
            .flat_map(|(_, s)| s.anchors.iter().map(|a| a.id))
            .collect::<BTreeSet<_>>();
        for source in &path.subpaths {
            for a in &source.anchors {
                if targets.contains(&a.id) {
                    let (s, tip) = line(a, source.id, ids, &mut origins)?;
                    moving_by_source.insert(a.id, tip);
                    result.subpaths.push(s);
                }
            }
        }
    } else {
        for (origin, piece) in pieces {
            if piece.segments.iter().any(|s| {
                !matches!(
                    s.kind,
                    SegmentKind::Line | SegmentKind::Cubic { .. } | SegmentKind::Close
                )
            }) {
                return Err(Error("Chain construction supports line/cubic curves; convert quadratic/arc geometry explicitly".into()));
            }
            let n = piece.anchors.len();
            if n == 1 {
                let (s, tip) = line(&piece.anchors[0], origin, ids, &mut origins)?;
                moving_by_source.insert(piece.anchors[0].id, tip);
                result.subpaths.push(s);
                continue;
            }
            if piece.closed {
                for reverse in [false, true] {
                    let mut s = subpath(origin, ids, &mut origins)?;
                    s.closed = true;
                    let order = if reverse {
                        std::iter::once(0).chain((1..n).rev()).collect::<Vec<_>>()
                    } else {
                        (0..n).collect()
                    };
                    for i in &order {
                        let a = anchor(&piece.anchors[*i], reverse, ids, &mut origins)?;
                        if reverse {
                            moving_by_source.insert(piece.anchors[*i].id, a.id);
                        }
                        s.anchors.push(a)
                    }
                    for (i, ordinal) in order.iter().enumerate() {
                        let original = if reverse {
                            &piece.segments[(ordinal + n - 1) % n]
                        } else {
                            &piece.segments[i]
                        };
                        s.segments.push(edge(
                            original,
                            s.anchors[i].id,
                            s.anchors[(i + 1) % n].id,
                            reverse,
                            ids,
                            &mut origins,
                        )?)
                    }
                    result.subpaths.push(s);
                }
            } else {
                let mut s = subpath(origin, ids, &mut origins)?;
                s.closed = true;
                for a in &piece.anchors {
                    s.anchors.push(anchor(a, false, ids, &mut origins)?)
                }
                for a in piece.anchors.iter().rev() {
                    let new = anchor(a, true, ids, &mut origins)?;
                    moving_by_source.insert(a.id, new.id);
                    s.anchors.push(new)
                }
                corner(&mut s.anchors[0], true);
                corner(&mut s.anchors[n - 1], false);
                corner(&mut s.anchors[n], true);
                corner(&mut s.anchors[2 * n - 1], false);
                for i in 0..n - 1 {
                    s.segments.push(edge(
                        &piece.segments[i],
                        s.anchors[i].id,
                        s.anchors[i + 1].id,
                        false,
                        ids,
                        &mut origins,
                    )?)
                }
                s.segments
                    .push(bridge(&s.anchors[n - 1], &s.anchors[n], ids)?);
                for i in 0..n - 1 {
                    s.segments.push(edge(
                        &piece.segments[n - 2 - i],
                        s.anchors[n + i].id,
                        s.anchors[n + i + 1].id,
                        true,
                        ids,
                        &mut origins,
                    )?)
                }
                s.segments
                    .push(bridge(&s.anchors[2 * n - 1], &s.anchors[0], ids)?);
                result.subpaths.push(s);
            }
        }
    }
    result.validate()?;
    let moving = path
        .subpaths
        .iter()
        .flat_map(|s| s.anchors.iter())
        .filter_map(|a| moving_by_source.get(&a.id).copied())
        .collect();
    Ok(ExtrusionCopy {
        copy: PathCopy {
            object: new_object,
            path: result,
            origins,
        },
        moving,
    })
}
