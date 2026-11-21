// SPDX-License-Identifier: GPL-3.0-or-later
//! Captured-slot exact subdivision and bounded sampled simplification.
use crate::{
    anchor_motion as motion,
    curves::Curve,
    path_edit::{PathEdit, edit_path_with_work},
    *,
};
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};
pub const MAX_SUBDIVISION_NODES: usize = 64;
pub const MAX_GENERATED_NODES: usize = 65_536;
#[derive(Clone, Debug, Default)]
pub struct SplitSlots {
    pub nodes: Vec<AnchorId>,
    pub children: Vec<SegmentId>,
}
pub type SubdivisionSlots = BTreeMap<SegmentId, SplitSlots>;
/// The allocator must already observe all identities of the captured document.
/// Retain this pool and allocator across previews, including unsuccessful updates.
pub fn grow_slots(
    edges: &[SegmentId],
    count: usize,
    slots: &mut SubdivisionSlots,
    ids: &mut IdAllocator,
) -> Result<()> {
    if !(1..=MAX_SUBDIVISION_NODES).contains(&count) {
        return Err(Error("Subdivision needs 1–64 new nodes per segment".into()));
    }
    if edges
        .len()
        .checked_mul(count)
        .is_none_or(|n| n > MAX_GENERATED_NODES)
    {
        return Err(Error("Subdivision generated-node limit reached".into()));
    }
    for edge in edges {
        let slot = slots.entry(*edge).or_default();
        while slot.nodes.len() < count {
            slot.nodes.push(AnchorId(ids.allocate()?));
            slot.children.push(SegmentId(ids.allocate()?));
        }
    }
    Ok(())
}
fn lerp(a: Point<Local>, b: Point<Local>, t: f64) -> Result<Point<Local>> {
    Point::new(a.x * (1. - t) + b.x * t, a.y * (1. - t) + b.y * t)
}
fn split(
    kind: &SegmentKind,
    start: Point<Local>,
    end: Point<Local>,
    t: f64,
) -> Result<(SegmentKind, Point<Local>, SegmentKind)> {
    Ok(match *kind {
        SegmentKind::Line | SegmentKind::Close => {
            let p = lerp(start, end, t)?;
            (SegmentKind::Line, p, SegmentKind::Line)
        }
        SegmentKind::Quadratic { control } => {
            let a = lerp(start, control, t)?;
            let b = lerp(control, end, t)?;
            let p = lerp(a, b, t)?;
            (
                SegmentKind::Quadratic { control: a },
                p,
                SegmentKind::Quadratic { control: b },
            )
        }
        SegmentKind::Cubic { first, second } => {
            let (a, b) = motion::split(
                &Curve::Cubic([start.cast(), first.cast(), second.cast(), end.cast()]),
                t,
            )?;
            let (Curve::Cubic(a), Curve::Cubic(b)) = (a, b) else {
                unreachable!()
            };
            (
                SegmentKind::Cubic {
                    first: a[1].cast(),
                    second: a[2].cast(),
                },
                a[3].cast(),
                SegmentKind::Cubic {
                    first: b[1].cast(),
                    second: b[2].cast(),
                },
            )
        }
        SegmentKind::Arc { .. } => {
            return Err(Error(
                "Subdivide supports Line/Quadratic/Cubic; arcs require explicit conversion".into(),
            ));
        }
    })
}
pub fn subdivide(
    path: &Path,
    targets: &BTreeSet<SegmentId>,
    count: usize,
    slots: &SubdivisionSlots,
) -> Result<Path> {
    path.validate()?;
    if !(1..=64).contains(&count) {
        return Err(Error("Subdivision needs 1–64 new nodes per segment".into()));
    }
    if targets.iter().any(|id| path.segment(*id).is_none()) {
        return Err(Error("Stale subdivision segment".into()));
    }
    let mut result = path.clone();
    let mut touched = BTreeMap::<AnchorId, BTreeSet<Side>>::new();
    for sub in &mut result.subpaths {
        let old = sub.clone();
        sub.anchors.clear();
        sub.segments.clear();
        sub.anchors.push(old.anchors[0].clone());
        for (i, edge) in old.segments.iter().enumerate() {
            let start = old.anchors[i].point;
            let end = old.anchors[(i + 1) % old.anchors.len()].point;
            if !targets.contains(&edge.id) {
                sub.segments.push(edge.clone());
                if i + 1 < old.anchors.len() {
                    sub.anchors.push(old.anchors[i + 1].clone());
                }
                continue;
            }
            let slot = slots
                .get(&edge.id)
                .filter(|s| s.nodes.len() >= count && s.children.len() >= count)
                .ok_or_else(|| Error("Missing captured subdivision slots".into()))?;
            let mut remaining = edge.kind.clone();
            let mut point = start;
            let mut id = edge.start;
            let mut previous = 0.;
            for j in 0..count {
                let t = (j + 1) as f64 / (count + 1) as f64;
                let (left, p, right) =
                    split(&remaining, point, end, (t - previous) / (1. - previous))?;
                sub.segments.push(Segment {
                    id: if j == 0 {
                        edge.id
                    } else {
                        slot.children[j - 1]
                    },
                    start: id,
                    end: slot.nodes[j],
                    kind: left,
                });
                let mode = match edge.kind {
                    SegmentKind::Cubic { .. } => HandleMode::Aligned,
                    SegmentKind::Quadratic { .. } => HandleMode::Free,
                    _ => HandleMode::Vector,
                };
                sub.anchors.push(Anchor {
                    id: slot.nodes[j],
                    point: p,
                    incoming: mode,
                    outgoing: mode,
                    symmetrical: false,
                });
                remaining = right;
                point = p;
                id = slot.nodes[j];
                previous = t;
            }
            sub.segments.push(Segment {
                id: slot.children[count - 1],
                start: id,
                end: edge.end,
                kind: remaining,
            });
            if i + 1 < old.anchors.len() {
                sub.anchors.push(old.anchors[i + 1].clone());
            }
            if matches!(edge.kind, SegmentKind::Cubic { .. }) {
                touched
                    .entry(edge.start)
                    .or_default()
                    .insert(Side::Outgoing);
                touched.entry(edge.end).or_default().insert(Side::Incoming);
            }
        }
    }
    // Exact De Casteljau geometry is authoritative: freeze affected generated modes,
    // never regenerate/mirror an untouched opposite side to enforce the old pair.
    for sub in &mut result.subpaths {
        for a in &mut sub.anchors {
            if let Some(sides) = touched.get(&a.id) {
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
            }
        }
    }
    let retire = result
        .subpaths
        .iter()
        .flat_map(|s| &s.anchors)
        .filter(|a| a.symmetrical && touched.contains_key(&a.id))
        .filter_map(|a| {
            let i = handles::handle(&result, a.id, Side::Incoming).unwrap_or(a.point);
            let o = handles::handle(&result, a.id, Side::Outgoing).unwrap_or(a.point);
            let (ix, iy, ox, oy) = (
                i.x - a.point.x,
                i.y - a.point.y,
                o.x - a.point.x,
                o.y - a.point.y,
            );
            let scale = ix.abs().max(iy.abs()).max(ox.abs()).max(oy.abs()).max(1.);
            ((ix + ox).abs().max((iy + oy).abs()) > 64. * f64::EPSILON * scale).then_some(a.id)
        })
        .collect::<BTreeSet<_>>();
    for sub in &mut result.subpaths {
        for a in &mut sub.anchors {
            if retire.contains(&a.id) {
                a.symmetrical = false
            }
        }
    }
    result.validate()?;
    Ok(result)
}
#[derive(Debug)]
pub struct SimplifyBudget {
    pub work: usize,
    pub attempts: usize,
    deadline: Instant,
}
impl Default for SimplifyBudget {
    fn default() -> Self {
        Self {
            work: 0,
            attempts: 0,
            deadline: Instant::now() + Duration::from_secs(2),
        }
    }
}
impl SimplifyBudget {
    fn trial(&mut self) -> Result<()> {
        self.attempts += 1;
        if self.attempts > 512 || self.work > motion::MAX_WORK || Instant::now() > self.deadline {
            return Err(Error("Simplify preview work/deadline limit reached".into()));
        }
        Ok(())
    }
}
#[derive(Clone, Debug)]
pub struct Simplified {
    pub path: Path,
    pub removed: usize,
    pub sampled_deviation: f64,
}
#[allow(clippy::too_many_arguments)]
pub fn simplify(
    object: ObjectId,
    path: &Path,
    targets: &BTreeSet<SubpathId>,
    protected: &BTreeSet<AnchorId>,
    map: Affine<Local, Document>,
    tolerance: f64,
    budget: &mut SimplifyBudget,
) -> Result<Simplified> {
    path.validate()?;
    finite(&[tolerance])?;
    if tolerance < 0. {
        return Err(Error("Simplify tolerance must be nonnegative".into()));
    }
    map.inverse()?;
    if targets
        .iter()
        .any(|id| !path.subpaths.iter().any(|s| s.id == *id))
    {
        return Err(Error("Stale simplification subpath".into()));
    }
    let mut result = Simplified {
        path: path.clone(),
        removed: 0,
        sampled_deviation: 0.,
    };
    if tolerance == 0. {
        return Ok(result);
    }
    let mut pinned = protected.clone();
    let mut ids = IdAllocator::default();
    crate::topology::reserve(path, &mut ids)?;
    for sub in &path.subpaths {
        if !targets.contains(&sub.id) {
            continue;
        }
        if sub.segments.iter().any(|e| {
            !matches!(
                e.kind,
                SegmentKind::Line | SegmentKind::Close | SegmentKind::Cubic { .. }
            )
        }) {
            return Err(Error(
                "Simplify needs line/cubic subpaths; convert other curves explicitly".into(),
            ));
        }
        pinned.insert(sub.anchors[0].id);
        if !sub.closed {
            pinned.insert(sub.anchors.last().unwrap().id);
        }
        let mut positions = BTreeMap::<(u64, u64), Vec<AnchorId>>::new();
        for a in &sub.anchors {
            let p = map.point(a.point)?;
            positions
                .entry((
                    if p.x == 0. { 0 } else { p.x.to_bits() },
                    if p.y == 0. { 0 } else { p.y.to_bits() },
                ))
                .or_default()
                .push(a.id);
        }
        for group in positions.values().filter(|v| v.len() > 1) {
            pinned.extend(group);
        }
        for (i, a) in sub.anchors.iter().enumerate() {
            if !sub.closed && (i == 0 || i + 1 == sub.anchors.len()) {
                continue;
            }
            let incoming = Curve::from_segment(
                path,
                &sub.segments[(i + sub.segments.len() - 1) % sub.segments.len()],
                map,
            )?;
            let outgoing = Curve::from_segment(path, &sub.segments[i], map)?;
            let u = motion::endpoint_direction(&incoming, true)?;
            let v = motion::endpoint_direction(&outgoing, false)?;
            if match (u, v) {
                (Some(u), Some(v)) => u.0 * v.0 + u.1 * v.1 < 0.866_025_403_784_438_6,
                _ => true,
            } {
                pinned.insert(a.id);
            }
        }
    }
    let mut removed = BTreeSet::new();
    for sub in &path.subpaths {
        if !targets.contains(&sub.id) {
            continue;
        }
        let minimum = if sub.closed { 3 } else { 2 };
        let mut kept = sub.anchors.len();
        for a in &sub.anchors {
            if kept <= minimum || pinned.contains(&a.id) {
                continue;
            }
            budget.trial()?;
            let mut proposed = removed.clone();
            proposed.insert(Ref::Anchor(object, a.id));
            let candidate = edit_path_with_work(
                object,
                path,
                &proposed,
                None,
                PathEdit::DeleteNodes,
                map,
                tolerance,
                &mut ids.clone(),
                &mut budget.work,
            );
            if budget.work > motion::MAX_WORK || Instant::now() > budget.deadline {
                return Err(Error("Simplify preview work/deadline limit reached".into()));
            }
            let Ok(mut candidate) = candidate else {
                continue;
            };
            // Retain the source-leading segment identity for each replacement span. IDs
            // therefore stay stable across tolerance visits and across later objects.
            for s in &mut candidate.path.subpaths {
                if let Some(old) = path.subpaths.iter().find(|x| x.id == s.id) {
                    for e in &mut s.segments {
                        if old.segments.iter().all(|old| old.id != e.id) {
                            e.id = old
                                .segments
                                .iter()
                                .find(|old| old.start == e.start)
                                .unwrap()
                                .id;
                        }
                    }
                }
            }
            candidate.path.validate()?;
            removed = proposed;
            kept -= 1;
            result.path = candidate.path;
            result.removed += 1;
            result.sampled_deviation = candidate.sampled_deviation;
        }
    }
    Ok(result)
}
