// SPDX-License-Identifier: GPL-3.0-or-later
//! Editable straight Vector primitives and the usual four-cubic circle approximation.
use crate::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Primitive {
    Line,
    Triangle,
    Square,
    Circle,
}
pub fn primitive(
    kind: Primitive,
    center: Point<Document>,
    size: f64,
    ids: &mut IdAllocator,
) -> Result<(ObjectId, Path)> {
    finite(&[center.x, center.y, size])?;
    if size <= 0. {
        return Err(Error("Primitive size must be positive".into()));
    }
    let object = ObjectId(ids.allocate()?);
    let subpath = SubpathId(ids.allocate()?);
    let r = size / 2.;
    let positions = match kind {
        Primitive::Line => vec![(-r, 0.), (r, 0.)],
        Primitive::Triangle => {
            let h = size * 3_f64.sqrt() / 2.;
            vec![(0., -h / 2.), (-r, h / 2.), (r, h / 2.)]
        }
        Primitive::Square => vec![(-r, -r), (r, -r), (r, r), (-r, r)],
        Primitive::Circle => vec![(0., -r), (r, 0.), (0., r), (-r, 0.)],
    };
    let circle = kind == Primitive::Circle;
    let closed = kind != Primitive::Line;
    let mode = if circle {
        HandleMode::Aligned
    } else {
        HandleMode::Vector
    };
    let mut anchors = Vec::new();
    for (x, y) in positions {
        anchors.push(Anchor {
            id: AnchorId(ids.allocate()?),
            point: Point::new(center.x + x, center.y + y)?,
            incoming: mode,
            outgoing: mode,
            symmetrical: false,
        });
    }
    let mut segments = Vec::new();
    let n = anchors.len();
    for i in 0..n - 1 + usize::from(closed) {
        let a = &anchors[i];
        let b = &anchors[(i + 1) % n];
        let (first, second) = if circle {
            let k = 0.552_284_749_830_793_6 * r;
            let directions = [(1., 0.), (0., 1.), (-1., 0.), (0., -1.)];
            let u = directions[i];
            let v = directions[(i + 1) % 4];
            (
                Point::new(a.point.x + k * u.0, a.point.y + k * u.1)?,
                Point::new(b.point.x - k * v.0, b.point.y - k * v.1)?,
            )
        } else {
            (
                Point::new(
                    a.point.x * (2. / 3.) + b.point.x / 3.,
                    a.point.y * (2. / 3.) + b.point.y / 3.,
                )?,
                Point::new(
                    b.point.x * (2. / 3.) + a.point.x / 3.,
                    b.point.y * (2. / 3.) + a.point.y / 3.,
                )?,
            )
        };
        segments.push(Segment {
            id: SegmentId(ids.allocate()?),
            start: a.id,
            end: b.id,
            kind: SegmentKind::Cubic { first, second },
        });
    }
    let path = Path {
        subpaths: vec![Subpath {
            id: subpath,
            anchors,
            segments,
            closed,
        }],
    };
    path.validate()?;
    Ok((object, path))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn primitives_have_real_controls_modes_shared_seams_and_finite_sizes() {
        for kind in [
            Primitive::Line,
            Primitive::Triangle,
            Primitive::Square,
            Primitive::Circle,
        ] {
            let (_, p) = primitive(
                kind,
                Point::new(1000., -200.).unwrap(),
                20.,
                &mut IdAllocator::default(),
            )
            .unwrap();
            let s = &p.subpaths[0];
            assert_eq!(s.closed, kind != Primitive::Line);
            assert_eq!(s.segments.len(), if s.closed { s.anchors.len() } else { 1 });
            assert!(
                s.segments
                    .iter()
                    .all(|s| matches!(s.kind, SegmentKind::Cubic { .. }))
            );
            if s.closed {
                assert_eq!(s.segments.last().unwrap().end, s.anchors[0].id);
            }
            assert!(s.anchors.iter().all(|a| a.incoming
                == if kind == Primitive::Circle {
                    HandleMode::Aligned
                } else {
                    HandleMode::Vector
                }));
        }
        assert!(
            primitive(
                Primitive::Circle,
                Point::new(0., 0.).unwrap(),
                0.,
                &mut IdAllocator::default()
            )
            .is_err()
        );
    }
}

#[cfg(test)]
mod geometry_tests {
    use super::*;
    use crate::curves::Curve;
    #[test]
    fn straight_extent_and_sampled_circle_radial_error() {
        for kind in [Primitive::Line, Primitive::Circle] {
            let (_, path) = primitive(
                kind,
                Point::new(25., -10.).unwrap(),
                40.,
                &mut IdAllocator::default(),
            )
            .unwrap();
            let sub = &path.subpaths[0];
            for segment in &sub.segments {
                let curve = Curve::from_segment(&path, segment, Affine::identity()).unwrap();
                for i in 0..=100 {
                    let p = curve.at(i as f64 / 100.).unwrap();
                    if kind == Primitive::Line {
                        assert!((p.y + 10.).abs() < 1e-12);
                        assert!((5. - 1e-12..=45. + 1e-12).contains(&p.x));
                    } else {
                        assert!(((p.x - 25.).hypot(p.y + 10.) / 20. - 1.).abs() < 0.0003);
                        assert!((5. - 1e-12..=45. + 1e-12).contains(&p.x));
                        assert!((-30. - 1e-12..=10. + 1e-12).contains(&p.y));
                    }
                }
            }
        }
    }
}
