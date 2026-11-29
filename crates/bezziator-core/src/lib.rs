// SPDX-License-Identifier: GPL-3.0-or-later
//! Finite geometry, coordinate spaces and stable references; no XML, GTK or history.
pub mod anchor_motion;
pub mod arc_conversion;
pub mod connection;
pub mod curves;
pub mod extrusion;
pub mod handles;
pub mod offset;
pub mod partition;
pub mod path_edit;
pub mod primitives;
pub mod quadratic;
pub mod refinement;
pub mod selection;
pub mod topology;
pub mod utilities;
use std::{collections::BTreeSet, marker::PhantomData};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error(pub String);
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;
pub fn finite(values: &[f64]) -> Result<()> {
    if values.iter().all(|x| x.is_finite()) {
        Ok(())
    } else {
        Err(Error("non-finite geometry".into()))
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Local;
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Document;
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport;
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point<S> {
    pub x: f64,
    pub y: f64,
    space: PhantomData<S>,
}
impl<S> Point<S> {
    pub fn new(x: f64, y: f64) -> Result<Self> {
        finite(&[x, y])?;
        Ok(Self {
            x,
            y,
            space: PhantomData,
        })
    }
    pub fn cast<T>(&self) -> Point<T> {
        Point {
            x: self.x,
            y: self.y,
            space: PhantomData,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vector<S> {
    pub x: f64,
    pub y: f64,
    space: PhantomData<S>,
}
impl<S> Vector<S> {
    pub fn new(x: f64, y: f64) -> Result<Self> {
        finite(&[x, y])?;
        Ok(Self {
            x,
            y,
            space: PhantomData,
        })
    }
}
/// SVG affine coefficients [a,b,c,d,e,f]. Composition `a.then(b)` means b(a(p)).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine<F, T> {
    values: [f64; 6],
    spaces: PhantomData<(F, T)>,
}
impl<F, T> Affine<F, T> {
    pub fn new(values: [f64; 6]) -> Result<Self> {
        finite(&values)?;
        Ok(Self {
            values,
            spaces: PhantomData,
        })
    }
    pub fn values(&self) -> [f64; 6] {
        self.values
    }
    pub fn identity() -> Self {
        Self {
            values: [1., 0., 0., 1., 0., 0.],
            spaces: PhantomData,
        }
    }
    pub fn cast<A, B>(&self) -> Affine<A, B> {
        Affine {
            values: self.values,
            spaces: PhantomData,
        }
    }
    pub fn point(&self, p: Point<F>) -> Result<Point<T>> {
        let [a, b, c, d, e, f] = self.values;
        Point::new(a * p.x + c * p.y + e, b * p.x + d * p.y + f)
    }
    pub fn vector(&self, p: Vector<F>) -> Result<Vector<T>> {
        let [a, b, c, d, _, _] = self.values;
        Vector::new(a * p.x + c * p.y, b * p.x + d * p.y)
    }
    pub fn then<U>(&self, next: Affine<T, U>) -> Result<Affine<F, U>> {
        let [a, b, c, d, e, f] = self.values;
        let [g, h, i, j, k, l] = next.values;
        Affine::new([
            g * a + i * b,
            h * a + j * b,
            g * c + i * d,
            h * c + j * d,
            g * e + i * f + k,
            h * e + j * f + l,
        ])
    }
    pub fn inverse(&self) -> Result<Affine<T, F>> {
        let [a, b, c, d, e, f] = self.values;
        let scale = a.abs().max(b.abs()).max(c.abs()).max(d.abs());
        if scale == 0. {
            return Err(Error("singular coordinate transform".into()));
        }
        let (an, bn, cn, dn) = (a / scale, b / scale, c / scale, d / scale);
        let det = an * dn - bn * cn;
        if det.abs() <= 64. * f64::EPSILON {
            return Err(Error(
                "singular or ill-conditioned coordinate transform".into(),
            ));
        }
        let (ia, ib, ic, id) = (
            dn / det / scale,
            -bn / det / scale,
            -cn / det / scale,
            an / det / scale,
        );
        let inverse = Affine::new([ia, ib, ic, id, -ia * e - ic * f, -ib * e - id * f])?;
        // Linear residual plus round-trip cancellation envelope for translation.
        let residual = (ia * a + ic * b - 1.)
            .abs()
            .max((ib * c + id * d - 1.).abs())
            .max((ia * c + ic * d).abs())
            .max((ib * a + id * b).abs());
        if residual > 1e-10 {
            return Err(Error("coordinate inverse residual exceeds envelope".into()));
        }
        Ok(inverse)
    }
}
/// Reject coordinates that cannot round-trip through a mapping within a local-scale envelope.
/// This catches cancellation from huge translations even with a well-conditioned linear part.
pub fn checked_document_point(
    map: Affine<Local, Document>,
    point: Point<Local>,
) -> Result<Point<Document>> {
    finite(&[point.x, point.y])?;
    let document = map.point(point)?;
    let back = map.inverse()?.point(document)?;
    let v = map.values();
    let inv = map.inverse()?.values();
    let norm = v[..4].iter().fold(0_f64, |n, x| n.max(x.abs()));
    let invnorm = inv[..4].iter().fold(0_f64, |n, x| n.max(x.abs()));
    let envelope =
        64. * f64::EPSILON * point.x.abs().max(point.y.abs()).max(1.) * (norm * invnorm).max(1.);
    if (point.x - back.x).abs().max((point.y - back.y).abs()) > envelope {
        return Err(Error(
            "coordinate round-trip cancellation exceeds numeric envelope".into(),
        ));
    }
    Ok(document)
}

/// Validate requested displacement separately from absolute coordinates, so a small nonzero
/// command at a huge coordinate cannot silently round to a successful no-op.
pub fn apply_document_transform(
    delta: Affine<Document, Document>,
    point: Point<Document>,
) -> Result<Point<Document>> {
    let [a, b, c, d, e, f] = delta.values();
    let dx = (a - 1.).mul_add(point.x, c.mul_add(point.y, e));
    let dy = b.mul_add(point.x, (d - 1.).mul_add(point.y, f));
    finite(&[point.x, point.y, dx, dy])?;
    let transformed = delta.point(point)?;
    let tolerance = 128. * f64::EPSILON * dx.abs().max(dy.abs()).max(1.);
    if ((transformed.x - point.x) - dx)
        .abs()
        .max(((transformed.y - point.y) - dy).abs())
        > tolerance
    {
        return Err(Error(
            "requested displacement is below the document coordinate numeric envelope".into(),
        ));
    }
    Ok(transformed)
}

pub fn translation(x: f64, y: f64) -> Result<Affine<Document, Document>> {
    Affine::new([1., 0., 0., 1., x, y])
}
pub fn rotation(degrees: f64, pivot: Point<Document>) -> Result<Affine<Document, Document>> {
    finite(&[degrees, pivot.x, pivot.y])?;
    let degrees = degrees.rem_euclid(360.);
    if degrees == 0. {
        return Ok(Affine::identity());
    }
    let (s, c) = degrees.to_radians().sin_cos();
    Affine::new([
        c,
        s,
        -s,
        c,
        pivot.x * (1. - c) + s * pivot.y,
        pivot.y * (1. - c) - s * pivot.x,
    ])
}
pub fn scaling(x: f64, y: f64, pivot: Point<Document>) -> Result<Affine<Document, Document>> {
    Affine::new([x, 0., 0., y, pivot.x * (1. - x), pivot.y * (1. - y)])
}
macro_rules! identity { ($($name:ident),+) => {$ (
    #[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord,Hash)] pub struct $name(pub u128);
)+}; }
identity!(ObjectId, SubpathId, AnchorId, SegmentId);
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdAllocator {
    next: u128,
    reserved: BTreeSet<u128>,
}
impl Default for IdAllocator {
    fn default() -> Self {
        Self {
            next: 1,
            reserved: BTreeSet::new(),
        }
    }
}
impl IdAllocator {
    pub fn allocate(&mut self) -> Result<u128> {
        while self.reserved.contains(&self.next) {
            self.next = self
                .next
                .checked_add(1)
                .ok_or_else(|| Error("identity space exhausted".into()))?;
        }
        let n = self.next;
        self.reserved.insert(n);
        self.next = self
            .next
            .checked_add(1)
            .ok_or_else(|| Error("identity space exhausted".into()))?;
        Ok(n)
    }
    pub fn reserved_len(&self) -> usize {
        self.reserved.len()
    }
    pub fn next(&self) -> u128 {
        self.next
    }
    pub fn observe(&mut self, id: u128) -> Result<()> {
        if id == 0 {
            return Err(Error("zero identity".into()));
        }
        self.reserved.insert(id);
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Side {
    Incoming,
    Outgoing,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Ref {
    Object(ObjectId),
    Subpath(ObjectId, SubpathId),
    Segment(ObjectId, SegmentId),
    Anchor(ObjectId, AnchorId),
    Handle(ObjectId, AnchorId, Side),
}
impl Ref {
    pub fn object(self) -> ObjectId {
        match self {
            Self::Object(o)
            | Self::Subpath(o, _)
            | Self::Segment(o, _)
            | Self::Anchor(o, _)
            | Self::Handle(o, _, _) => o,
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub selected: BTreeSet<Ref>,
    pub active: Option<Ref>,
    pub edit_scope: BTreeSet<ObjectId>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandleMode {
    Free,
    Vector,
    Aligned,
    Automatic,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Anchor {
    pub id: AnchorId,
    pub point: Point<Local>,
    pub incoming: HandleMode,
    pub outgoing: HandleMode,
    pub symmetrical: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub enum SegmentKind {
    Line,
    Quadratic {
        control: Point<Local>,
    },
    Cubic {
        first: Point<Local>,
        second: Point<Local>,
    },
    Arc {
        rx: f64,
        ry: f64,
        rotation: f64,
        large: bool,
        sweep: bool,
    },
    Close,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub id: SegmentId,
    pub start: AnchorId,
    pub end: AnchorId,
    pub kind: SegmentKind,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Subpath {
    pub id: SubpathId,
    pub anchors: Vec<Anchor>,
    pub segments: Vec<Segment>,
    pub closed: bool,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path {
    pub subpaths: Vec<Subpath>,
}
impl Path {
    pub fn anchor(&self, id: AnchorId) -> Option<&Anchor> {
        self.subpaths
            .iter()
            .flat_map(|s| &s.anchors)
            .find(|a| a.id == id)
    }
    pub fn segment(&self, id: SegmentId) -> Option<&Segment> {
        self.subpaths
            .iter()
            .flat_map(|s| &s.segments)
            .find(|s| s.id == id)
    }
    pub fn validate(&self) -> Result<()> {
        let mut ids = BTreeSet::new();
        for s in &self.subpaths {
            if s.id.0 == 0 || !ids.insert(s.id.0) || s.anchors.is_empty() {
                return Err(Error("invalid subpath identity or empty subpath".into()));
            }
            if s.segments.len() != s.anchors.len() - 1 + usize::from(s.closed) {
                return Err(Error("path adjacency/count mismatch".into()));
            }
            for a in &s.anchors {
                finite(&[a.point.x, a.point.y])?;
                if a.id.0 == 0 || !ids.insert(a.id.0) {
                    return Err(Error("duplicate/zero anchor identity".into()));
                }
            }
            for (index, seg) in s.segments.iter().enumerate() {
                if seg.id.0 == 0 || !ids.insert(seg.id.0) {
                    return Err(Error("duplicate/zero segment identity".into()));
                }
                let close = s.closed && index == s.anchors.len() - 1;
                let expected_end = if close {
                    s.anchors[0].id
                } else {
                    s.anchors[index + 1].id
                };
                if seg.start != s.anchors[index].id
                    || seg.end != expected_end
                    || (matches!(seg.kind, SegmentKind::Close) && !close)
                {
                    return Err(Error("unordered segment or invalid closed seam".into()));
                }
                match seg.kind {
                    SegmentKind::Cubic { first, second } => {
                        finite(&[first.x, first.y, second.x, second.y])?
                    }
                    SegmentKind::Quadratic { control } => finite(&[control.x, control.y])?,
                    SegmentKind::Arc {
                        rx, ry, rotation, ..
                    } => {
                        finite(&[rx, ry, rotation])?;
                        if rx < 0. || ry < 0. {
                            return Err(Error("negative arc radius".into()));
                        }
                    }
                    _ => (),
                }
            }
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finite_and_scale_relative_inverse() {
        assert!(Point::<Local>::new(f64::NAN, 0.).is_err());
        for scale in [1e-100, 1., 1e100] {
            let a = Affine::<Local, Document>::new([scale, 0., 0., -2. * scale, 0., 0.]).unwrap();
            let p = Point::new(3., 4.).unwrap();
            let q = a.inverse().unwrap().point(a.point(p).unwrap()).unwrap();
            assert!((q.x - 3.).abs() < 1e-12 && (q.y - 4.).abs() < 1e-12);
        }
        assert!(
            Affine::<Local, Document>::new([1., 0., 1., 1e-16, 0., 0.])
                .unwrap()
                .inverse()
                .is_err()
        );
        assert!(translation(f64::INFINITY, 0.).is_err());
    }
    #[test]
    fn svg_clockwise_rotation_and_vectors() {
        let m = rotation(90., Point::new(0., 0.).unwrap()).unwrap();
        let p = m.point(Point::new(1., 0.).unwrap()).unwrap();
        assert!(p.x.abs() < 1e-14 && (p.y - 1.).abs() < 1e-14);
        let m = Affine::<Local, Document>::new([2., 0., 0., 3., 10., 20.]).unwrap();
        assert_eq!(
            m.vector(Vector::new(1., 2.).unwrap()).unwrap(),
            Vector::new(2., 6.).unwrap()
        );
    }
    #[test]
    fn ordered_path_topology_and_zero_identity_are_checked() {
        let a = Anchor {
            id: AnchorId(2),
            point: Point::new(0., 0.).unwrap(),
            incoming: HandleMode::Free,
            outgoing: HandleMode::Free,
            symmetrical: false,
        };
        let mut path = Path {
            subpaths: vec![Subpath {
                id: SubpathId(1),
                anchors: vec![a],
                segments: vec![Segment {
                    id: SegmentId(3),
                    start: AnchorId(2),
                    end: AnchorId(2),
                    kind: SegmentKind::Close,
                }],
                closed: true,
            }],
        };
        path.validate().unwrap();
        path.subpaths[0].closed = false;
        assert!(path.validate().is_err());
        path.subpaths[0].closed = true;
        path.subpaths[0].segments[0].start = AnchorId(4);
        assert!(path.validate().is_err());
        path.subpaths[0].segments[0].start = AnchorId(2);
        path.subpaths[0].id = SubpathId(0);
        assert!(path.validate().is_err());
    }
    #[test]
    fn numerical_envelope_rejects_translation_cancellation_and_lost_motion() {
        let map = Affine::<Local, Document>::new([1., 0., 0., 1., 1e100, 0.]).unwrap();
        assert!(checked_document_point(map, Point::new(1., 0.).unwrap()).is_err());
        assert!(
            apply_document_transform(translation(1., 0.).unwrap(), Point::new(1e20, 0.).unwrap())
                .is_err()
        );
        assert_eq!(
            rotation(360., Point::new(1e20, 0.).unwrap())
                .unwrap()
                .values(),
            Affine::<Document, Document>::identity().values()
        );
    }
}
