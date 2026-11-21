// SPDX-License-Identifier: GPL-3.0-or-later
//! Root-space curve queries. Analytic bounds; bounded closest-point and length refinement.
use crate::*;
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds<S = Document> {
    pub min: Point<S>,
    pub max: Point<S>,
}
impl<S: Copy + PartialEq> Bounds<S> {
    pub fn point(p: Point<S>) -> Self {
        Self { min: p, max: p }
    }
    pub fn include(&mut self, p: Point<S>) {
        self.min.x = self.min.x.min(p.x);
        self.min.y = self.min.y.min(p.y);
        self.max.x = self.max.x.max(p.x);
        self.max.y = self.max.y.max(p.y);
    }
    pub fn union(&mut self, b: Self) {
        self.include(b.min);
        self.include(b.max);
    }
    pub fn center(self) -> Result<Point<S>> {
        Point::new(
            self.min.x / 2. + self.max.x / 2.,
            self.min.y / 2. + self.max.y / 2.,
        )
    }
    fn distance(self, p: Point<S>) -> f64 {
        (self.min.x - p.x)
            .max(0.)
            .max(p.x - self.max.x)
            .hypot((self.min.y - p.y).max(0.).max(p.y - self.max.y))
    }
}
#[derive(Clone, Debug)]
pub enum Curve<S = Document> {
    Line(Point<S>, Point<S>),
    Quadratic([Point<S>; 3]),
    Cubic([Point<S>; 4]),
    Arc {
        center: Point<S>,
        u: Vector<S>,
        v: Vector<S>,
        start: f64,
        sweep: f64,
    },
}
fn lerp<S: Copy>(a: Point<S>, b: Point<S>, t: f64) -> Result<Point<S>> {
    Point::new(a.x * (1. - t) + b.x * t, a.y * (1. - t) + b.y * t)
}
impl Curve<Document> {
    pub fn from_segment(path: &Path, seg: &Segment, map: Affine<Local, Document>) -> Result<Self> {
        let a = path
            .anchor(seg.start)
            .ok_or_else(|| Error("missing curve start".into()))?
            .point;
        let b = path
            .anchor(seg.end)
            .ok_or_else(|| Error("missing curve end".into()))?
            .point;
        Ok(match seg.kind {
            SegmentKind::Line | SegmentKind::Close => Self::Line(map.point(a)?, map.point(b)?),
            SegmentKind::Quadratic { control } => {
                Self::Quadratic([map.point(a)?, map.point(control)?, map.point(b)?])
            }
            SegmentKind::Cubic { first, second } => Self::Cubic([
                map.point(a)?,
                map.point(first)?,
                map.point(second)?,
                map.point(b)?,
            ]),
            SegmentKind::Arc {
                rx,
                ry,
                rotation,
                large,
                sweep,
            } => {
                if rx == 0. || ry == 0. || a == b {
                    return Ok(Self::Line(map.point(a)?, map.point(b)?));
                }
                let (mut rx, mut ry) = (rx.abs(), ry.abs());
                let (s, c) = rotation.rem_euclid(360.).to_radians().sin_cos();
                let dx = a.x / 2. - b.x / 2.;
                let dy = a.y / 2. - b.y / 2.;
                let x = c * dx + s * dy;
                let y = -s * dx + c * dy;
                let mut lambda = (x / rx).powi(2) + (y / ry).powi(2);
                finite(&[lambda])?;
                if lambda > 1. {
                    let scale = lambda.sqrt();
                    rx *= scale;
                    ry *= scale;
                    lambda = (x / rx).powi(2) + (y / ry).powi(2);
                }
                if lambda <= 0. {
                    return Err(Error("arc center numerically unresolved".into()));
                }
                let sign = if large == sweep { -1. } else { 1. };
                let factor = sign * ((1. - lambda).max(0.) / lambda).sqrt();
                let cx = factor * rx * (y / ry);
                let cy = -factor * ry * (x / rx);
                let center = map.point(Point::new(
                    c * cx - s * cy + a.x / 2. + b.x / 2.,
                    s * cx + c * cy + a.y / 2. + b.y / 2.,
                )?)?;
                let ux = (x - cx) / rx;
                let uy = (y - cy) / ry;
                let vx = (-x - cx) / rx;
                let vy = (-y - cy) / ry;
                let start = uy.atan2(ux);
                let mut angle = (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
                if sweep && angle < 0. {
                    angle += std::f64::consts::TAU;
                }
                if !sweep && angle > 0. {
                    angle -= std::f64::consts::TAU;
                }
                Self::Arc {
                    center,
                    u: map.vector(Vector::new(rx * c, rx * s)?)?,
                    v: map.vector(Vector::new(-ry * s, ry * c)?)?,
                    start,
                    sweep: angle,
                }
            }
        })
    }
}
impl<S: Copy + PartialEq> Curve<S> {
    pub fn transformed<T: Copy + PartialEq>(&self, map: Affine<S, T>) -> Result<Curve<T>> {
        Ok(match *self {
            Self::Line(a, b) => Curve::Line(map.point(a)?, map.point(b)?),
            Self::Quadratic(p) => {
                Curve::Quadratic([map.point(p[0])?, map.point(p[1])?, map.point(p[2])?])
            }
            Self::Cubic(p) => Curve::Cubic([
                map.point(p[0])?,
                map.point(p[1])?,
                map.point(p[2])?,
                map.point(p[3])?,
            ]),
            Self::Arc {
                center,
                u,
                v,
                start,
                sweep,
            } => Curve::Arc {
                center: map.point(center)?,
                u: map.vector(u)?,
                v: map.vector(v)?,
                start,
                sweep,
            },
        })
    }
    pub fn at(&self, t: f64) -> Result<Point<S>> {
        finite(&[t])?;
        match *self {
            Self::Line(a, b) => lerp(a, b, t),
            Self::Quadratic(p) => lerp(lerp(p[0], p[1], t)?, lerp(p[1], p[2], t)?, t),
            Self::Cubic(p) => {
                let a = lerp(p[0], p[1], t)?;
                let b = lerp(p[1], p[2], t)?;
                let c = lerp(p[2], p[3], t)?;
                lerp(lerp(a, b, t)?, lerp(b, c, t)?, t)
            }
            Self::Arc {
                center,
                u,
                v,
                start,
                sweep,
            } => {
                let (s, c) = (start + sweep * t).sin_cos();
                Point::new(center.x + u.x * c + v.x * s, center.y + u.y * c + v.y * s)
            }
        }
    }
    pub fn bounds(&self) -> Result<Bounds<S>> {
        self.bounds_between(0., 1.)
    }
    pub fn bounds_between(&self, t0: f64, t1: f64) -> Result<Bounds<S>> {
        if !t0.is_finite() || !t1.is_finite() || t0 < 0. || t1 > 1. || t0 > t1 {
            return Err(Error("invalid curve parameter interval".into()));
        }
        let mut bounds = Bounds::point(self.at(t0)?);
        bounds.include(self.at(t1)?);
        let mut candidates = Vec::new();
        match self {
            Self::Line(..) => (),
            Self::Quadratic(p) => {
                for axis in 0..2 {
                    let v = |i: usize| if axis == 0 { p[i].x } else { p[i].y };
                    let scale = v(0).abs().max(v(1).abs()).max(v(2).abs());
                    if scale == 0. {
                        continue;
                    }
                    let (p0, p1, p2) = (v(0) / scale, v(1) / scale, v(2) / scale);
                    let denominator = p0 - 2. * p1 + p2;
                    if denominator != 0. {
                        candidates.push((p0 - p1) / denominator);
                    }
                }
            }
            Self::Cubic(p) => {
                for axis in 0..2 {
                    let v = |i: usize| if axis == 0 { p[i].x } else { p[i].y };
                    let coordinate_scale =
                        v(0).abs().max(v(1).abs()).max(v(2).abs()).max(v(3).abs());
                    if coordinate_scale == 0. {
                        continue;
                    }
                    let (p0, p1, p2, p3) = (
                        v(0) / coordinate_scale,
                        v(1) / coordinate_scale,
                        v(2) / coordinate_scale,
                        v(3) / coordinate_scale,
                    );
                    let a = -p0 + 3. * p1 - 3. * p2 + p3;
                    let b = 2. * (p0 - 2. * p1 + p2);
                    let c = p1 - p0;
                    finite(&[a, b, c])?;
                    let scale = a.abs().max(b.abs()).max(c.abs());
                    if scale == 0. {
                        continue;
                    }
                    let (a, b, c) = (a / scale, b / scale, c / scale);
                    if a == 0. {
                        if b != 0. {
                            candidates.push(-c / b);
                        }
                        continue;
                    }
                    let disc = b * b - 4. * a * c;
                    let envelope = 32. * f64::EPSILON * (b * b + (4. * a * c).abs()).max(1.);
                    if disc < -envelope {
                        continue;
                    }
                    let root = disc.max(0.).sqrt();
                    let q = -0.5 * (b + root.copysign(b));
                    if q == 0. {
                        candidates.push(-b / (2. * a));
                    } else {
                        candidates.extend([q / a, c / q]);
                    }
                }
            }
            Self::Arc {
                u, v, start, sweep, ..
            } => {
                for angle in [
                    v.x.atan2(u.x),
                    v.x.atan2(u.x) + std::f64::consts::PI,
                    v.y.atan2(u.y),
                    v.y.atan2(u.y) + std::f64::consts::PI,
                ] {
                    for turn in -2..=2 {
                        let t = (angle + turn as f64 * std::f64::consts::TAU - start) / sweep;
                        if t.is_finite() {
                            candidates.push(t);
                        }
                    }
                }
            }
        }
        for t in candidates {
            if t > t0 && t < t1 {
                bounds.include(self.at(t)?);
            }
        }
        let magnitude = bounds
            .min
            .x
            .abs()
            .max(bounds.min.y.abs())
            .max(bounds.max.x.abs())
            .max(bounds.max.y.abs())
            .max(1.);
        let pad = 128. * f64::EPSILON * magnitude;
        bounds.min = Point::new(bounds.min.x - pad, bounds.min.y - pad)?;
        bounds.max = Point::new(bounds.max.x + pad, bounds.max.y + pad)?;
        Ok(bounds)
    }
    /// Distance minimization certificate in this coordinate space, tolerance>floating floor.
    pub fn closest(&self, p: Point<S>, tolerance: f64) -> Result<(Point<S>, f64)> {
        self.closest_with_budget(p, tolerance, &mut 0)
    }
    pub fn closest_with_budget(
        &self,
        p: Point<S>,
        tolerance: f64,
        work: &mut usize,
    ) -> Result<(Point<S>, f64)> {
        finite(&[p.x, p.y])?;
        if tolerance <= 0. || !tolerance.is_finite() {
            return Err(Error("invalid pick tolerance".into()));
        }
        if let Self::Line(a, b) = self {
            let (x, y) = (b.x - a.x, b.y - a.y);
            let length = x.hypot(y);
            finite(&[length])?;
            if length == 0. {
                return Ok((*a, 0.));
            }
            let along = (p.x - a.x) * (x / length) + (p.y - a.y) * (y / length);
            finite(&[along])?;
            let t = (along / length).clamp(0., 1.);
            return Ok((self.at(t)?, t));
        }
        let mut best = (self.at(0.)?, 0.);
        let mut distance = (best.0.x - p.x).hypot(best.0.y - p.y);
        let mut pending = std::collections::BinaryHeap::new();
        pending.push(std::cmp::Reverse((
            self.bounds()?.distance(p).to_bits(),
            0_f64.to_bits(),
            1_f64.to_bits(),
            0_u32,
        )));
        while let Some(std::cmp::Reverse((lower, a, b, depth))) = pending.pop() {
            let lower = f64::from_bits(lower);
            if distance - lower <= tolerance {
                continue;
            }
            *work += 1;
            if *work > 1_000_000 || depth >= 32 {
                return Err(Error("closest-point refinement budget exceeded".into()));
            }
            let (a, b) = (f64::from_bits(a), f64::from_bits(b));
            let mid = a / 2. + b / 2.;
            for t in [mid, b] {
                let point = self.at(t)?;
                let d = (point.x - p.x).hypot(point.y - p.y);
                if d < distance {
                    distance = d;
                    best = (point, t);
                }
            }
            for (lo, hi) in [(a, mid), (mid, b)] {
                let lower = self.bounds_between(lo, hi)?.distance(p);
                if lower < distance - tolerance {
                    pending.push(std::cmp::Reverse((
                        lower.to_bits(),
                        lo.to_bits(),
                        hi.to_bits(),
                        depth + 1,
                    )));
                }
            }
        }
        Ok(best)
    }
    pub fn length_interval(&self, tolerance: f64) -> Result<(f64, f64)> {
        self.length_interval_with_budget(tolerance, &mut 0)
    }
    pub fn length_interval_with_budget(
        &self,
        tolerance: f64,
        work: &mut usize,
    ) -> Result<(f64, f64)> {
        if !tolerance.is_finite() || tolerance <= 0. {
            return Err(Error("invalid length tolerance".into()));
        }
        let controls = match *self {
            Self::Line(a, b) => {
                *work += 1;
                if *work > 1_000_000 {
                    return Err(Error("arc-length work budget exceeded".into()));
                }
                let range = norm_interval(a, b)?;
                return if range.1 - range.0 <= tolerance {
                    Ok(range)
                } else {
                    Err(Error(
                        "line length exceeds requested numeric envelope".into(),
                    ))
                };
            }
            Self::Quadratic(p) => [
                p[0],
                lerp(p[0], p[1], 2. / 3.)?,
                lerp(p[2], p[1], 2. / 3.)?,
                p[2],
            ],
            Self::Cubic(p) => p,
            Self::Arc { .. } => {
                return Err(Error(
                    "connected influence on elliptical arcs is not yet supported".into(),
                ));
            }
        };
        if controls.iter().all(|p| *p == controls[0]) {
            return Ok((0., 0.));
        }
        let mut leaves = vec![(controls, 0_u32)];
        for _ in 0..1_000_000 {
            let mut lower = 0.;
            let mut upper = 0.;
            let mut worst = (0., 0);
            for (i, (p, _)) in leaves.iter().enumerate() {
                *work += 1;
                if *work > 1_000_000 {
                    return Err(Error("arc-length work budget exceeded".into()));
                }
                let lo = norm_interval(p[0], p[3])?.0;
                let mut hi = 0.;
                for pair in p.windows(2) {
                    hi = (hi + norm_interval(pair[0], pair[1])?.1).next_up();
                }
                lower = (lower + lo).next_down().max(0.);
                upper = (upper + hi).next_up();
                if hi - lo > worst.0 {
                    worst = (hi - lo, i);
                }
            }
            if upper - lower <= tolerance {
                return Ok((lower, upper));
            }
            if leaves.len() >= 16_384 || leaves[worst.1].1 >= 32 {
                return Err(Error(
                    "arc-length refinement/numeric budget exceeded".into(),
                ));
            }
            let (p, depth) = leaves.remove(worst.1);
            let a = lerp(p[0], p[1], 0.5)?;
            let b = lerp(p[1], p[2], 0.5)?;
            let c = lerp(p[2], p[3], 0.5)?;
            let d = lerp(a, b, 0.5)?;
            let e = lerp(b, c, 0.5)?;
            let f = lerp(d, e, 0.5)?;
            leaves.insert(worst.1, ([f, e, c, p[3]], depth + 1));
            leaves.insert(worst.1, ([p[0], a, d, f], depth + 1));
        }
        Err(Error("arc-length work budget exceeded".into()))
    }
}
pub fn norm_interval<S: Copy>(a: Point<S>, b: Point<S>) -> Result<(f64, f64)> {
    finite(&[a.x, a.y, b.x, b.y])?;
    if a.x == b.x && a.y == b.y {
        return Ok((0., 0.));
    }
    let length = (a.x - b.x).hypot(a.y - b.y);
    let pad = 16.
        * f64::EPSILON
        * a.x
            .abs()
            .max(a.y.abs())
            .max(b.x.abs())
            .max(b.y.abs())
            .max(1.);
    finite(&[length, pad, length + pad])?;
    Ok(((length - pad).next_down().max(0.), (length + pad).next_up()))
}
pub fn path_bounds(path: &Path, map: Affine<Local, Document>) -> Result<Bounds> {
    let mut result = None;
    for sub in &path.subpaths {
        for anchor in &sub.anchors {
            let p = map.point(anchor.point)?;
            result.get_or_insert(Bounds::point(p)).include(p);
        }
        for segment in &sub.segments {
            let b = Curve::from_segment(path, segment, map)?.bounds()?;
            if let Some(ref mut result) = result {
                result.union(b);
            } else {
                result = Some(b);
            }
        }
    }
    result.ok_or_else(|| Error("empty path has no bounds".into()))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extrema_arc_and_bounded_length() {
        let p = |x, y| Point::<Document>::new(x, y).unwrap();
        let c = Curve::Cubic([p(0., 0.), p(0., 10.), p(10., 10.), p(10., 0.)]);
        assert!((c.bounds().unwrap().max.y - 7.5).abs() < 1e-10);
        let back = Curve::Cubic([p(0., 0.), p(10., 0.), p(-10., 0.), p(1., 0.)]);
        let (lo, hi) = back.length_interval(1e-5).unwrap();
        assert!(lo > 1. && hi - lo <= 1e-5);
        let arc = Curve::Arc {
            center: p(0., 0.),
            u: Vector::new(100., 0.).unwrap(),
            v: Vector::new(0., 100.).unwrap(),
            start: 0.,
            sweep: std::f64::consts::FRAC_PI_2,
        };
        let (q, _) = arc.closest(p(70., 70.), 0.001).unwrap();
        assert!((q.x - 70.710678).abs() < 0.01 && (q.y - 70.710678).abs() < 0.01);
    }
}
#[cfg(test)]
mod regression_tests {
    use super::*;
    #[test]
    fn huge_extrema_numeric_floor_and_shared_budgets() {
        let p = |x, y| Point::<Document>::new(x, y).unwrap();
        let q = Curve::Quadratic([p(0., 0.), p(0., 1e308), p(0., 0.)]);
        assert!(q.bounds().unwrap().max.y >= 5e307);
        let line = Curve::Line(p(1e12, 0.), p(1e12 + 1., 0.));
        assert!(line.length_interval(1e-6).is_err());
        assert!(line.length_interval(0.).is_err());
        assert_eq!(
            Curve::Line(p(0., 0.), p(0., 0.))
                .length_interval(1e-16)
                .unwrap(),
            (0., 0.)
        );
        assert_eq!(
            Curve::Cubic([p(3., 4.); 4]).length_interval(1e-16).unwrap(),
            (0., 0.)
        );
        assert!(
            line.length_interval_with_budget(1., &mut 1_000_000)
                .is_err()
        );
        assert!(
            q.closest_with_budget(p(0., 1.), 1e-3, &mut 1_000_000)
                .is_err()
        );
    }
}

#[cfg(test)]
mod line_projection_tests {
    use super::*;
    #[test]
    fn closest_line_projects_without_refinement_and_handles_clamps_and_collapse() {
        let a = Point::<Document>::new(1e16, 20.).unwrap();
        let b = Point::new(1e16 + 100., 20.).unwrap();
        let c = Curve::Line(a, b);
        let mut work = 0;
        let (p, t) = c
            .closest_with_budget(Point::new(1e16 + 40., 30.).unwrap(), 0.001, &mut work)
            .unwrap();
        assert_eq!(p, Point::new(1e16 + 40., 20.).unwrap());
        assert!((t - 0.4).abs() < 1e-12);
        assert_eq!(work, 0);
        assert_eq!(
            c.closest(Point::new(1e16 - 10., 20.).unwrap(), 0.01)
                .unwrap(),
            (a, 0.)
        );
        assert_eq!(
            c.closest(Point::new(1e16 + 110., 20.).unwrap(), 0.01)
                .unwrap(),
            (b, 1.)
        );
        assert_eq!(Curve::Line(a, a).closest(b, 0.01).unwrap(), (a, 0.));
    }
}
