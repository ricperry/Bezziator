// SPDX-License-Identifier: GPL-3.0-or-later
//! Checked, batch topology edits. Node removal uses a bidirectional sampled fit.
use crate::{anchor_motion as motion, curves::Curve, *};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathEdit {
    DeleteSelection,
    DeletePaths,
    DeleteNodes,
    DeleteSegments,
    CollapseHandles,
    Open,
    Close,
    Reverse,
}
#[derive(Clone, Debug)]
pub struct PathEditResult {
    pub path: Path,
    pub origins: BTreeMap<u128, u128>,
    pub reversed: BTreeSet<AnchorId>,
    pub sampled_deviation: f64,
    pub fitted_spans: usize,
}
fn cut(a: &mut Anchor) {
    if a.incoming == HandleMode::Automatic {
        a.incoming = HandleMode::Aligned;
    }
    if a.outgoing == HandleMode::Automatic {
        a.outgoing = HandleMode::Aligned;
    }
    a.symmetrical = false;
}
fn swap(a: &mut Anchor) {
    std::mem::swap(&mut a.incoming, &mut a.outgoing);
}
fn reversed_kind(k: &SegmentKind) -> SegmentKind {
    match *k {
        SegmentKind::Cubic { first, second } => SegmentKind::Cubic {
            first: second,
            second: first,
        },
        SegmentKind::Arc {
            rx,
            ry,
            rotation,
            large,
            sweep,
        } => SegmentKind::Arc {
            rx,
            ry,
            rotation,
            large,
            sweep: !sweep,
        },
        SegmentKind::Close => SegmentKind::Line,
        _ => k.clone(),
    }
}
fn weld_compatible(sub: &Subpath) -> bool {
    let first = &sub.anchors[0];
    let last = sub.anchors.last().unwrap();
    if first.outgoing == HandleMode::Free || last.incoming == HandleMode::Free {
        return true;
    }
    let outgoing = sub.segments.first().and_then(|e| match e.kind {
        SegmentKind::Cubic { first, .. } => Some(first),
        _ => None,
    });
    let incoming = sub.segments.last().and_then(|e| match e.kind {
        SegmentKind::Cubic { second, .. } => Some(second),
        _ => None,
    });
    let (Some(o), Some(i)) = (outgoing, incoming) else {
        return true;
    };
    let a = (o.x - first.point.x, o.y - first.point.y);
    let b = (i.x - last.point.x, i.y - last.point.y);
    let al = a.0.hypot(a.1);
    let bl = b.0.hypot(b.1);
    if al == 0. || bl == 0. {
        return true;
    }
    let a = (a.0 / al, a.1 / al);
    let b = (b.0 / bl, b.1 / bl);
    a.0.is_finite()
        && b.0.is_finite()
        && (a.0 + b.0).abs().max((a.1 + b.1).abs()) <= 256. * f64::EPSILON
}
fn component(sub: &Subpath, nodes: &[usize], edges: &[usize], id: SubpathId) -> Subpath {
    let mut result = Subpath {
        id,
        anchors: nodes.iter().map(|i| sub.anchors[*i].clone()).collect(),
        segments: edges.iter().map(|i| sub.segments[*i].clone()).collect(),
        closed: false,
    };
    for e in &mut result.segments {
        if matches!(e.kind, SegmentKind::Close) {
            e.kind = SegmentKind::Line;
        }
    }
    if let Some(a) = result.anchors.first_mut() {
        cut(a)
    }
    if let Some(a) = result.anchors.last_mut() {
        cut(a)
    }
    result
}
fn split_edges(
    sub: &Subpath,
    removed: &BTreeSet<SegmentId>,
    ids: &mut IdAllocator,
    origins: &mut BTreeMap<u128, u128>,
) -> Result<Vec<Subpath>> {
    if !sub.segments.iter().any(|s| removed.contains(&s.id)) {
        return Ok(vec![sub.clone()]);
    }
    let n = sub.anchors.len();
    let start = if sub.closed {
        (sub.segments
            .iter()
            .position(|s| removed.contains(&s.id))
            .unwrap()
            + 1)
            % n
    } else {
        0
    };
    let mut result = vec![];
    let mut nodes = vec![start];
    let mut edges = vec![];
    let count = if sub.closed { n } else { n.saturating_sub(1) };
    for offset in 0..count {
        let i = (start + offset) % n;
        let next = (i + 1) % n;
        if removed.contains(&sub.segments[i].id) {
            let sid = if result.is_empty() {
                sub.id
            } else {
                SubpathId(ids.allocate()?)
            };
            origins.insert(sid.0, sub.id.0);
            result.push(component(sub, &nodes, &edges, sid));
            nodes = vec![next];
            edges.clear();
        } else {
            edges.push(i);
            nodes.push(next);
        }
    }
    if !sub.closed || !edges.is_empty() || nodes[0] != start {
        let sid = if result.is_empty() {
            sub.id
        } else {
            SubpathId(ids.allocate()?)
        };
        origins.insert(sid.0, sub.id.0);
        result.push(component(sub, &nodes, &edges, sid));
    }
    Ok(result)
}
fn set_control(path: &mut Path, a: AnchorId, side: Side, p: Point<Local>) {
    for sub in &mut path.subpaths {
        for e in &mut sub.segments {
            if let SegmentKind::Cubic { first, second } = &mut e.kind {
                if side == Side::Outgoing && e.start == a {
                    *first = p
                }
                if side == Side::Incoming && e.end == a {
                    *second = p
                }
            }
        }
    }
}
fn manual(
    path: &mut Path,
    moved: &BTreeMap<AnchorId, BTreeSet<Side>>,
    active: Option<Ref>,
) -> Result<()> {
    let mut drivers = BTreeMap::new();
    for sub in &mut path.subpaths {
        for a in &mut sub.anchors {
            if let Some(sides) = moved.get(&a.id) {
                if a.incoming == HandleMode::Automatic {
                    a.incoming = HandleMode::Aligned
                }
                if a.outgoing == HandleMode::Automatic {
                    a.outgoing = HandleMode::Aligned
                }
                if sides.contains(&Side::Incoming) && a.incoming == HandleMode::Vector {
                    a.incoming = HandleMode::Free
                }
                if sides.contains(&Side::Outgoing) && a.outgoing == HandleMode::Vector {
                    a.outgoing = HandleMode::Free
                }
                let driver = match active {
                    Some(Ref::Handle(_, id, side)) if id == a.id && sides.contains(&side) => side,
                    _ => *sides.first().unwrap(),
                };
                drivers.insert(a.id, driver);
            }
        }
    }
    handles::regenerate_affected(path, &drivers, &moved.keys().copied().collect())
}
/// All selected IDs are resolved before editing. Zero tolerance selects the practical auto policy.
// The typed document map, active-driver policy and allocator are explicit command inputs.
#[allow(clippy::too_many_arguments)]
pub fn edit_path(
    object: ObjectId,
    path: &Path,
    selection: &BTreeSet<Ref>,
    active: Option<Ref>,
    action: PathEdit,
    map: Affine<Local, Document>,
    tolerance: f64,
    ids: &mut IdAllocator,
) -> Result<PathEditResult> {
    edit_path_with_work(
        object, path, selection, active, action, map, tolerance, ids, &mut 0,
    )
}
#[allow(clippy::too_many_arguments)]
pub(crate) fn edit_path_with_work(
    object: ObjectId,
    path: &Path,
    selection: &BTreeSet<Ref>,
    active: Option<Ref>,
    action: PathEdit,
    map: Affine<Local, Document>,
    tolerance: f64,
    ids: &mut IdAllocator,
    work: &mut usize,
) -> Result<PathEditResult> {
    path.validate()?;
    finite(&[tolerance])?;
    if tolerance < 0. {
        return Err(Error("Delete fit tolerance must be nonnegative".into()));
    }
    crate::topology::reserve(path, ids)?;
    let mut out = PathEditResult {
        path: path.clone(),
        origins: BTreeMap::new(),
        reversed: BTreeSet::new(),
        sampled_deviation: 0.,
        fitted_spans: 0,
    };
    for sub in &path.subpaths {
        out.origins.insert(sub.id.0, sub.id.0);
        for a in &sub.anchors {
            out.origins.insert(a.id.0, a.id.0);
        }
        for e in &sub.segments {
            out.origins.insert(e.id.0, e.id.0);
        }
    }
    if action == PathEdit::DeletePaths && selection.iter().any(|r| r.object() == object) {
        out.path = Path::default();
        return Ok(out);
    }
    let whole = selection.contains(&Ref::Object(object));
    let owning = |sub: &Subpath| {
        whole
            || selection.iter().any(|r| match *r {
                Ref::Subpath(o, s) => o == object && s == sub.id,
                Ref::Anchor(o, a) | Ref::Handle(o, a, _) => {
                    o == object && sub.anchors.iter().any(|n| n.id == a)
                }
                Ref::Segment(o, s) => o == object && sub.segments.iter().any(|e| e.id == s),
                _ => false,
            })
    };
    if matches!(action, PathEdit::Open | PathEdit::Close | PathEdit::Reverse) {
        for sub in &mut out.path.subpaths {
            if !owning(sub) {
                continue;
            }
            if action == PathEdit::Reverse {
                let n = sub.anchors.len();
                if sub.closed {
                    sub.anchors[1..].reverse()
                } else {
                    sub.anchors.reverse()
                }
                for a in &mut sub.anchors {
                    swap(a);
                    out.reversed.insert(a.id);
                }
                sub.segments.reverse();
                for e in &mut sub.segments {
                    std::mem::swap(&mut e.start, &mut e.end);
                    e.kind = reversed_kind(&e.kind)
                }
                debug_assert_eq!(sub.anchors.len(), n);
            } else if sub.closed && action != PathEdit::Close {
                let mut last = sub.anchors[0].clone();
                last.id = AnchorId(ids.allocate()?);
                out.origins.insert(last.id.0, sub.anchors[0].id.0);
                cut(&mut sub.anchors[0]);
                cut(&mut last);
                if let Some(e) = sub.segments.last_mut() {
                    e.end = last.id;
                    if matches!(e.kind, SegmentKind::Close) {
                        e.kind = SegmentKind::Line
                    }
                }
                sub.anchors.push(last);
                sub.closed = false;
            } else if !sub.closed && action != PathEdit::Open {
                if sub.anchors.len() < 2 {
                    return Err(Error("Close needs at least two nodes".into()));
                }
                let first = sub.anchors[0].id;
                let last = sub.anchors.last().unwrap().id;
                // Compatible seam duplicates (including Open's copy) can be welded without growing a seam.
                if sub.anchors.len() > 1
                    && sub.anchors[0].point == sub.anchors.last().unwrap().point
                    && weld_compatible(sub)
                {
                    let end = sub.anchors.pop().unwrap();
                    sub.segments.last_mut().unwrap().end = first;
                    sub.anchors[0].incoming = end.incoming;
                    cut(&mut sub.anchors[0]);
                } else {
                    cut(&mut sub.anchors[0]);
                    cut(sub.anchors.last_mut().unwrap());
                    sub.segments.push(Segment {
                        id: SegmentId(ids.allocate()?),
                        start: last,
                        end: first,
                        kind: SegmentKind::Line,
                    });
                }
                sub.closed = true;
            }
        }
        out.path.validate()?;
        return Ok(out);
    }
    if action == PathEdit::CollapseHandles {
        let mut wanted = BTreeMap::new();
        let mut moved = BTreeMap::<AnchorId, BTreeSet<Side>>::new();
        for sub in &path.subpaths {
            for e in &sub.segments {
                if let SegmentKind::Cubic { first, second } = e.kind {
                    for (a, side, p) in [
                        (e.start, Side::Outgoing, first),
                        (e.end, Side::Incoming, second),
                    ] {
                        if whole
                            || selection.contains(&Ref::Subpath(object, sub.id))
                            || selection.contains(&Ref::Segment(object, e.id))
                            || selection.contains(&Ref::Anchor(object, a))
                            || selection.contains(&Ref::Handle(object, a, side))
                        {
                            let target = path.anchor(a).unwrap().point;
                            if p != target {
                                wanted.insert((a, side), target);
                                moved.entry(a).or_default().insert(side);
                            }
                        }
                    }
                }
            }
        }
        for ((a, s), p) in &wanted {
            set_control(&mut out.path, *a, *s, *p)
        }
        manual(&mut out.path, &moved, active)?;
        for ((a, s), p) in wanted {
            if handles::handle(&out.path, a, s) != Some(p) {
                return Err(Error("Handle pair constraints prevent collapse".into()));
            }
        }
        out.path.validate()?;
        return Ok(out);
    }
    let mut result = vec![];
    let mut fits = vec![];
    for sub in &path.subpaths {
        if (action == PathEdit::DeletePaths && owning(sub))
            || (action == PathEdit::DeleteSelection
                && (whole || selection.contains(&Ref::Subpath(object, sub.id))))
        {
            continue;
        }
        let edges = sub
            .segments
            .iter()
            .filter(|e| {
                matches!(action, PathEdit::DeleteSelection | PathEdit::DeleteSegments)
                    && selection.contains(&Ref::Segment(object, e.id))
            })
            .map(|e| e.id)
            .collect();
        for piece in split_edges(sub, &edges, ids, &mut out.origins)? {
            let keep = piece
                .anchors
                .iter()
                .enumerate()
                .filter(|(_, a)| {
                    !matches!(action, PathEdit::DeleteNodes | PathEdit::DeleteSelection)
                        || !selection.contains(&Ref::Anchor(object, a.id))
                })
                .map(|(i, _)| i)
                .collect::<Vec<_>>();
            if keep.len() == piece.anchors.len() {
                result.push(piece);
                continue;
            }
            if keep.is_empty() {
                continue;
            }
            let mut next = Subpath {
                id: piece.id,
                anchors: keep.iter().map(|i| piece.anchors[*i].clone()).collect(),
                segments: vec![],
                closed: piece.closed && keep.len() > 1,
            };
            let edge_count = if next.closed {
                keep.len()
            } else {
                keep.len() - 1
            };
            for j in 0..edge_count {
                let a = keep[j];
                let b = keep[(j + 1) % keep.len()];
                let count = if b > a {
                    b - a
                } else {
                    piece.anchors.len() - a + b
                };
                if count == 1 {
                    let mut edge = piece.segments[a].clone();
                    if matches!(edge.kind, SegmentKind::Close)
                        && !(next.closed && j + 1 == edge_count)
                    {
                        edge.kind = SegmentKind::Line
                    }
                    next.segments.push(edge);
                    continue;
                }
                let curves = (0..count)
                    .map(|k| {
                        Curve::from_segment(
                            path,
                            &piece.segments[(a + k) % piece.segments.len()],
                            map,
                        )
                    })
                    .collect::<Result<Vec<_>>>()?;
                let length = curves
                    .iter()
                    .map(|c| motion::length(c, 0.001, work))
                    .collect::<Result<Vec<_>>>()?
                    .iter()
                    .sum::<f64>();
                let tol = if tolerance == 0. {
                    0.01_f64.max(length * 0.1)
                } else {
                    tolerance
                };
                finite(&[tol])?;
                let start = map.point(piece.anchors[a].point)?;
                let end = map.point(piece.anchors[b].point)?;
                let original = Curve::Line(start, end);
                let fit = motion::fit(&curves, start, end, &original, 1., tol, work)?;
                let inverse = map.inverse()?;
                let kind = match &fit {
                    Curve::Line(..) => SegmentKind::Line,
                    Curve::Cubic(p) => SegmentKind::Cubic {
                        first: inverse.point(p[1])?,
                        second: inverse.point(p[2])?,
                    },
                    _ => unreachable!(),
                };
                let edge = Segment {
                    id: SegmentId(ids.allocate()?),
                    start: piece.anchors[a].id,
                    end: piece.anchors[b].id,
                    kind,
                };
                if matches!(edge.kind, SegmentKind::Line) {
                    cut(&mut next.anchors[j]);
                    cut(&mut next.anchors[(j + 1) % keep.len()]);
                }
                fits.push((edge.id, curves, tol));
                next.segments.push(edge);
            }
            if !next.closed {
                if let Some(a) = next.anchors.first_mut() {
                    cut(a)
                }
                if let Some(a) = next.anchors.last_mut() {
                    cut(a)
                }
            }
            result.push(next);
        }
    }
    out.path.subpaths = result;
    out.fitted_spans = fits.len();
    // Manual mode transitions on authored bridge controls; all explicit fit endpoints rechecked.
    let mut moved = BTreeMap::<AnchorId, BTreeSet<Side>>::new();
    let mut wanted = BTreeMap::new();
    let fitted_ids = fits.iter().map(|(id, _, _)| *id).collect::<BTreeSet<_>>();
    for sub in &out.path.subpaths {
        for e in &sub.segments {
            if fitted_ids.contains(&e.id)
                && let SegmentKind::Cubic { first, second } = e.kind
            {
                for (a, s, p) in [
                    (e.start, Side::Outgoing, first),
                    (e.end, Side::Incoming, second),
                ] {
                    moved.entry(a).or_default().insert(s);
                    wanted.insert((a, s), p);
                }
            }
        }
    }
    manual(&mut out.path, &moved, active)?;
    for ((a, s), p) in wanted {
        let q = handles::handle(&out.path, a, s).unwrap();
        let anchor = out.path.anchor(a).unwrap().point;
        let scale = (p.x - anchor.x)
            .abs()
            .max((p.y - anchor.y).abs())
            .max((q.x - anchor.x).abs())
            .max((q.y - anchor.y).abs())
            .max(1.);
        if (p.x - q.x).abs().max((p.y - q.y).abs()) > 256. * f64::EPSILON * scale {
            return Err(Error(
                "Pair constraints conflict with the node deletion fit".into(),
            ));
        }
    }
    let dependent_fit = out
        .path
        .subpaths
        .iter()
        .flat_map(|s| &s.segments)
        .filter(|e| path.segment(e.id).is_some_and(|old| old.kind != e.kind))
        .map(|e| e.id)
        .collect::<BTreeSet<_>>();
    if action == PathEdit::DeleteSelection {
        let collapse=selection.iter().filter(|r|matches!(r,Ref::Handle(_,a,_)if !selection.contains(&Ref::Anchor(object,*a)) && handles::handle(&out.path,*a,match r {Ref::Handle(_,_,side)=>*side,_=>unreachable!()}).is_some())).copied().collect();
        if !BTreeSet::<Ref>::is_empty(&collapse) {
            let remaining = edit_path(
                object,
                &out.path,
                &collapse,
                active,
                PathEdit::CollapseHandles,
                map,
                tolerance,
                ids,
            )?;
            out.path = remaining.path;
        }
    }
    for (id, pieces, tol) in fits {
        let curve = Curve::from_segment(&out.path, out.path.segment(id).unwrap(), map)?;
        let estimate = motion::sampled_deviation(&curve, &pieces, tol, work)?;
        if estimate > tol {
            return Err(Error(format!(
                "Node deletion sampled deviation {estimate:.5} exceeds tolerance {tol:.5}"
            )));
        }
        out.sampled_deviation = out.sampled_deviation.max(estimate);
    }
    // Also check any dependent retained curve changed by native pair constraints.
    for sub in &out.path.subpaths {
        for edge in &sub.segments {
            if dependent_fit.contains(&edge.id)
                && let Some(old) = path.segment(edge.id)
                && old.kind != edge.kind
            {
                let before = Curve::from_segment(path, old, map)?;
                let after = Curve::from_segment(&out.path, edge, map)?;
                let tol = if tolerance == 0. {
                    0.01_f64.max(motion::length(&before, 0.001, work)? * 0.1)
                } else {
                    tolerance
                };
                let d = motion::sampled_deviation(&after, &[before], tol, work)?;
                if d > tol {
                    return Err(Error(
                        "Dependent handle exceeds node deletion fit tolerance".into(),
                    ));
                }
                out.sampled_deviation = out.sampled_deviation.max(d);
            }
        }
    }
    out.path.validate()?;
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_path_and_nonfinite_fit_inputs_fail_without_panics() {
        let invalid = Path {
            subpaths: vec![Subpath {
                id: SubpathId(1),
                anchors: vec![],
                segments: vec![],
                closed: false,
            }],
        };
        let map = Affine::<Local, Document>::identity();
        let mut ids = IdAllocator::default();
        assert!(
            edit_path(
                ObjectId(8),
                &invalid,
                &BTreeSet::new(),
                None,
                PathEdit::Open,
                map,
                0.,
                &mut ids
            )
            .is_err()
        );
        assert!(
            edit_path(
                ObjectId(8),
                &Path::default(),
                &BTreeSet::new(),
                None,
                PathEdit::DeleteNodes,
                map,
                f64::INFINITY,
                &mut ids
            )
            .is_err()
        );
    }
}
