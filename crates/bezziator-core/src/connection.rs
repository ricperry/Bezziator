// SPDX-License-Identifier: GPL-3.0-or-later
//! Endpoint concatenation and arithmetic-mean node merge; no XML or history.
use crate::*;
use std::collections::{BTreeMap, BTreeSet};
#[derive(Clone, Debug)]
pub struct Connection {
    pub subpath: Subpath,
    pub reversed: BTreeSet<AnchorId>,
    pub edge: SegmentId,
}
fn retire(a: &mut Anchor) {
    if a.incoming == HandleMode::Automatic {
        a.incoming = HandleMode::Aligned
    }
    if a.outgoing == HandleMode::Automatic {
        a.outgoing = HandleMode::Aligned
    }
    a.symmetrical = false;
}
fn orient(sub: &Subpath, node: AnchorId, end: bool) -> Result<(Subpath, BTreeSet<AnchorId>)> {
    if sub.closed
        || sub.anchors.is_empty()
        || ![sub.anchors[0].id, sub.anchors.last().unwrap().id].contains(&node)
    {
        return Err(Error("Select open endpoint nodes".into()));
    }
    if sub
        .segments
        .iter()
        .any(|s| !matches!(s.kind, SegmentKind::Line | SegmentKind::Cubic { .. }))
    {
        return Err(Error(
            "Endpoint joining currently needs line/cubic components".into(),
        ));
    }
    let mut sub = sub.clone();
    let reverse = sub.anchors.len() > 1
        && (if end {
            sub.anchors.last().unwrap().id != node
        } else {
            sub.anchors[0].id != node
        });
    let mut reversed = BTreeSet::new();
    if reverse {
        sub.anchors.reverse();
        sub.segments.reverse();
        for a in &mut sub.anchors {
            std::mem::swap(&mut a.incoming, &mut a.outgoing);
            reversed.insert(a.id);
        }
        for s in &mut sub.segments {
            std::mem::swap(&mut s.start, &mut s.end);
            if let SegmentKind::Cubic { first, second } = &mut s.kind {
                std::mem::swap(first, second)
            }
        }
    }
    Ok((sub, reversed))
}
pub fn connect(
    first: &Subpath,
    a: AnchorId,
    second: &Subpath,
    b: AnchorId,
    rebase: Affine<Local, Local>,
    ids: &mut IdAllocator,
) -> Result<Connection> {
    Path {
        subpaths: vec![first.clone()],
    }
    .validate()?;
    Path {
        subpaths: vec![second.clone()],
    }
    .validate()?;
    crate::topology::reserve(
        &Path {
            subpaths: vec![first.clone()],
        },
        ids,
    )?;
    crate::topology::reserve(
        &Path {
            subpaths: vec![second.clone()],
        },
        ids,
    )?;
    let edge = SegmentId(ids.allocate()?);
    if first.id == second.id {
        if first != second {
            return Err(Error(
                "Conflicting geometry for the same endpoint component".into(),
            ));
        }
        if a == b
            || first.anchors.len() < 2
            || first.closed
            || ![first.anchors[0].id, first.anchors.last().unwrap().id].contains(&a)
            || ![first.anchors[0].id, first.anchors.last().unwrap().id].contains(&b)
        {
            return Err(Error("Connect needs two distinct open endpoints".into()));
        }
        let mut sub = first.clone();
        retire(&mut sub.anchors[0]);
        retire(sub.anchors.last_mut().unwrap());
        sub.segments.push(Segment {
            id: edge,
            start: sub.anchors.last().unwrap().id,
            end: sub.anchors[0].id,
            kind: SegmentKind::Line,
        });
        sub.closed = true;
        return Ok(Connection {
            subpath: sub,
            reversed: BTreeSet::new(),
            edge,
        });
    }
    let (mut left, mut reversed) = orient(first, a, true)?;
    let (mut right, r) = orient(second, b, false)?;
    reversed.extend(r);
    let conformal = {
        let m = rebase.values();
        let x = m[0].hypot(m[1]);
        let y = m[2].hypot(m[3]);
        let scale = x.max(y).max(1.);
        (x - y).abs() <= 128. * f64::EPSILON * scale
            && x > 0.
            && y > 0.
            && ((m[0] / x) * (m[2] / y) + (m[1] / x) * (m[3] / y)).abs() <= 128. * f64::EPSILON
    };
    for a in &mut right.anchors {
        a.point = rebase.point(a.point)?;
        if !conformal {
            if a.incoming == HandleMode::Automatic {
                a.incoming = HandleMode::Aligned
            }
            if a.outgoing == HandleMode::Automatic {
                a.outgoing = HandleMode::Aligned
            }
        }
    }
    for s in &mut right.segments {
        if let SegmentKind::Cubic { first, second } = &mut s.kind {
            *first = rebase.point(*first)?;
            *second = rebase.point(*second)?
        }
    }
    retire(left.anchors.last_mut().unwrap());
    retire(&mut right.anchors[0]);
    left.segments.push(Segment {
        id: edge,
        start: a,
        end: b,
        kind: SegmentKind::Line,
    });
    left.anchors.extend(right.anchors);
    left.segments.extend(right.segments);
    Path {
        subpaths: vec![left.clone()],
    }
    .validate()?;
    Ok(Connection {
        subpath: left,
        reversed,
        edge,
    })
}
#[derive(Clone, Debug)]
pub struct MergeGroup {
    pub subpath: SubpathId,
    pub members: BTreeSet<AnchorId>,
    pub survivor: AnchorId,
}
#[derive(Clone, Debug)]
pub struct MeanMerge {
    pub path: Path,
    pub groups: Vec<MergeGroup>,
}
/// Nonadjacent selected nodes merge at their first source position. Active ID survives;
/// otherwise stable-lowest ID. Free retained controls stay fixed, generated neighbors regenerate.
pub fn mean_merge(
    path: &Path,
    nodes: &BTreeSet<AnchorId>,
    active: Option<AnchorId>,
    map: Affine<Local, Document>,
    ids: &mut IdAllocator,
) -> Result<MeanMerge> {
    path.validate()?;
    let inverse = map.inverse()?;
    crate::topology::reserve(path, ids)?;
    if nodes.iter().any(|a| path.anchor(*a).is_none()) {
        return Err(Error("Stale mean-merge node".into()));
    }
    let mut output = path.clone();
    let mut groups = vec![];
    let mut frontier = BTreeSet::new();
    for sub in &mut output.subpaths {
        let old = sub.clone();
        let positions = old
            .anchors
            .iter()
            .enumerate()
            .filter(|(_, a)| nodes.contains(&a.id))
            .map(|(i, _)| i)
            .collect::<Vec<_>>();
        if positions.len() < 2 {
            continue;
        }
        let members = positions
            .iter()
            .map(|i| old.anchors[*i].id)
            .collect::<BTreeSet<_>>();
        let survivor = active
            .filter(|a| members.contains(a))
            .unwrap_or(*members.first().unwrap());
        let mut x = 0.;
        let mut y = 0.;
        for i in &positions {
            let p = map.point(old.anchors[*i].point)?;
            x += p.x / positions.len() as f64;
            y += p.y / positions.len() as f64;
        }
        let point = inverse.point(Point::new(x, y)?)?;
        let mut merged = old
            .anchors
            .iter()
            .find(|a| a.id == survivor)
            .unwrap()
            .clone();
        merged.point = point;
        merged.incoming = HandleMode::Free;
        merged.outgoing = HandleMode::Free;
        merged.symmetrical = false;
        let mut ordinal = vec![];
        sub.anchors.clear();
        for (i, a) in old.anchors.iter().enumerate() {
            if i == positions[0] {
                sub.anchors.push(merged.clone());
                ordinal.push(i)
            } else if !members.contains(&a.id) {
                sub.anchors.push(a.clone());
                ordinal.push(i)
            }
        }
        sub.closed = old.closed && sub.anchors.len() > 1;
        sub.segments.clear();
        let count = sub.anchors.len().saturating_sub(1) + usize::from(sub.closed);
        for j in 0..count {
            let next = (j + 1) % sub.anchors.len();
            let a = &sub.anchors[j];
            let b = &sub.anchors[next];
            let start = ordinal[j];
            let end = ordinal[next];
            let adjacent = (start + 1) % old.anchors.len() == end;
            let leading = &old.segments[start];
            let trailing = &old.segments[(end + old.segments.len() - 1) % old.segments.len()];
            if adjacent
                && a.id == old.anchors[start].id
                && b.id == old.anchors[end].id
                && !members.contains(&a.id)
                && !members.contains(&b.id)
            {
                sub.segments.push(leading.clone());
                continue;
            }
            if [leading, trailing].iter().any(|s| {
                !matches!(
                    s.kind,
                    SegmentKind::Line | SegmentKind::Close | SegmentKind::Cubic { .. }
                )
            }) {
                return Err(Error(
                    "Mean merge of affected quadratic/arc edges needs explicit conversion".into(),
                ));
            }
            let first = if a.id == survivor {
                a.point
            } else {
                match leading.kind {
                    SegmentKind::Cubic { first, .. } => first,
                    _ => Point::new(
                        a.point.x + (b.point.x - a.point.x) / 3.,
                        a.point.y + (b.point.y - a.point.y) / 3.,
                    )?,
                }
            };
            let second = if b.id == survivor {
                b.point
            } else {
                match trailing.kind {
                    SegmentKind::Cubic { second, .. } => second,
                    _ => Point::new(
                        b.point.x + (a.point.x - b.point.x) / 3.,
                        b.point.y + (a.point.y - b.point.y) / 3.,
                    )?,
                }
            };
            let cubic = matches!(leading.kind, SegmentKind::Cubic { .. })
                || matches!(trailing.kind, SegmentKind::Cubic { .. });
            let edge = Segment {
                id: if adjacent {
                    leading.id
                } else {
                    SegmentId(ids.allocate()?)
                },
                start: a.id,
                end: b.id,
                kind: if cubic {
                    SegmentKind::Cubic { first, second }
                } else {
                    SegmentKind::Line
                },
            };
            frontier.extend([a.id, b.id]);
            sub.segments.push(edge);
        }
        frontier.insert(survivor);
        groups.push(MergeGroup {
            subpath: sub.id,
            members,
            survivor,
        });
    }
    handles::regenerate_affected(&mut output, &BTreeMap::new(), &frontier)?;
    output.validate()?;
    Ok(MeanMerge {
        path: output,
        groups,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    fn path() -> Path {
        Path {
            subpaths: vec![Subpath {
                id: SubpathId(80),
                closed: true,
                anchors: [40, 10, 30, 20]
                    .into_iter()
                    .enumerate()
                    .map(|(i, id)| Anchor {
                        id: AnchorId(id),
                        point: Point::new(i as f64 * 10., 0.).unwrap(),
                        incoming: HandleMode::Free,
                        outgoing: HandleMode::Free,
                        symmetrical: false,
                    })
                    .collect(),
                segments: [90, 91, 92, 93]
                    .into_iter()
                    .enumerate()
                    .map(|(i, id)| Segment {
                        id: SegmentId(id),
                        start: AnchorId([40, 10, 30, 20][i]),
                        end: AnchorId([40, 10, 30, 20][(i + 1) % 4]),
                        kind: SegmentKind::Line,
                    })
                    .collect(),
            }],
        }
    }
    #[test]
    fn mean_closed_nonadjacent_stable_lowest_or_active_last_and_all_selected() {
        let p = path();
        let selected = [AnchorId(40), AnchorId(30)].into_iter().collect();
        let r = mean_merge(
            &p,
            &selected,
            None,
            Affine::identity(),
            &mut IdAllocator::default(),
        )
        .unwrap();
        assert_eq!(r.path.subpaths[0].anchors[0].id, AnchorId(30));
        assert_eq!(
            r.path.subpaths[0].anchors[0].point,
            Point::new(10., 0.).unwrap()
        );
        assert!(r.path.subpaths[0].closed);
        assert_eq!(r.path.subpaths[0].segments.len(), 3);
        let r = mean_merge(
            &p,
            &selected,
            Some(AnchorId(40)),
            Affine::identity(),
            &mut IdAllocator::default(),
        )
        .unwrap();
        assert_eq!(r.path.subpaths[0].anchors[0].id, AnchorId(40));
        let all = p.subpaths[0].anchors.iter().map(|a| a.id).collect();
        let r = mean_merge(
            &p,
            &all,
            Some(AnchorId(20)),
            Affine::identity(),
            &mut IdAllocator::default(),
        )
        .unwrap();
        assert_eq!(r.path.subpaths[0].anchors.len(), 1);
        assert_eq!(r.path.subpaths[0].anchors[0].id, AnchorId(20));
        assert_eq!(
            r.path.subpaths[0].anchors[0].point,
            Point::new(15., 0.).unwrap()
        );
        assert!(!r.path.subpaths[0].closed);
    }
    #[test]
    fn connect_reserves_retained_ids_with_fresh_allocator_and_reverses_correct_sides() {
        let mut p = path().subpaths.remove(0);
        p.closed = false;
        p.segments.pop();
        let mut q = p.clone();
        q.id = SubpathId(1);
        for a in &mut q.anchors {
            a.id = AnchorId(a.id.0 + 200)
        }
        for e in &mut q.segments {
            e.id = SegmentId(e.id.0 + 200);
            e.start = AnchorId(e.start.0 + 200);
            e.end = AnchorId(e.end.0 + 200)
        }
        let r = connect(
            &p,
            p.anchors[0].id,
            &q,
            q.anchors[3].id,
            Affine::identity(),
            &mut IdAllocator::default(),
        )
        .unwrap();
        assert_ne!(r.edge.0, 1);
        assert!(!p.segments.iter().chain(&q.segments).any(|e| e.id == r.edge));
        assert_eq!(r.subpath.anchors[0].id, p.anchors[3].id);
        assert_eq!(r.subpath.anchors.last().unwrap().id, q.anchors[0].id);
        assert_eq!(r.reversed.len(), 8);
        Path {
            subpaths: vec![r.subpath],
        }
        .validate()
        .unwrap();
    }
}
