// SPDX-License-Identifier: GPL-3.0-or-later
use crate::*;
use std::collections::BTreeMap;
/// Actual cubic handle endpoints. Missing/dangling sides have no serialized SVG control.
pub fn handle(path: &Path, id: AnchorId, side: Side) -> Option<Point<Local>> {
    path.subpaths
        .iter()
        .flat_map(|s| &s.segments)
        .find_map(|s| match (side, &s.kind) {
            (Side::Outgoing, SegmentKind::Cubic { first, .. }) if s.start == id => Some(*first),
            (Side::Incoming, SegmentKind::Cubic { second, .. }) if s.end == id => Some(*second),
            _ => None,
        })
}
fn set(s: &mut Subpath, index: usize, side: Side, p: Point<Local>) {
    let id = s.anchors[index].id;
    for segment in &mut s.segments {
        if let SegmentKind::Cubic { first, second } = &mut segment.kind {
            if side == Side::Outgoing && segment.start == id {
                *first = p;
            }
            if side == Side::Incoming && segment.end == id {
                *second = p;
            }
        }
    }
}
pub fn materialize_lines(
    path: &mut Path,
    targets: &BTreeMap<AnchorId, std::collections::BTreeSet<Side>>,
) -> Result<()> {
    for s in &mut path.subpaths {
        for i in 0..s.segments.len() {
            let segment = &s.segments[i];
            let affected = targets
                .get(&segment.start)
                .is_some_and(|s| s.contains(&Side::Outgoing))
                || targets
                    .get(&segment.end)
                    .is_some_and(|s| s.contains(&Side::Incoming));
            if !affected {
                continue;
            }
            if !matches!(
                s.segments[i].kind,
                SegmentKind::Line | SegmentKind::Cubic { .. }
            ) {
                return Err(Error(
                    "selected side is not an editable line/cubic control".into(),
                ));
            }
            if matches!(s.segments[i].kind, SegmentKind::Close) {
                return Err(Error("literal Z seam mode conversion is not yet supported; own authored cyclic paths are supported".into()));
            }
            if matches!(s.segments[i].kind, SegmentKind::Line) {
                let a = s.anchors[i].point;
                let b = s.anchors[(i + 1) % s.anchors.len()].point;
                s.segments[i].kind = SegmentKind::Cubic {
                    first: Point::new(a.x * (2. / 3.) + b.x / 3., a.y * (2. / 3.) + b.y / 3.)?,
                    second: Point::new(b.x * (2. / 3.) + a.x / 3., b.y * (2. / 3.) + a.y / 3.)?,
                };
            }
        }
    }
    Ok(())
}
/// Deterministic local-space generation and mixed-side alignment. Driver defaults to Incoming.
pub fn regenerate(path: &mut Path, drivers: &BTreeMap<AnchorId, Side>) -> Result<()> {
    let all = path
        .subpaths
        .iter()
        .flat_map(|s| s.anchors.iter().map(|a| a.id))
        .collect();
    regenerate_affected(path, drivers, &all)
}
/// Recompute only the dependency frontier selected by the command owner.
pub fn regenerate_affected(
    path: &mut Path,
    drivers: &BTreeMap<AnchorId, Side>,
    affected: &std::collections::BTreeSet<AnchorId>,
) -> Result<()> {
    for s in &mut path.subpaths {
        let anchors = s.anchors.clone();
        for (i, a) in anchors.iter().enumerate() {
            if !affected.contains(&a.id) {
                continue;
            }
            let generated = matches!(a.incoming, HandleMode::Automatic | HandleMode::Vector)
                || matches!(a.outgoing, HandleMode::Automatic | HandleMode::Vector);
            if !generated
                && !a.symmetrical
                && (a.incoming == HandleMode::Free || a.outgoing == HandleMode::Free)
            {
                continue;
            }
            let prev = if i > 0 {
                anchors[i - 1].point
            } else if s.closed {
                anchors[anchors.len() - 1].point
            } else if anchors.len() > 1 {
                Point::new(
                    a.point.x + (a.point.x - anchors[1].point.x),
                    a.point.y + (a.point.y - anchors[1].point.y),
                )?
            } else {
                a.point
            };
            let next = if i + 1 < anchors.len() {
                anchors[i + 1].point
            } else if s.closed {
                anchors[0].point
            } else if anchors.len() > 1 {
                Point::new(
                    a.point.x + (a.point.x - prev.x),
                    a.point.y + (a.point.y - prev.y),
                )?
            } else {
                a.point
            };
            let vx = a.point.x - prev.x;
            let vy = a.point.y - prev.y;
            let wx = next.x - a.point.x;
            let wy = next.y - a.point.y;
            let al = vx.hypot(vy);
            let bl = wx.hypot(wy);
            finite(&[al, bl])?;
            let tx = if al > 0. { vx / al } else { 0. } + if bl > 0. { wx / bl } else { 0. };
            let ty = if al > 0. { vy / al } else { 0. } + if bl > 0. { wy / bl } else { 0. };
            let length = tx.hypot(ty);
            let (ux, uy) = if length > 64. * f64::EPSILON {
                (tx / length, ty / length)
            } else {
                (0., 0.)
            };
            let il = if al > 0. && bl > 0. {
                al.min(5. * bl)
            } else {
                al
            };
            let ol = if al > 0. && bl > 0. {
                bl.min(5. * al)
            } else {
                bl
            };
            for (side, mode) in [(Side::Incoming, a.incoming), (Side::Outgoing, a.outgoing)] {
                let p = match mode {
                    HandleMode::Automatic => {
                        let factor = if side == Side::Incoming {
                            -il / 2.5614
                        } else {
                            ol / 2.5614
                        };
                        Some(Point::new(
                            a.point.x + ux * factor,
                            a.point.y + uy * factor,
                        )?)
                    }
                    HandleMode::Vector => {
                        let neighbor = if side == Side::Incoming { prev } else { next };
                        Some(Point::new(
                            a.point.x + (neighbor.x - a.point.x) / 3.,
                            a.point.y + (neighbor.y - a.point.y) / 3.,
                        )?)
                    }
                    _ => None,
                };
                if let Some(p) = p {
                    set(s, i, side, p);
                }
            }
            if a.symmetrical || a.incoming != HandleMode::Free && a.outgoing != HandleMode::Free {
                let generated_in = matches!(a.incoming, HandleMode::Automatic | HandleMode::Vector);
                let generated_out =
                    matches!(a.outgoing, HandleMode::Automatic | HandleMode::Vector);
                let driver = if generated_in && !generated_out {
                    Side::Incoming
                } else if generated_out && !generated_in {
                    Side::Outgoing
                } else {
                    drivers.get(&a.id).copied().unwrap_or(Side::Incoming)
                };
                let controls = |side| {
                    s.segments.iter().find_map(|seg| match (side, &seg.kind) {
                        (Side::Incoming, SegmentKind::Cubic { second, .. }) if seg.end == a.id => {
                            Some(*second)
                        }
                        (Side::Outgoing, SegmentKind::Cubic { first, .. }) if seg.start == a.id => {
                            Some(*first)
                        }
                        _ => None,
                    })
                };
                let opposite = if driver == Side::Incoming {
                    Side::Outgoing
                } else {
                    Side::Incoming
                };
                let driven_mode = if opposite == Side::Incoming {
                    a.incoming
                } else {
                    a.outgoing
                };
                if (a.symmetrical || driven_mode == HandleMode::Aligned)
                    && let (Some(d), Some(o)) = (controls(driver), controls(opposite))
                {
                    let dx = d.x - a.point.x;
                    let dy = d.y - a.point.y;
                    let dl = dx.hypot(dy);
                    let ol = if a.symmetrical {
                        dl
                    } else {
                        (o.x - a.point.x).hypot(o.y - a.point.y)
                    };
                    if dl > 0. {
                        set(
                            s,
                            i,
                            opposite,
                            Point::new(a.point.x - dx / dl * ol, a.point.y - dy / dl * ol)?,
                        );
                    } else if a.symmetrical {
                        set(s, i, opposite, a.point);
                    }
                }
            }
        }
    }
    path.validate()
}

/// Changed anchor/control owners plus generated neighbors depending on moved anchors.
pub fn constraint_frontier(before: &Path, after: &Path) -> std::collections::BTreeSet<AnchorId> {
    let before_anchors = before
        .subpaths
        .iter()
        .flat_map(|s| s.anchors.iter())
        .map(|a| (a.id, a))
        .collect::<BTreeMap<_, _>>();
    let controls = |path: &Path| {
        let mut result = BTreeMap::new();
        for s in &path.subpaths {
            for seg in &s.segments {
                if let SegmentKind::Cubic { first, second } = seg.kind {
                    result.insert((seg.start, Side::Outgoing), first);
                    result.insert((seg.end, Side::Incoming), second);
                }
            }
        }
        result
    };
    let before_controls = controls(before);
    let after_controls = controls(after);
    let mut changed = std::collections::BTreeSet::new();
    let mut moved = std::collections::BTreeSet::new();
    for s in &after.subpaths {
        for a in &s.anchors {
            if before_anchors.get(&a.id).is_none_or(|b| b.point != a.point) {
                moved.insert(a.id);
            }
            if before_anchors.get(&a.id).copied() != Some(a)
                || [Side::Incoming, Side::Outgoing].iter().any(|side| {
                    before_controls.get(&(a.id, *side)) != after_controls.get(&(a.id, *side))
                })
            {
                changed.insert(a.id);
            }
        }
    }
    for s in &after.subpaths {
        for (i, a) in s.anchors.iter().enumerate() {
            if matches!(a.incoming, HandleMode::Automatic | HandleMode::Vector)
                || matches!(a.outgoing, HandleMode::Automatic | HandleMode::Vector)
            {
                let prev = if i > 0 {
                    Some(s.anchors[i - 1].id)
                } else if s.closed {
                    s.anchors.last().map(|a| a.id)
                } else {
                    None
                };
                let next = s
                    .anchors
                    .get(i + 1)
                    .map(|a| a.id)
                    .or_else(|| s.closed.then_some(s.anchors[0].id));
                if prev.is_some_and(|a| moved.contains(&a))
                    || next.is_some_and(|a| moved.contains(&a))
                {
                    changed.insert(a.id);
                }
            }
        }
    }
    changed
}

/// Minimum-norm facing-control displacements for a fixed-endpoint cubic reshape.
/// The grabbed interior point moves by `delta`; the rest of the curve may change.
pub fn reshape_control_deltas(t: f64, delta: (f64, f64)) -> Result<[(f64, f64); 2]> {
    finite(&[t, delta.0, delta.1])?;
    if !(0.05..=0.95).contains(&t) {
        return Err(Error("Reshape: drag the segment interior (5%–95%)".into()));
    }
    let b1 = 3. * (1. - t) * (1. - t) * t;
    let b2 = 3. * (1. - t) * t * t;
    let denominator = b1 * b1 + b2 * b2;
    let result = [
        (delta.0 * (b1 / denominator), delta.1 * (b1 / denominator)),
        (delta.0 * (b2 / denominator), delta.1 * (b2 / denominator)),
    ];
    finite(&[result[0].0, result[0].1, result[1].0, result[1].1])?;
    Ok(result)
}

#[cfg(test)]
mod reshape_tests {
    use super::*;
    #[test]
    fn bernstein_displacement_is_minimum_norm_and_endpoints_fixed() {
        for t in [0.05, 0.2, 0.5, 0.8, 0.95] {
            let [a, b] = reshape_control_deltas(t, (7., -3.)).unwrap();
            let b1 = 3. * (1. - t) * (1. - t) * t;
            let b2 = 3. * (1. - t) * t * t;
            assert!((b1 * a.0 + b2 * b.0 - 7.).abs() < 1e-12);
            assert!((b1 * a.1 + b2 * b.1 + 3.).abs() < 1e-12);
            // The null-space perturbation leaves the grabbed displacement unchanged,
            // but increases the sum of squared control displacements.
            let norm = a.0 * a.0 + b.0 * b.0;
            let other = (a.0 + b2).powi(2) + (b.0 - b1).powi(2);
            assert!(other > norm);
            assert_eq!(reshape_control_deltas(t, (0., 0.)).unwrap(), [(0., 0.); 2]);
        }
        for t in [0., 0.049, 0.951, 1., f64::NAN] {
            assert!(reshape_control_deltas(t, (1., 0.)).is_err());
        }
        assert!(reshape_control_deltas(0.05, (f64::MAX, 0.)).is_err());
    }
}
