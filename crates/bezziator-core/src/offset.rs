// SPDX-License-Identifier: GPL-3.0-or-later
//! Sampled parallel curves with explicit local loop cleanup; not a Boolean solver.
use crate::{
    anchor_motion as motion,
    curves::Curve,
    topology::{PathCopy, selected_pieces},
    *,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};
mod crossings;
const MAX_POINTS: usize = 8192;
#[derive(Clone, Debug, Default)]
pub struct OffsetSlots {
    pub object: Option<ObjectId>,
    // Distinguish selected runs as well as islands of the same source contour.
    subpaths: BTreeMap<(usize, usize), Slots>,
}
#[derive(Clone, Debug)]
struct Slots {
    id: SubpathId,
    nodes: Vec<AnchorId>,
    edges: Vec<SegmentId>,
}
#[derive(Debug)]
pub struct OffsetBudget {
    work: usize,
    points: usize,
    deadline: Instant,
}
impl Default for OffsetBudget {
    fn default() -> Self {
        Self {
            work: 0,
            points: 0,
            deadline: Instant::now() + Duration::from_secs(2),
        }
    }
}
impl OffsetBudget {
    fn tick(&mut self) -> Result<()> {
        self.work += 1;
        if self.work > motion::MAX_WORK || Instant::now() > self.deadline {
            return Err(Error(
                "Offset calculation limit reached; reduce distance or loosen tolerance".into(),
            ));
        }
        Ok(())
    }
    fn point(&mut self) -> Result<()> {
        self.tick()?;
        self.points += 1;
        if self.points > MAX_POINTS {
            return Err(Error(
                "Offset sample limit reached; loosen tolerance".into(),
            ));
        }
        Ok(())
    }
}
#[derive(Clone, Debug)]
pub struct OffsetResult {
    pub copy: PathCopy,
    pub sampled_deviation: f64,
    pub removed_loops: usize,
    pub bevels: usize,
    pub source_ids: BTreeSet<u128>,
}
#[derive(Clone, Debug)]
struct Sample {
    point: Point<Document>,
    anchor: Option<AnchorId>,
    edge: Option<SegmentId>,
    corner: bool,
}
fn delta(a: Point<Document>, b: Point<Document>) -> (f64, f64) {
    (b.x - a.x, b.y - a.y)
}
fn cross(a: (f64, f64), b: (f64, f64)) -> f64 {
    a.0 * b.1 - a.1 * b.0
}
fn distance(a: Point<Document>, b: Point<Document>) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}
fn line_distance(p: Point<Document>, a: Point<Document>, b: Point<Document>) -> f64 {
    let v = delta(a, b);
    let w = delta(a, p);
    let n = v.0.hypot(v.1);
    if n == 0. {
        return distance(p, a);
    }
    let unit = (v.0 / n, v.1 / n);
    let along = (w.0 * unit.0 + w.1 * unit.1).clamp(0., n);
    (w.0 - along * unit.0).hypot(w.1 - along * unit.1)
}
fn direction(c: &Curve, t: f64) -> Result<(f64, f64)> {
    let v = match c {
        Curve::Line(a, b) => delta(*a, *b),
        Curve::Cubic(p) => {
            let q = 1. - t;
            (
                3. * q * q * (p[1].x - p[0].x)
                    + 6. * q * t * (p[2].x - p[1].x)
                    + 3. * t * t * (p[3].x - p[2].x),
                3. * q * q * (p[1].y - p[0].y)
                    + 6. * q * t * (p[2].y - p[1].y)
                    + 3. * t * t * (p[3].y - p[2].y),
            )
        }
        _ => {
            return Err(Error(
                "Offset supports Line/Cubic; convert Q/Arc explicitly".into(),
            ));
        }
    };
    let d = motion::unit(v.0, v.1)?.or(if t == 0. {
        motion::endpoint_direction(c, false)?
    } else if t == 1. {
        motion::endpoint_direction(c, true)?
    } else {
        None
    });
    d.ok_or_else(|| {
        Error("Offset has an undefined tangent/cusp; split or adjust that curve".into())
    })
}
fn drawable(c: &Curve) -> bool {
    match c {
        Curve::Line(a, b) => a != b,
        Curve::Cubic(p) => p[1..].iter().any(|q| *q != p[0]),
        _ => true,
    }
}
fn straight_source(c: &Curve) -> bool {
    let Curve::Cubic(p) = c else {
        return true;
    };
    let v = delta(p[0], p[3]);
    let length = v.0.hypot(v.1);
    if length == 0. {
        return false;
    }
    let mut previous = 0.;
    for point in &p[1..] {
        let w = delta(p[0], *point);
        let along = (w.0 * v.0 / length + w.1 * v.1 / length) / length;
        if line_distance(*point, p[0], p[3]) > 128. * f64::EPSILON * length
            || along + 128. * f64::EPSILON < previous
            || along > 1. + 128. * f64::EPSILON
        {
            return false;
        }
        previous = along;
    }
    true
}
fn parallel(c: &Curve, t: f64, amount: f64) -> Result<Point<Document>> {
    let p = c.at(t)?;
    let u = direction(c, t)?;
    Point::new(p.x + amount * u.1, p.y - amount * u.0)
}
#[allow(clippy::too_many_arguments)]
fn sample_interval(
    c: &Curve,
    amount: f64,
    a: f64,
    b: f64,
    p: Point<Document>,
    q: Point<Document>,
    tol: f64,
    depth: usize,
    out: &mut Vec<Point<Document>>,
    budget: &mut OffsetBudget,
) -> Result<()> {
    budget.tick()?;
    let mut flat = true;
    let u = direction(c, a)?;
    let v = direction(c, b)?;
    if u.0 * v.0 + u.1 * v.1 < 0.995 {
        flat = false;
    }
    for f in [0.25, 0.5, 0.75] {
        let t = a + (b - a) * f;
        let x = parallel(c, t, amount)?;
        if line_distance(x, p, q) > tol {
            flat = false;
        }
    }
    if flat {
        budget.point()?;
        out.push(q);
        return Ok(());
    }
    if depth >= 18 {
        return Err(Error(
            "Offset refinement cannot resolve curvature/cusp at this tolerance".into(),
        ));
    }
    let m = (a + b) / 2.;
    let r = parallel(c, m, amount)?;
    sample_interval(c, amount, a, m, p, r, tol, depth + 1, out, budget)?;
    sample_interval(c, amount, m, b, r, q, tol, depth + 1, out, budget)
}
fn sampled(
    c: &Curve,
    amount: f64,
    tolerance: f64,
    budget: &mut OffsetBudget,
) -> Result<Vec<Point<Document>>> {
    let p = parallel(c, 0., amount)?;
    let q = parallel(c, 1., amount)?;
    let mut points = vec![p];
    budget.point()?;
    sample_interval(c, amount, 0., 1., p, q, tolerance, 0, &mut points, budget)?;
    Ok(points)
}
fn area(points: &[Point<Document>]) -> f64 {
    let base = points[0];
    (0..points.len())
        .map(|i| {
            cross(
                delta(base, points[i]),
                delta(base, points[(i + 1) % points.len()]),
            )
        })
        .sum::<f64>()
        / 2.
}
fn inside(points: &[Point<Document>], p: Point<Document>) -> bool {
    let mut yes = false;
    for i in 0..points.len() {
        let a = points[i];
        let b = points[(i + 1) % points.len()];
        if (a.y > p.y) != (b.y > p.y) && p.x - a.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) {
            yes = !yes;
        }
    }
    yes
}
#[derive(Clone, Copy)]
struct Crossing;
// Practical polyline predicate in displacement coordinates. Ambiguous touches/overlaps
// fail when cleanup/filled-boundary classification needs a definite answer.
fn intersection(
    a: Point<Document>,
    b: Point<Document>,
    c: Point<Document>,
    d: Point<Document>,
) -> Result<Option<(Point<Document>, bool)>> {
    let u = delta(a, b);
    let v = delta(c, d);
    let w = delta(a, c);
    let den = cross(u, v);
    finite(&[den])?;
    let scale =
        u.0.abs()
            .max(u.1.abs())
            .max(v.0.abs())
            .max(v.1.abs())
            .max(1.);
    let eps = 128. * f64::EPSILON * scale * scale;
    finite(&[eps, cross(w, u), cross(w, v)])?;
    if den.abs() <= eps {
        if cross(w, u).abs() <= eps
            && ([a, b]
                .iter()
                .any(|p| line_distance(*p, c, d) <= 128. * f64::EPSILON * scale)
                || [c, d]
                    .iter()
                    .any(|p| line_distance(*p, a, b) <= 128. * f64::EPSILON * scale))
        {
            return Err(Error(
                "Offset has touching/overlapping sampled edges; cleanup is ambiguous".into(),
            ));
        }
        return Ok(None);
    }
    let t = cross(w, v) / den;
    let s = cross(w, u) / den;
    let e = 128. * f64::EPSILON;
    if (-e..=1. + e).contains(&t) && (-e..=1. + e).contains(&s) {
        return Ok(Some((
            Point::new(a.x + t * u.0, a.y + t * u.1)?,
            t > e && t < 1. - e && s > e && s < 1. - e,
        )));
    }
    Ok(None)
}
fn crossing(
    points: &[Point<Document>],
    closed: bool,
    budget: &mut OffsetBudget,
) -> Result<Option<Crossing>> {
    let n = points.len() - usize::from(!closed);
    for i in 0..n {
        budget.tick()?;
        for j in i + 1..n {
            if j == i + 1 || closed && i == 0 && j + 1 == n {
                continue;
            }
            if disjoint_edges(
                points[i],
                points[(i + 1) % points.len()],
                points[j],
                points[(j + 1) % points.len()],
            ) {
                continue;
            }
            budget.tick()?;
            if let Some((_, strict)) = intersection(
                points[i],
                points[(i + 1) % points.len()],
                points[j],
                points[(j + 1) % points.len()],
            )? {
                if !strict {
                    return Err(Error(
                        "Offset sampled edges touch; cleanup cannot choose a loop safely".into(),
                    ));
                }
                return Ok(Some(Crossing));
            }
        }
    }
    Ok(None)
}
fn separate_contours(
    a: &[Point<Document>],
    b: &[Point<Document>],
    budget: &mut OffsetBudget,
) -> Result<()> {
    for i in 0..a.len() {
        budget.tick()?;
        for j in 0..b.len() {
            if disjoint_edges(a[i], a[(i + 1) % a.len()], b[j], b[(j + 1) % b.len()]) {
                continue;
            }
            budget.tick()?;
            if intersection(a[i], a[(i + 1) % a.len()], b[j], b[(j + 1) % b.len()])?.is_some() {
                return Err(Error(
                    "Closed compound contours intersect/touch; offset needs unambiguous nesting"
                        .into(),
                ));
            }
        }
    }
    Ok(())
}
// Conservative broad phase, including the endpoint/touch floor used by intersection.
// Disjoint pairs need no determinant/refinement work; ambiguous pairs still use the
// original predicate and retain source-order crossing/cleanup decisions.
fn disjoint_edges(
    a: Point<Document>,
    b: Point<Document>,
    c: Point<Document>,
    d: Point<Document>,
) -> bool {
    let scale = (b.x - a.x)
        .abs()
        .max((b.y - a.y).abs())
        .max((d.x - c.x).abs())
        .max((d.y - c.y).abs())
        .max(1.);
    let pad = 256. * f64::EPSILON * scale;
    a.x.max(b.x) + pad < c.x.min(d.x)
        || c.x.max(d.x) + pad < a.x.min(b.x)
        || a.y.max(b.y) + pad < c.y.min(d.y)
        || c.y.max(d.y) + pad < a.y.min(b.y)
}
#[derive(Clone)]
struct Fitted {
    curve: Curve,
    start: Option<AnchorId>,
    end: Option<AnchorId>,
    origin: Option<SegmentId>,
}
struct Boundary {
    curves: Vec<Fitted>,
    polarity: i8,
}
struct Contour {
    piece: usize,
    island: usize,
    polarity: i8,
    curves: Vec<Fitted>,
    closed: bool,
}
fn velocity(c: &Curve, t: f64) -> (f64, f64) {
    match c {
        Curve::Line(a, b) => delta(*a, *b),
        Curve::Cubic(p) => {
            let q = 1. - t;
            (
                3. * q * q * (p[1].x - p[0].x)
                    + 6. * q * t * (p[2].x - p[1].x)
                    + 3. * t * t * (p[3].x - p[2].x),
                3. * q * q * (p[1].y - p[0].y)
                    + 6. * q * t * (p[2].y - p[1].y)
                    + 3. * t * t * (p[3].y - p[2].y),
            )
        }
        _ => (0., 0.),
    }
}
// Q=P+d*(vy,-vx)/|v| has Q'=(1+d*cross(v,v')/|v|^3)*v.
// Reject unresolved nonregular curved offsets instead of inventing forward
// endpoint tangents. Collapsed endpoint derivatives use a factorized admission
// and the independently checked sampled route, not analytic endpoint tangents.
fn forward_offset(c: &Curve, t: f64, amount: f64) -> bool {
    let Curve::Cubic(p) = c else {
        return true;
    };
    let v = velocity(c, t);
    let a = (
        6. * ((1. - t) * (p[2].x - 2. * p[1].x + p[0].x) + t * (p[3].x - 2. * p[2].x + p[1].x)),
        6. * ((1. - t) * (p[2].y - 2. * p[1].y + p[0].y) + t * (p[3].y - 2. * p[2].y + p[1].y)),
    );
    let speed = v.0.hypot(v.1);
    let factor = 1. + amount * cross(v, a) / speed.powi(3);
    speed > 0. && factor.is_finite() && factor > 1e-8
}
fn regular_offset(c: &Curve, amount: f64, depth: usize, budget: &mut OffsetBudget) -> Result<bool> {
    budget.tick()?;
    let Curve::Cubic(p) = c else {
        return Ok(true);
    };
    if p[0] == p[1] || p[2] == p[3] {
        // v=t*w or v=(1-t)*w, with linear w. The curvature numerator
        // has the sign of cross(w,w'); a nonnegative d*cross makes g>=1.
        let (u, v) = if p[0] == p[1] {
            let u = delta(p[0], p[2]);
            let v = delta(p[2], p[3]);
            ((6. * u.0, 6. * u.1), (3. * v.0, 3. * v.1))
        } else {
            let u = delta(p[0], p[1]);
            let v = delta(p[1], p[3]);
            ((3. * u.0, 3. * u.1), (6. * v.0, 6. * v.1))
        };
        let min_speed = line_distance(
            Point::new(0., 0.)?,
            Point::new(u.0, u.1)?,
            Point::new(v.0, v.1)?,
        );
        let numerator = amount * cross(u, v);
        return Ok(min_speed > 0. && numerator.is_finite() && numerator >= 0.);
    }
    if !forward_offset(c, 0., amount)
        || !forward_offset(c, 0.5, amount)
        || !forward_offset(c, 1., amount)
    {
        return Ok(false);
    }
    let v = [delta(p[0], p[1]), delta(p[1], p[2]), delta(p[2], p[3])].map(|v| (3. * v.0, 3. * v.1));
    let acc = [
        (2. * (v[1].0 - v[0].0), 2. * (v[1].1 - v[0].1)),
        (2. * (v[2].0 - v[1].0), 2. * (v[2].1 - v[1].1)),
    ];
    let axis_min = |axis: usize| {
        let values = v.map(|v| if axis == 0 { v.0 } else { v.1 });
        let min = values.into_iter().fold(f64::INFINITY, f64::min);
        let max = values.into_iter().fold(f64::NEG_INFINITY, f64::max);
        if min > 0. {
            min
        } else if max < 0. {
            -max
        } else {
            0.
        }
    };
    let lower_speed = axis_min(0).hypot(axis_min(1));
    let lower_numerator = v
        .into_iter()
        .flat_map(|v| acc.map(|a| amount * cross(v, a)))
        .fold(f64::INFINITY, f64::min);
    if lower_speed > 0.
        && (lower_numerator >= 0. || 1. + lower_numerator / lower_speed.powi(3) > 1e-8)
    {
        return Ok(true);
    }
    if depth >= 18 {
        return Ok(false);
    }
    let (a, b) = motion::split(c, 0.5)?;
    Ok(regular_offset(&a, amount, depth + 1, budget)?
        && regular_offset(&b, amount, depth + 1, budget)?)
}
// Inflections are useful failed-fit boundaries, not mandatory topology. Work in
// displacement coordinates; stable quadratic roots avoid cancellation.
fn inflection_split(c: &Curve, a: f64, b: f64) -> Option<f64> {
    let Curve::Cubic(p) = c else {
        return None;
    };
    let c = (3. * (p[1].x - p[0].x), 3. * (p[1].y - p[0].y));
    let d = (3. * (p[2].x - p[1].x), 3. * (p[2].y - p[1].y));
    let e = (3. * (p[3].x - p[2].x), 3. * (p[3].y - p[2].y));
    let aa = ((c.0 - 2. * d.0 + e.0) / 3., (c.1 - 2. * d.1 + e.1) / 3.);
    let bb = (d.0 - c.0, d.1 - c.1);
    let (x, y, z) = (-6. * cross(aa, bb), 6. * cross(c, aa), 2. * cross(c, bb));
    let mut roots = vec![];
    if x.abs() <= f64::EPSILON * y.abs().max(z.abs()) {
        if y != 0. {
            roots.push(-z / y);
        }
    } else {
        let discriminant = y * y - 4. * x * z;
        if discriminant > 0. {
            let q = -0.5 * (y + discriminant.sqrt().copysign(y));
            roots.extend([q / x, z / q]);
        }
    }
    roots
        .into_iter()
        .filter(|t| t.is_finite() && *t > a + (b - a) * 0.1 && *t < b - (b - a) * 0.1)
        .min_by(|x, y| {
            (x - (a + b) / 2.)
                .abs()
                .total_cmp(&(y - (a + b) / 2.).abs())
        })
}
// Two nonnegative tangent lengths, with monotone geometric reparameterization.
// Fit stations are deliberately independent of the adaptive verification mesh.
fn tangent_fit(
    c: &Curve,
    amount: f64,
    a: f64,
    b: f64,
    orientation: f64,
    budget: &mut OffsetBudget,
) -> Result<Curve> {
    let points = (0..=16)
        .map(|i| {
            budget.tick()?;
            parallel(c, a + (b - a) * i as f64 / 16., amount)
        })
        .collect::<Result<Vec<_>>>()?;
    let start = points[0];
    let end = points[16];
    let u = direction(c, a)?;
    let v = direction(c, b)?;
    let u = (orientation * u.0, orientation * u.1);
    let v = (orientation * v.0, orientation * v.1);
    let chord = delta(start, end);
    let mut params = (0..=16).map(|i| i as f64 / 16.).collect::<Vec<_>>();
    let mut candidate = Curve::Line(start, end);
    for iteration in 0..8 {
        let (mut c00, mut c01, mut c11, mut x0, mut x1) = (0., 0., 0., 0., 0.);
        for (point, t) in points.iter().zip(&params).skip(1).take(15) {
            budget.tick()?;
            let q = 1. - t;
            let (b1, b2, b3) = (3. * q * q * t, 3. * q * t * t, t * t * t);
            let mut x = (b1 * u.0, b1 * u.1);
            let mut y = (-b2 * v.0, -b2 * v.1);
            let mut rhs = (
                point.x - start.x - (b2 + b3) * chord.0,
                point.y - start.y - (b2 + b3) * chord.1,
            );
            if iteration > 0 {
                let d = velocity(&candidate, *t);
                if let Some(w) = motion::unit(d.0, d.1)? {
                    let n = (-w.1, w.0);
                    let project = |z: (f64, f64)| {
                        let dot = z.0 * n.0 + z.1 * n.1;
                        (dot * n.0, dot * n.1)
                    };
                    x = project(x);
                    y = project(y);
                    rhs = project(rhs);
                }
            }
            c00 += x.0 * x.0 + x.1 * x.1;
            c01 += x.0 * y.0 + x.1 * y.1;
            c11 += y.0 * y.0 + y.1 * y.1;
            x0 += x.0 * rhs.0 + x.1 * rhs.1;
            x1 += y.0 * rhs.0 + y.1 * rhs.1;
        }
        let determinant = c00 * c11 - c01 * c01;
        let mut options = vec![(0., 0.), ((x0 / c00).max(0.), 0.), (0., (x1 / c11).max(0.))];
        if determinant > 1e-14 * c00 * c11 {
            let x = (x0 * c11 - x1 * c01) / determinant;
            let y = (x1 * c00 - x0 * c01) / determinant;
            if x >= 0. && y >= 0. {
                options.push((x, y));
            }
        }
        let (x, y) = options
            .into_iter()
            .filter(|(x, y)| x.is_finite() && y.is_finite())
            .min_by(|(x, y), (u, v)| {
                let cost = |x: f64, y: f64| {
                    c00 * x * x + 2. * c01 * x * y + c11 * y * y - 2. * x0 * x - 2. * x1 * y
                };
                cost(*x, *y).total_cmp(&cost(*u, *v))
            })
            .ok_or_else(|| Error("Offset tangent fit is ill-conditioned".into()))?;
        candidate = Curve::Cubic([
            start,
            Point::new(start.x + u.0 * x, start.y + u.1 * x)?,
            Point::new(end.x - v.0 * y, end.y - v.1 * y)?,
            end,
        ]);
        for i in 1..16 {
            let mut t = params[i];
            for _ in 0..4 {
                budget.tick()?;
                let p = candidate.at(t)?;
                let d = velocity(&candidate, t);
                let den = d.0 * d.0 + d.1 * d.1;
                if den == 0. {
                    break;
                }
                let step = ((p.x - points[i].x) * d.0 + (p.y - points[i].y) * d.1) / den;
                t = (t - step.clamp(-0.1, 0.1)).clamp(params[i - 1], params[i + 1]);
            }
            params[i] = t;
        }
    }
    Ok(candidate)
}
#[allow(clippy::too_many_arguments)]
fn fit_source(
    source: &Curve,
    amount: f64,
    a: f64,
    b: f64,
    start: Option<AnchorId>,
    end: Option<AnchorId>,
    origin: Option<SegmentId>,
    tol: f64,
    depth: usize,
    out: &mut Vec<Fitted>,
    deviation: &mut f64,
    budget: &mut OffsetBudget,
) -> Result<()> {
    fit_source_direction(
        source, amount, a, b, 1., start, end, origin, tol, depth, out, deviation, budget,
    )
}
#[allow(clippy::too_many_arguments)]
fn fit_source_direction(
    source: &Curve,
    amount: f64,
    a: f64,
    b: f64,
    orientation: f64,
    start: Option<AnchorId>,
    end: Option<AnchorId>,
    origin: Option<SegmentId>,
    tol: f64,
    depth: usize,
    out: &mut Vec<Fitted>,
    deviation: &mut f64,
    budget: &mut OffsetBudget,
) -> Result<()> {
    budget.tick()?;
    let p = parallel(source, a, amount)?;
    let q = parallel(source, b, amount)?;
    let mut stations = vec![p];
    budget.point()?;
    sample_interval(
        source,
        amount,
        a,
        b,
        p,
        q,
        tol / 16.,
        0,
        &mut stations,
        budget,
    )?;
    let samples = stations
        .into_iter()
        .map(|point| Sample {
            point,
            anchor: None,
            edge: origin,
            corner: false,
        })
        .collect::<Vec<_>>();
    let mut worst = (0., (a + b) / 2.);
    let fitted: Result<(Curve, f64)> = (|| {
        let candidate = tangent_fit(source, amount, a, b, orientation, budget)?;
        let mut d = fit_deviation(&candidate, &samples, tol, budget)? + tol / 16.;
        let mesh = motion::samples(
            std::slice::from_ref(&candidate),
            tol / 16.,
            &mut budget.work,
        )?;
        let tree = MeshNode::build(&mesh, 0..mesh.len() - 1, budget)?;
        // Actual normal-offset points interleaved with every fitting station;
        // never substitute interpolated polyline points for this independent check.
        for i in 0..32 {
            let t = a + (b - a) * (i as f64 + 0.5) / 32.;
            let p = parallel(source, t, amount)?;
            let mut error = f64::INFINITY;
            tree.nearest(&mesh, p, &mut error, budget)?;
            if error > worst.0 {
                worst = (error, t);
            }
            d = d.max(error + tol / 16.);
        }
        Ok((candidate, d))
    })();
    if let Ok((candidate, d)) = fitted
        && d <= tol
    {
        *deviation = deviation.max(d);
        out.push(Fitted {
            curve: candidate,
            start,
            end,
            origin,
        });
        return Ok(());
    }
    budget.tick()?;
    if depth >= 18 {
        return Err(Error("Offset fit cannot meet tolerance".into()));
    }
    let m = inflection_split(source, a, b).unwrap_or_else(|| {
        if worst.1 > a + (b - a) * 0.1 && worst.1 < b - (b - a) * 0.1 {
            worst.1
        } else {
            (a + b) / 2.
        }
    });
    fit_source_direction(
        source,
        amount,
        a,
        m,
        orientation,
        start,
        None,
        origin,
        tol,
        depth + 1,
        out,
        deviation,
        budget,
    )?;
    fit_source_direction(
        source,
        amount,
        m,
        b,
        orientation,
        None,
        end,
        origin,
        tol,
        depth + 1,
        out,
        deviation,
        budget,
    )
}
fn curve_samples(
    curves: &[Curve],
    tolerance: f64,
    budget: &mut OffsetBudget,
) -> Result<Vec<Point<Document>>> {
    fn leaf(
        curve: &Curve,
        tolerance: f64,
        depth: usize,
        points: &mut Vec<Point<Document>>,
        budget: &mut OffsetBudget,
    ) -> Result<()> {
        budget.tick()?;
        let flat = match curve {
            Curve::Line(..) => true,
            Curve::Cubic(p) => {
                line_distance(p[1], p[0], p[3]).max(line_distance(p[2], p[0], p[3])) <= tolerance
            }
            _ => return Err(Error("Unexpected offset curve".into())),
        };
        if flat && (matches!(curve, Curve::Line(..)) || depth >= 3) {
            if points.len() >= MAX_POINTS {
                return Err(Error(
                    "Offset sample limit reached; loosen tolerance".into(),
                ));
            }
            points.push(curve.at(1.)?);
            return Ok(());
        }
        if depth >= 18 {
            return Err(Error("Offset refinement cannot meet tolerance".into()));
        }
        let (a, b) = motion::split(curve, 0.5)?;
        leaf(&a, tolerance, depth + 1, points, budget)?;
        leaf(&b, tolerance, depth + 1, points, budget)
    }
    let mut points = vec![
        curves
            .first()
            .ok_or_else(|| Error("Offset has no curves".into()))?
            .at(0.)?,
    ];
    budget.tick()?;
    for curve in curves {
        leaf(curve, tolerance, 0, &mut points, budget)?;
    }
    Ok(points)
}
// These fit sources are polylines. Flatten the candidate with a bounded
// control-to-chord error and use exact line distances instead of repeatedly
// solving cubic nearest points. Adding the flatten error makes this a conservative
// bound at the source stations and the sampled candidate stations.
struct MeshNode {
    min: Point<Document>,
    max: Point<Document>,
    range: std::ops::Range<usize>,
    children: Option<(Box<MeshNode>, Box<MeshNode>)>,
}
impl MeshNode {
    fn build(
        points: &[Point<Document>],
        range: std::ops::Range<usize>,
        budget: &mut OffsetBudget,
    ) -> Result<Self> {
        budget.tick()?;
        let mut min = points[range.start];
        let mut max = min;
        for p in &points[range.start..=range.end] {
            budget.tick()?;
            min.x = min.x.min(p.x);
            min.y = min.y.min(p.y);
            max.x = max.x.max(p.x);
            max.y = max.y.max(p.y);
        }
        let children = if range.len() > 4 {
            let m = (range.start + range.end) / 2;
            Some((
                Box::new(Self::build(points, range.start..m, budget)?),
                Box::new(Self::build(points, m..range.end, budget)?),
            ))
        } else {
            None
        };
        Ok(Self {
            min,
            max,
            range,
            children,
        })
    }
    fn bound(&self, p: Point<Document>) -> f64 {
        (self.min.x - p.x)
            .max(0.)
            .max(p.x - self.max.x)
            .hypot((self.min.y - p.y).max(0.).max(p.y - self.max.y))
    }
    fn nearest(
        &self,
        points: &[Point<Document>],
        p: Point<Document>,
        best: &mut f64,
        budget: &mut OffsetBudget,
    ) -> Result<()> {
        budget.tick()?;
        if self.bound(p) >= *best {
            return Ok(());
        }
        if let Some((a, b)) = &self.children {
            let (a, b) = if a.bound(p) <= b.bound(p) {
                (a, b)
            } else {
                (b, a)
            };
            a.nearest(points, p, best, budget)?;
            b.nearest(points, p, best, budget)?;
        } else {
            for i in self.range.clone() {
                budget.tick()?;
                *best = best.min(line_distance(p, points[i], points[i + 1]));
            }
        }
        Ok(())
    }
}
fn fit_deviation(
    candidate: &Curve,
    points: &[Sample],
    tolerance: f64,
    budget: &mut OffsetBudget,
) -> Result<f64> {
    let flatten = tolerance / 16.;
    let approximation =
        motion::samples(std::slice::from_ref(candidate), flatten, &mut budget.work)?;
    // Preserve the former verification's eight stations per source line. Only
    // the fitting solver omits that artificial density; acceptance still checks it.
    let mut source_samples = Vec::new();
    for pair in points.windows(2) {
        let line = Curve::Line(pair[0].point, pair[1].point);
        for i in 0..8 {
            budget.tick()?;
            source_samples.push(line.at(i as f64 / 8.)?);
        }
    }
    source_samples.push(points.last().unwrap().point);
    let mut error: f64 = 0.;
    for (source, target) in [
        (source_samples, approximation.clone()),
        (
            approximation,
            points.iter().map(|s| s.point).collect::<Vec<_>>(),
        ),
    ] {
        let tree = MeshNode::build(&target, 0..target.len() - 1, budget)?;
        for p in source {
            let mut nearest = f64::INFINITY;
            tree.nearest(&target, p, &mut nearest, budget)?;
            error = error.max(nearest);
        }
    }
    finite(&[error])?;
    Ok(error
        + if matches!(candidate, Curve::Line(..)) {
            0.
        } else {
            flatten
        })
}
fn verify_sampled_source(
    source: &Curve,
    amount: f64,
    curves: &[Fitted],
    tol: f64,
    budget: &mut OffsetBudget,
) -> Result<f64> {
    let mut true_mesh = vec![parallel(source, 0., amount)?];
    budget.point()?;
    sample_interval(
        source,
        amount,
        0.,
        1.,
        true_mesh[0],
        parallel(source, 1., amount)?,
        tol / 16.,
        0,
        &mut true_mesh,
        budget,
    )?;
    let candidate = curve_samples(
        &curves.iter().map(|c| c.curve.clone()).collect::<Vec<_>>(),
        tol / 16.,
        budget,
    )?;
    let mut error: f64 = 0.;
    for (points, target) in [(&true_mesh, &candidate), (&candidate, &true_mesh)] {
        let tree = MeshNode::build(target, 0..target.len() - 1, budget)?;
        for p in points {
            let mut nearest = f64::INFINITY;
            tree.nearest(target, *p, &mut nearest, budget)?;
            error = error.max(nearest);
        }
    }
    let tree = MeshNode::build(&candidate, 0..candidate.len() - 1, budget)?;
    for i in 0..32 {
        let mut nearest = f64::INFINITY;
        tree.nearest(
            &candidate,
            parallel(source, (i as f64 + 0.5) / 32., amount)?,
            &mut nearest,
            budget,
        )?;
        error = error.max(nearest);
    }
    let error = error + tol / 8.;
    if error > tol {
        return Err(Error("Offset one-sided tangent fit exceeds true-normal tolerance; tighten tolerance or adjust the curve".into()));
    }
    Ok(error)
}
fn fit_chain(
    points: &[Sample],
    tol: f64,
    out: &mut Vec<Fitted>,
    deviation: &mut f64,
    budget: &mut OffsetBudget,
) -> Result<()> {
    budget.tick()?;
    if points.len() < 2 {
        return Err(Error("Offset span collapsed".into()));
    }
    if points.len() == 2 {
        out.push(Fitted {
            curve: Curve::Line(points[0].point, points[1].point),
            start: points[0].anchor,
            end: points[1].anchor,
            origin: points[0].edge,
        });
        return Ok(());
    }
    let stations = points.iter().map(|s| s.point).collect::<Vec<_>>();
    let fitted = motion::fit_polyline(&stations, tol, &mut budget.work).and_then(|c| {
        let d = fit_deviation(&c, points, tol, budget)?;
        if d > tol {
            Err(Error("Offset fit exceeds sampled tolerance".into()))
        } else {
            Ok((c, d))
        }
    });
    if let Ok((curve, d)) = fitted {
        budget.tick()?;
        *deviation = deviation.max(d);
        let origin = points[0].edge.filter(|id| {
            points[..points.len() - 1]
                .iter()
                .all(|p| p.edge == Some(*id))
        });
        out.push(Fitted {
            curve,
            start: points[0].anchor,
            end: points.last().unwrap().anchor,
            origin,
        });
        return Ok(());
    }
    budget.tick()?;
    if points.len() <= 2 {
        return Err(Error("Offset fit cannot meet tolerance".into()));
    }
    let m = points.len() / 2;
    fit_chain(&points[..=m], tol, out, deviation, budget)?;
    fit_chain(&points[m..], tol, out, deviation, budget)
}
fn fitted(
    samples: &[Sample],
    closed: bool,
    sources: &BTreeMap<SegmentId, Curve>,
    amount: f64,
    tol: f64,
    budget: &mut OffsetBudget,
) -> Result<(Vec<Fitted>, f64)> {
    let mut points = samples.to_vec();
    if closed {
        points.push(points[0].clone());
    }
    let mut start = 0;
    let mut output = vec![];
    let mut deviation: f64 = 0.;
    for i in 1..points.len() {
        if points[i].corner || i + 1 == points.len() {
            let span = &points[start..=i];
            let source = span[0].edge.and_then(|id| sources.get(&id)).filter(|c| {
                matches!(c, Curve::Cubic(_))
                    && parallel(c, 0., amount).is_ok_and(|p| distance(p, span[0].point) <= 1e-10)
                    && parallel(c, 1., amount)
                        .is_ok_and(|p| distance(p, span.last().unwrap().point) <= 1e-10)
            });
            if let Some(source) = source.filter(|c| !straight_source(c)) {
                let a = velocity(source, 0.);
                let b = velocity(source, 1.);
                if a.0.hypot(a.1) > 0. && b.0.hypot(b.1) > 0. {
                    fit_source(
                        source,
                        amount,
                        0.,
                        1.,
                        span[0].anchor,
                        span.last().unwrap().anchor,
                        span[0].edge,
                        tol,
                        0,
                        &mut output,
                        &mut deviation,
                        budget,
                    )?;
                } else {
                    let first = output.len();
                    fit_chain(span, tol * 0.75, &mut output, &mut deviation, budget)?;
                    let d = verify_sampled_source(source, amount, &output[first..], tol, budget)?;
                    deviation = deviation.max(d);
                }
            } else {
                fit_chain(span, tol, &mut output, &mut deviation, budget)?;
            }
            start = i;
        }
    }
    Ok((output, deviation))
}
fn join(
    a: Point<Document>,
    u: (f64, f64),
    b: Point<Document>,
    v: (f64, f64),
    amount: f64,
) -> Result<Option<Point<Document>>> {
    let den = cross(u, v);
    let dot = u.0 * v.0 + u.1 * v.1;
    if den.abs() < 1e-12 {
        if dot < 0. {
            return Err(Error(
                "Offset corner reverses direction; split the cusp first".into(),
            ));
        }
        return Ok((distance(a, b) < 1e-8 * amount.abs().max(1.)).then_some(a));
    }
    let w = delta(a, b);
    let t = cross(w, v) / den;
    let q = Point::new(a.x + t * u.0, a.y + t * u.1)?;
    Ok((distance(q, a).max(distance(q, b)) <= 4. * amount.abs()).then_some(q))
}
fn offset_piece(
    path: &Path,
    sub: &Subpath,
    map: Affine<Local, Document>,
    amount: f64,
    tol: f64,
    budget: &mut OffsetBudget,
) -> Result<(Vec<Sample>, usize)> {
    let mut spans = vec![];
    let mut tangents = vec![];
    for edge in &sub.segments {
        let c = Curve::from_segment(path, edge, map)?;
        if !drawable(&c) {
            continue;
        }
        let mut points = sampled(&c, amount, tol, budget)?
            .into_iter()
            .map(|p| Sample {
                point: p,
                anchor: None,
                edge: Some(edge.id),
                corner: false,
            })
            .collect::<Vec<_>>();
        points[0].anchor = Some(edge.start);
        points[0].corner = true;
        let last = points.last_mut().unwrap();
        last.anchor = Some(edge.end);
        last.corner = true;
        spans.push(points);
        tangents.push((direction(&c, 0.)?, direction(&c, 1.)?));
    }
    if spans.is_empty() {
        return Err(Error("Offset has no nonzero tangent span".into()));
    }
    let mut bevels = 0;
    for i in 0..spans.len() {
        if i == 0 && !sub.closed {
            continue;
        }
        let previous = (i + spans.len() - 1) % spans.len();
        let a = spans[previous].last().unwrap().point;
        let b = spans[i][0].point;
        if let Some(p) = join(a, tangents[previous].1, b, tangents[i].0, amount)? {
            spans[previous].last_mut().unwrap().point = p;
            spans[i][0].point = p;
        } else {
            bevels += 1;
        }
    }
    let mut output = vec![];
    for mut span in spans {
        if let Some(last) = output.last_mut() {
            let last: &mut Sample = last;
            if distance(last.point, span[0].point) <= 1e-12 {
                last.edge = span[0].edge;
                span.remove(0);
            } else {
                last.edge = None;
            }
        }
        output.extend(span);
    }
    if sub.closed {
        let last = output.pop().unwrap();
        if distance(last.point, output[0].point) > 1e-12 {
            output.push(last);
            output.last_mut().unwrap().edge = None;
        }
    }
    // The miter trims/extends the first/last sample interval. Reject collapsed exact
    // stations rather than inventing a tangent, then retain explicit corner joins.
    let mut unique = Vec::<Sample>::new();
    for p in output {
        if unique.last().is_some_and(|q| q.point == p.point) {
            continue;
        }
        unique.push(p);
    }
    if unique.len() < if sub.closed { 3 } else { 2 } {
        return Err(Error("Offset contour collapsed".into()));
    }
    Ok((unique, bevels))
}
fn output_copy(
    object: ObjectId,
    pieces: &[(SubpathId, Subpath)],
    geometry: &[Contour],
    inverse: Affine<Document, Local>,
    slots: &mut OffsetSlots,
    ids: &mut IdAllocator,
) -> Result<PathCopy> {
    if slots.object.is_none() {
        slots.object = Some(ObjectId(ids.allocate()?));
    }
    let new = slots.object.unwrap();
    let mut origins = BTreeMap::from([(new.0, object.0)]);
    let mut path = Path::default();
    for contour in geometry {
        let origin = pieces[contour.piece].0;
        let curves = &contour.curves;
        let closed = contour.closed;
        let key = (contour.piece, contour.island);
        if let std::collections::btree_map::Entry::Vacant(entry) = slots.subpaths.entry(key) {
            entry.insert(Slots {
                id: SubpathId(ids.allocate()?),
                nodes: vec![],
                edges: vec![],
            });
        }
        let cache = slots.subpaths.get_mut(&key).unwrap();
        let n = curves.len() + usize::from(!closed);
        while cache.nodes.len() < n {
            cache.nodes.push(AnchorId(ids.allocate()?));
        }
        while cache.edges.len() < curves.len() {
            cache.edges.push(SegmentId(ids.allocate()?));
        }
        let mut sub = Subpath {
            id: cache.id,
            anchors: vec![],
            segments: vec![],
            closed,
        };
        origins.insert(sub.id.0, origin.0);
        for i in 0..n {
            let (point, old) = if i < curves.len() {
                (curves[i].curve.at(0.)?, curves[i].start)
            } else {
                (
                    curves.last().unwrap().curve.at(1.)?,
                    curves.last().unwrap().end,
                )
            };
            let id = cache.nodes[i];
            if let Some(old) = old {
                origins.insert(id.0, old.0);
            }
            sub.anchors.push(Anchor {
                id,
                point: inverse.point(point)?,
                incoming: HandleMode::Free,
                outgoing: HandleMode::Free,
                symmetrical: false,
            });
        }
        for (i, c) in curves.iter().enumerate() {
            let kind = match c.curve {
                Curve::Line(_, _) => SegmentKind::Line,
                Curve::Cubic(p) => SegmentKind::Cubic {
                    first: inverse.point(p[1])?,
                    second: inverse.point(p[2])?,
                },
                _ => return Err(Error("Unexpected offset curve".into())),
            };
            let id = cache.edges[i];
            if let Some(old) = c.origin {
                origins.insert(id.0, old.0);
            }
            sub.segments.push(Segment {
                id,
                start: sub.anchors[i].id,
                end: sub.anchors[(i + 1) % n].id,
                kind,
            });
        }
        path.subpaths.push(sub);
    }
    path.validate()?;
    Ok(PathCopy {
        object: new,
        path,
        origins,
    })
}
/// Closed leaf-only picks retain the demonstrated owning-contour fallback.
/// Explicit segment picks in that contour choose runs instead; owners dominate.
pub fn offset_targets(object: ObjectId, path: &Path, selected: &BTreeSet<Ref>) -> BTreeSet<Ref> {
    let mut expanded = selected.clone();
    for sub in path.subpaths.iter().filter(|s| s.closed) {
        let explicit = sub
            .segments
            .iter()
            .any(|e| selected.contains(&Ref::Segment(object, e.id)));
        let leaf = sub.anchors.iter().any(|a| {
            selected.contains(&Ref::Anchor(object, a.id))
                || [Side::Incoming, Side::Outgoing]
                    .iter()
                    .any(|side| selected.contains(&Ref::Handle(object, a.id, *side)))
        });
        if leaf && !explicit {
            expanded.insert(Ref::Subpath(object, sub.id));
        }
    }
    expanded
}
/// The allocator is captured from the whole document and retained with `slots`.
#[allow(clippy::too_many_arguments)]
pub fn offset_selection(
    object: ObjectId,
    path: &Path,
    selected: &BTreeSet<Ref>,
    map: Affine<Local, Document>,
    fill_rule: &str,
    amount: f64,
    tolerance: f64,
    cleanup_crossings: bool,
    slots: &mut OffsetSlots,
    ids: &mut IdAllocator,
    budget: &mut OffsetBudget,
) -> Result<OffsetResult> {
    path.validate()?;
    finite(&[amount, tolerance])?;
    if tolerance <= 0. {
        return Err(Error("Offset tolerance must be positive".into()));
    }
    let inverse = map.inverse()?;
    ids.observe(object.0)?;
    crate::topology::reserve(path, ids)?;
    let expanded = offset_targets(object, path, selected);
    let pieces = selected_pieces(object, path, &expanded)?;
    let source_ids = pieces
        .iter()
        .flat_map(|(_, s)| {
            s.anchors
                .iter()
                .map(|a| a.id.0)
                .chain(s.segments.iter().map(|e| e.id.0))
        })
        .collect::<BTreeSet<_>>();
    if pieces.iter().any(|(_, s)| s.segments.is_empty()) {
        return Err(Error("Offset needs curves/runs, not isolated nodes".into()));
    }
    if pieces.iter().flat_map(|(_, s)| &s.segments).any(|e| {
        !matches!(
            e.kind,
            SegmentKind::Line | SegmentKind::Close | SegmentKind::Cubic { .. }
        )
    }) {
        return Err(Error(
            "Offset supports Line/Cubic; convert Q/Arc explicitly".into(),
        ));
    }
    if amount == 0. {
        let geometry = pieces
            .iter()
            .enumerate()
            .map(|(piece, (_, sub))| {
                Ok(Contour {
                    piece,
                    island: 0,
                    polarity: 1,
                    closed: sub.closed,
                    curves: sub
                        .segments
                        .iter()
                        .map(|edge| {
                            Ok(Fitted {
                                curve: Curve::from_segment(path, edge, map)?,
                                start: Some(edge.start),
                                end: Some(edge.end),
                                origin: Some(edge.id),
                            })
                        })
                        .collect::<Result<Vec<_>>>()?,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let mut copy = output_copy(object, &pieces, &geometry, inverse, slots, ids)?;
        // Zero is the exact copied construction, including native modes and local controls.
        for ((_, old), new) in pieces.iter().zip(&mut copy.path.subpaths) {
            for (a, b) in old.anchors.iter().zip(&mut new.anchors) {
                let id = b.id;
                *b = a.clone();
                b.id = id;
            }
            for (a, b) in old.segments.iter().zip(&mut new.segments) {
                b.kind = a.kind.clone();
            }
        }
        return Ok(OffsetResult {
            copy,
            sampled_deviation: 0.,
            removed_loops: 0,
            bevels: 0,
            source_ids,
        });
    }
    let mut contours = Vec::new();
    if pieces.iter().any(|(_, s)| s.closed) {
        for s in path.subpaths.iter().filter(|s| s.closed) {
            let mut pts = vec![];
            for e in &s.segments {
                let c = Curve::from_segment(path, e, map)?;
                if !drawable(&c) {
                    continue;
                }
                let mut sample = sampled(&c, 0., tolerance / 8., budget)?;
                sample.pop();
                pts.extend(sample);
            }
            if pts.len() < 3 {
                return Err(Error("Closed offset has no nonzero contour".into()));
            }
            finite(&[area(&pts)])?;
            if area(&pts).abs() < 1e-12 {
                return Err(Error("Closed offset has no unambiguous area".into()));
            }
            if crossing(&pts, true, budget)?.is_some() {
                return Err(Error(
                    "Closed source self-crosses; filled side is ambiguous".into(),
                ));
            }
            contours.push((s.id, pts));
        }
        for i in 0..contours.len() {
            for j in i + 1..contours.len() {
                separate_contours(&contours[i].1, &contours[j].1, budget)?;
            }
        }
    }
    let mut geometry = vec![];
    let mut deviation: f64 = 0.;
    let mut removed = 0;
    let mut bevels = 0;
    for (piece, (origin, sub)) in pieces.iter().enumerate() {
        let signed = if sub.closed {
            let own = &contours.iter().find(|(id, _)| id == origin).unwrap().1;
            let sign = area(own).signum();
            let mut winding = 0.;
            let mut depth = 0;
            for (id, other) in &contours {
                if id != origin && inside(other, own[0]) {
                    winding += area(other).signum();
                    depth += 1;
                }
            }
            let (outside, inside) = if fill_rule == "evenodd" {
                (depth % 2 == 1, depth % 2 == 0)
            } else {
                (winding != 0., winding + sign != 0.)
            };
            if outside == inside {
                return Err(Error("Nonzero nested contour is not a material boundary; offset ownership is ambiguous".into()));
            }
            amount * sign * if inside { 1. } else { -1. }
        } else {
            amount
        };
        let (groups, d) = if cleanup_crossings {
            let orientation = contours
                .iter()
                .find(|(id, _)| id == origin)
                .map_or(0., |(_, p)| area(p).signum());
            let (curves, d, r, b) = crossings::dissolved_offset(
                path,
                sub,
                map,
                signed,
                tolerance * 0.75,
                orientation,
                budget,
            )?;
            removed += r;
            bevels += b;
            (curves, d)
        } else {
            let (curves, d) = {
                let mut regular = true;
                for edge in &sub.segments {
                    let c = Curve::from_segment(path, edge, map)?;
                    if drawable(&c)
                        && !straight_source(&c)
                        && !regular_offset(&c, signed, 0, budget)?
                    {
                        regular = false;
                        break;
                    }
                }
                if !regular {
                    let (curves, d, b) =
                        crossings::raw_offset(path, sub, map, signed, tolerance * 0.75, budget)?;
                    bevels += b;
                    (curves, d)
                } else {
                    let (samples, b) =
                        offset_piece(path, sub, map, signed, tolerance / 8., budget)?;
                    bevels += b;
                    let sources = sub
                        .segments
                        .iter()
                        .map(|e| Ok((e.id, Curve::from_segment(path, e, map)?)))
                        .collect::<Result<BTreeMap<_, _>>>()?;
                    fitted(
                        &samples,
                        sub.closed,
                        &sources,
                        signed,
                        tolerance * 0.75,
                        budget,
                    )?
                }
            };
            (
                vec![Boundary {
                    curves,
                    polarity: 1,
                }],
                d,
            )
        };
        deviation = deviation.max(d + tolerance / 8.);
        for (island, boundary) in groups.into_iter().enumerate() {
            let Boundary { curves, polarity } = boundary;
            if cleanup_crossings {
                let pieces = curves.iter().map(|c| c.curve.clone()).collect::<Vec<_>>();
                let mut pts = curve_samples(&pieces, tolerance / 8., budget)?;
                if sub.closed {
                    pts.pop();
                }
                if crossing(&pts, sub.closed, budget)?.is_some() {
                    return Err(Error(
                        "Fitted offset still crosses; reduce distance or tighten tolerance".into(),
                    ));
                }
            }
            geometry.push(Contour {
                piece,
                island,
                polarity,
                curves,
                closed: sub.closed,
            });
        }
    }
    if cleanup_crossings {
        // Per-contour cleanup never resolves inter-contour material collisions.
        let mut generated = vec![];
        for contour in &geometry {
            let origin = pieces[contour.piece].0;
            let curves = &contour.curves;
            let closed = contour.closed;
            let mut final_points = curve_samples(
                &curves.iter().map(|c| c.curve.clone()).collect::<Vec<_>>(),
                tolerance / 8.,
                budget,
            )?;
            if closed {
                final_points.pop();
            }
            for fitted in curves {
                if let Some(old) = fitted
                    .origin
                    .and_then(|id| path.segment(id))
                    .filter(|e| matches!(e.kind, SegmentKind::Line | SegmentKind::Close))
                {
                    let a = map.point(path.anchor(old.start).unwrap().point)?;
                    let b = map.point(path.anchor(old.end).unwrap().point)?;
                    let u = delta(a, b);
                    let v = delta(fitted.curve.at(0.)?, fitted.curve.at(1.)?);
                    if u.0 * v.0 + u.1 * v.1 <= 0. {
                        return Err(Error("Offset collapses/reverses an edge; reduce distance or remove its crossing loop".into()));
                    }
                }
            }
            if !closed {
                continue;
            }
            let points = final_points;
            let original = &contours.iter().find(|(id, _)| *id == origin).unwrap().1;
            if points.len() < 3 || area(&points) * area(original) * contour.polarity as f64 <= 0. {
                return Err(Error("Offset collapses/reverses a closed contour".into()));
            }
            generated.push((contour.piece, contour.polarity, points));
        }
        for i in 0..generated.len() {
            for j in i + 1..generated.len() {
                separate_contours(&generated[i].2, &generated[j].2, budget)?;
            }
        }
        let parents = generated
            .iter()
            .map(|(piece, _, _)| *piece)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        for (index, a) in parents.iter().enumerate() {
            for b in &parents[index + 1..] {
                let oa = &contours
                    .iter()
                    .find(|(id, _)| *id == pieces[*a].0)
                    .unwrap()
                    .1;
                let ob = &contours
                    .iter()
                    .find(|(id, _)| *id == pieces[*b].0)
                    .unwrap()
                    .1;
                for (outer, inner, was_inside) in
                    [(*a, *b, inside(oa, ob[0])), (*b, *a, inside(ob, oa[0]))]
                {
                    for (_, _, child) in generated.iter().filter(|(piece, _, _)| *piece == inner) {
                        let now_inside = generated
                            .iter()
                            .filter(|(piece, _, _)| *piece == outer)
                            .map(|(_, polarity, parent)| {
                                if inside(parent, child[0]) {
                                    *polarity as i32
                                } else {
                                    0
                                }
                            })
                            .sum::<i32>()
                            > 0;
                        if now_inside != was_inside {
                            return Err(Error(
                                "Offset collapses/reorders compound material; reduce distance"
                                    .into(),
                            ));
                        }
                    }
                }
            }
        }
    }

    let copy = output_copy(object, &pieces, &geometry, inverse, slots, ids)?;
    Ok(OffsetResult {
        copy,
        sampled_deviation: deviation,
        removed_loops: removed,
        bevels,
        source_ids,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nearest_mesh_matches_independent_brute_distances() {
        let mut seed = 19_u64;
        let mut random = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            ((seed >> 32) % 20001) as f64 / 100. - 100.
        };
        for scale in [0.001, 1., 1e6] {
            let points = (0..129)
                .map(|_| Point::new(random() * scale, random() * scale).unwrap())
                .collect::<Vec<_>>();
            let mut budget = OffsetBudget::default();
            let tree = MeshNode::build(&points, 0..points.len() - 1, &mut budget).unwrap();
            for _ in 0..128 {
                let p = Point::new(random() * scale, random() * scale).unwrap();
                let brute = points
                    .windows(2)
                    .map(|q| line_distance(p, q[0], q[1]))
                    .fold(f64::INFINITY, f64::min);
                let mut actual = f64::INFINITY;
                tree.nearest(&points, p, &mut actual, &mut budget).unwrap();
                assert!((actual - brute).abs() <= 128. * f64::EPSILON * scale);
            }
        }
    }
    fn normal_error(source: &Curve, amount: f64, curves: &[Curve]) -> f64 {
        // Dense true normals and independently evaluated output curves. The test
        // deliberately does not call either fitting or acceptance sampling.
        let source = (0..=2048)
            .map(|i| parallel(source, i as f64 / 2048., amount).unwrap())
            .collect::<Vec<_>>();
        let mut output = vec![];
        for c in curves {
            output.extend((0..=512).map(|i| c.at(i as f64 / 512.).unwrap()));
        }
        let mut error: f64 = 0.;
        for (points, mesh) in [(&source, &output), (&output, &source)] {
            for p in points.iter().step_by(4) {
                error = error.max(
                    mesh.windows(2)
                        .map(|q| line_distance(*p, q[0], q[1]))
                        .fold(f64::INFINITY, f64::min),
                );
            }
        }
        error
    }
    fn cubic_circle() -> Path {
        let mut n = 1;
        let mut sub = polygon(
            &[(100., 0.), (0., 100.), (-100., 0.), (0., -100.)],
            true,
            &mut n,
        );
        let k = 55.22847498307934;
        for (edge, controls) in sub.segments.iter_mut().zip([
            [(100., k), (k, 100.)],
            [(-k, 100.), (-100., k)],
            [(-100., -k), (-k, -100.)],
            [(k, -100.), (100., -k)],
        ]) {
            edge.kind = SegmentKind::Cubic {
                first: Point::new(controls[0].0, controls[0].1).unwrap(),
                second: Point::new(controls[1].0, controls[1].1).unwrap(),
            };
        }
        Path {
            subpaths: vec![sub],
        }
    }
    fn concave_outset() -> Path {
        let mut next = 1;
        let mut sub = polygon(
            &[
                (421.1585168393783, 340.6007045291249),
                (664.4834844559585, 170.12627952457092),
                (507.1122085492228, 557.7517810880829),
                (76.53011658031089, 338.98154145077723),
                (215.82334844559588, 96.92760724477819),
            ],
            true,
            &mut next,
        );
        for (edge, (a, b)) in sub.segments.iter_mut().zip([
            (
                (488.68449623050503, 326.66670981284705),
                (596.1829579755885, 71.4222777480652),
            ),
            (
                (715.1600544326865, 243.36115062688614),
                (732.4841195302287, 528.2931693686701),
            ),
            (
                (285.6513273338382, 586.6991777816879),
                (121.01890155334988, 543.1295075988861),
            ),
            (
                (54.23489691963364, 236.67432511949522),
                (132.4322158912325, 72.22078986032429),
            ),
            (
                (312.1546730077592, 125.46829702145628),
                (272.4526900632623, 371.28617141552473),
            ),
        ]) {
            edge.kind = SegmentKind::Cubic {
                first: Point::new(a.0, a.1).unwrap(),
                second: Point::new(b.0, b.1).unwrap(),
            };
        }
        Path {
            subpaths: vec![sub],
        }
    }
    #[test]
    fn concave_outset_dissolves_contained_positive_loop_in_both_directions() {
        let path = concave_outset();
        for reverse in [false, true] {
            let source = if reverse {
                reversed(&path)
            } else {
                path.clone()
            };
            for map in [
                Affine::identity(),
                Affine::new([-1., 0., 0., 1., 800., 0.]).unwrap(),
            ] {
                for amount in if reverse {
                    vec![20., 30., 32., 40., 47.725, 60., 80.]
                } else {
                    vec![20., 30., 31.24, 31.25, 32., 40., 47.725, 60., 80.]
                } {
                    let result = run_tolerance(&source, map, "nonzero", amount, true, 0.25)
                        .unwrap_or_else(|e| panic!("reverse={reverse} amount={amount}: {e:?}"));
                    assert_eq!(result.copy.path.subpaths.len(), 1);
                    if amount == 47.725 {
                        let corner = Point::new(410.1186642460965, 294.1378765623476).unwrap();
                        assert!(
                            result.copy.path.subpaths[0]
                                .anchors
                                .iter()
                                .any(|a| local_distance(a.point, corner) < 0.00001)
                        );
                    }
                }
                let raw = run_tolerance(&source, map, "nonzero", 47.725, false, 0.25).unwrap();
                assert_eq!(raw.copy.path.subpaths.len(), 1);
                assert_eq!(raw.removed_loops, 0);
                // Raw preserves the reversed authored arm that dissolution cuts.
                let edge = &source.subpaths[0].segments[0];
                let curve = Curve::from_segment(&source, edge, Affine::identity()).unwrap();
                let signed = if reverse { -47.725 } else { 47.725 };
                let tip = parallel(&curve, 0., signed).unwrap();
                assert!(
                    raw.copy.path.subpaths[0]
                        .anchors
                        .iter()
                        .any(|a| (a.point.x - tip.x).hypot(a.point.y - tip.y) < 0.00001)
                );
            }
        }
    }
    #[test]
    fn positive_concavity_fold_solves_the_true_normal_crossing() {
        let mut next = 1;
        let mut sub = polygon(
            &[(0., -31.25), (100., -31.25), (100., 200.), (0., 200.)],
            true,
            &mut next,
        );
        sub.segments[0].kind = SegmentKind::Cubic {
            first: Point::new(100. / 3., 125. / 12.).unwrap(),
            second: Point::new(200. / 3., 125. / 12.).unwrap(),
        };
        let path = Path {
            subpaths: vec![sub],
        };
        let result =
            run_tolerance(&path, Affine::identity(), "nonzero", 47.725, true, 0.25).unwrap();
        let expected = Point::new(50., -48.4709453125).unwrap();
        assert_eq!(result.copy.path.subpaths.len(), 1);
        assert!(
            result.copy.path.subpaths[0]
                .anchors
                .iter()
                .any(|a| local_distance(a.point, expected) < 0.00001)
        );
    }
    fn open_concave() -> Path {
        let mut next = 1;
        let mut sub = polygon(
            &[
                (258.04506757663336, -31.13670353967887),
                (415.19539623843474, 149.54882466536537),
                (604.8404427233378, 13.819449643029458),
                (666.0960723330819, 18.055320948839864),
                (747.3729014433412, 64.62412028216133),
                (772.1451838540742, 94.31108545321972),
            ],
            false,
            &mut next,
        );
        for (edge, (a, b)) in sub.segments.iter_mut().zip([
            (
                (360.8209724916072, -0.6866372499461164),
                (397.44324048818083, 95.66419710101911),
            ),
            (
                (461.9228565342326, 90.06957601433163),
                (519.3719994639007, 23.16999976969452),
            ),
            (
                (625.744368041575, 11.53248624369715),
                (646.4101380126915, 13.05047986575594),
            ),
            (
                (694.9185903713649, 25.382995624992276),
                (723.0520037594797, 40.54256048117489),
            ),
            (
                (757.2631252982686, 74.41701609972051),
                (765.4186742529229, 84.59031974561508),
            ),
        ]) {
            edge.kind = SegmentKind::Cubic {
                first: Point::new(a.0, a.1).unwrap(),
                second: Point::new(b.0, b.1).unwrap(),
            };
        }
        Path {
            subpaths: vec![sub],
        }
    }
    #[test]
    fn open_inward_cubic_join_uses_true_intersection_without_chord_reversal() {
        let path = open_concave();
        for reverse in [false, true] {
            let source = if reverse {
                reversed(&path)
            } else {
                path.clone()
            };
            for (map, reflection) in [
                (Affine::identity(), 1.),
                (Affine::new([-1., 0., 0., 1., 1000., 30.]).unwrap(), -1.),
            ] {
                for distance in [1., 5., 14.828, 20., 40.] {
                    let signed = distance * if reverse { -1. } else { 1. } * reflection;
                    let result =
                        run_tolerance(&source, map, "nonzero", signed, true, 0.24).unwrap();
                    let output = &result.copy.path.subpaths[0];
                    assert!(!output.closed);
                    assert_eq!(output.segments.len(), 5);
                    let local_signed = distance * if reverse { -1. } else { 1. };
                    for (edge, end, anchor) in [
                        (&source.subpaths[0].segments[0], 0., &output.anchors[0]),
                        (
                            source.subpaths[0].segments.last().unwrap(),
                            1.,
                            output.anchors.last().unwrap(),
                        ),
                    ] {
                        let curve = Curve::from_segment(&source, edge, Affine::identity()).unwrap();
                        let expected = parallel(&curve, end, local_signed).unwrap();
                        assert!(
                            (anchor.point.x - expected.x).hypot(anchor.point.y - expected.y) < 1e-8
                        );
                    }
                    if distance == 14.828 {
                        let expected = Point::new(420.33750525637356, 119.38747785046108).unwrap();
                        assert!(
                            output
                                .anchors
                                .iter()
                                .any(|a| local_distance(a.point, expected) < 1e-8)
                        );
                    }
                }
            }
        }
        let result =
            run_tolerance(&path, Affine::identity(), "nonzero", 14.828, true, 0.24).unwrap();
        let sub = &result.copy.path.subpaths[0];
        for (i, edge) in path.subpaths[0].segments.iter().enumerate() {
            let original = Curve::from_segment(&path, edge, Affine::identity()).unwrap();
            let retained = match i {
                0 => motion::split(&original, 0.8594621746116002).unwrap().0,
                1 => motion::split(&original, 0.11526363413341201).unwrap().1,
                _ => original,
            };
            let fitted =
                Curve::from_segment(&result.copy.path, &sub.segments[i], Affine::identity())
                    .unwrap();
            assert!(normal_error(&retained, 14.828, &[fitted]) < 0.24);
        }
        let raw = run_tolerance(&path, Affine::identity(), "nonzero", 14.828, false, 0.24).unwrap();
        assert!(!raw.copy.path.subpaths[0].closed);
        assert_eq!(raw.removed_loops, 0);
        // Raw keeps the existing tangent-miter construction, including its
        // excursion; only dissolution switches to the solved normal join.
        let miter = Point::new(420.62351558933045, 118.63694948476501).unwrap();
        assert!(
            raw.copy.path.subpaths[0]
                .anchors
                .iter()
                .any(|a| local_distance(a.point, miter) < 1e-8)
        );
    }
    fn dumbbell() -> Path {
        let mut n = 1;
        Path {
            subpaths: vec![polygon(
                &[
                    (0., 0.),
                    (400., -20.),
                    (390., 130.),
                    (600., 170.),
                    (630., -10.),
                    (1000., 0.),
                    (1020., 410.),
                    (620., 400.),
                    (590., 230.),
                    (400., 270.),
                    (410., 400.),
                    (-10., 390.),
                ],
                true,
                &mut n,
            )],
        }
    }
    fn rounded_dumbbell() -> Path {
        let source = dumbbell();
        let points = source.subpaths[0]
            .anchors
            .iter()
            .map(|a| a.point)
            .collect::<Vec<_>>();
        let mut rounded = vec![];
        for i in 0..points.len() {
            let p = points[i];
            let before = points[(i + points.len() - 1) % points.len()];
            let after = points[(i + 1) % points.len()];
            let toward = |q: Point<Local>| {
                let dx = q.x - p.x;
                let dy = q.y - p.y;
                let n = dx.hypot(dy);
                (p.x + 25. * dx / n, p.y + 25. * dy / n)
            };
            rounded.extend([toward(before), toward(after)]);
        }
        let mut n = 1;
        let mut sub = polygon(&rounded, true, &mut n);
        for (i, p) in points.iter().enumerate() {
            let a = sub.anchors[2 * i].point;
            let b = sub.anchors[2 * i + 1].point;
            sub.segments[2 * i].kind = SegmentKind::Cubic {
                first: Point::new(a.x + 2. * (p.x - a.x) / 3., a.y + 2. * (p.y - a.y) / 3.)
                    .unwrap(),
                second: Point::new(b.x + 2. * (p.x - b.x) / 3., b.y + 2. * (p.y - b.y) / 3.)
                    .unwrap(),
            };
        }
        Path {
            subpaths: vec![sub],
        }
    }
    #[test]
    fn dissolution_keeps_all_parent_oriented_islands_across_seams_reversal_and_reflection() {
        for seam in 0..12 {
            let mut path = dumbbell();
            path.subpaths[0].anchors.rotate_left(seam);
            path.subpaths[0].segments.rotate_left(seam);
            for reverse in [false, true] {
                let path = if reverse {
                    reversed(&path)
                } else {
                    path.clone()
                };
                for map in [
                    Affine::identity(),
                    Affine::new([-1., 0., 0., 1., 1200., 30.]).unwrap(),
                ] {
                    let result = run_tolerance(&path, map, "nonzero", -60., true, 0.25).unwrap();
                    assert_eq!(result.copy.path.subpaths.len(), 2);
                    let mut bounds = result
                        .copy
                        .path
                        .subpaths
                        .iter()
                        .map(|s| bounds(s, Affine::identity()))
                        .collect::<Vec<_>>();
                    bounds.sort_by(|a, b| a.0.total_cmp(&b.0));
                    assert!((bounds[0].0 - 51.521059529159885).abs() < 1e-6);
                    assert!((bounds[0].2 - 439.15505519246005).abs() < 1e-6);
                    assert!((bounds[1].0 - 650.8759384443315).abs() < 1e-6);
                    assert!((bounds[1].2 - 956.923990614034).abs() < 1e-6);
                    for sub in &result.copy.path.subpaths {
                        assert!(sub.closed);
                        assert_eq!(
                            result.copy.origins.get(&sub.id.0),
                            Some(&path.subpaths[0].id.0)
                        );
                    }
                }
            }
        }
        let rounded = rounded_dumbbell();
        let clean =
            run_tolerance(&rounded, Affine::identity(), "nonzero", -60., true, 0.25).unwrap();
        assert_eq!(clean.copy.path.subpaths.len(), 2);
        assert!(clean.copy.path.subpaths.iter().all(|s| {
            s.segments
                .iter()
                .any(|e| matches!(e.kind, SegmentKind::Cubic { .. }))
        }));
        assert_eq!(
            run_tolerance(&rounded, Affine::identity(), "nonzero", -60., false, 0.25)
                .unwrap()
                .copy
                .path
                .subpaths
                .len(),
            1
        );
        for reverse in [false, true] {
            let source = if reverse {
                reversed(&rounded)
            } else {
                rounded.clone()
            };
            for map in [
                Affine::identity(),
                Affine::new([-1., 0., 0., 1., 1200., 30.]).unwrap(),
            ] {
                let large = run_tolerance(&source, map, "nonzero", -148.761, true, 0.25).unwrap();
                assert_eq!(large.copy.path.subpaths.len(), 2);
                let mut bounds = large
                    .copy
                    .path
                    .subpaths
                    .iter()
                    .map(|s| bounds(s, Affine::identity()))
                    .collect::<Vec<_>>();
                bounds.sort_by(|a, b| a.0.total_cmp(&b.0));
                let expected = [
                    (142.532239, 136.697388, 273.277925, 247.584793),
                    (737.695150, 142.205737, 863.612496, 257.282832),
                ];
                for (actual, expected) in bounds.iter().zip(expected) {
                    for (a, b) in [
                        (actual.0, expected.0),
                        (actual.1, expected.1),
                        (actual.2, expected.2),
                        (actual.3, expected.3),
                    ] {
                        assert!((a - b).abs() < 0.002);
                    }
                }
            }
        }
    }
    #[test]
    fn negative_composite_is_decomposed_before_filtering_and_grouped_holes_stay_owned() {
        let mut path = dumbbell();
        path.subpaths[0].anchors[5].point.x = 740.;
        path.subpaths[0].anchors[6].point.x = 760.;
        let result = run_tolerance(&path, Affine::identity(), "nonzero", -60., true, 0.25).unwrap();
        assert_eq!(result.copy.path.subpaths.len(), 2);
        let areas = result
            .copy
            .path
            .subpaths
            .iter()
            .map(|s| {
                area(
                    &s.anchors
                        .iter()
                        .map(|a| Point::new(a.point.x, a.point.y).unwrap())
                        .collect::<Vec<_>>(),
                )
            })
            .collect::<Vec<_>>();
        assert!(areas.iter().any(|a| (*a - 7523.2836).abs() < 0.001));
        assert!(areas.iter().any(|a| (*a - 81954.9105).abs() < 0.001));
        let later = run_tolerance(&path, Affine::identity(), "nonzero", -120., true, 0.25).unwrap();
        assert_eq!(later.copy.path.subpaths.len(), 1);
        assert!(bounds(&later.copy.path.subpaths[0], Affine::identity()).2 < 500.);
        let mut path = dumbbell();
        let mut n = 1000;
        path.subpaths.push(polygon(
            &[(180., 150.), (180., 210.), (240., 210.), (240., 150.)],
            true,
            &mut n,
        ));
        let result = run_tolerance(&path, Affine::identity(), "nonzero", -60., true, 0.25).unwrap();
        assert_eq!(result.copy.path.subpaths.len(), 3);
        assert_eq!(
            bounds(&result.copy.path.subpaths[2], Affine::identity()),
            (120., 90., 300., 270.)
        );
    }
    #[test]
    fn offset_slots_distinguish_disconnected_runs_of_one_source_subpath() {
        let mut n = 1;
        let path = Path {
            subpaths: vec![polygon(
                &[(0., 0.), (100., 0.), (100., 100.), (200., 100.)],
                false,
                &mut n,
            )],
        };
        let object = ObjectId(1000);
        let selected = BTreeSet::from([
            Ref::Segment(object, path.subpaths[0].segments[0].id),
            Ref::Segment(object, path.subpaths[0].segments[2].id),
        ]);
        let mut slots = OffsetSlots::default();
        let mut ids = IdAllocator::default();
        let mut call = |amount, cleanup| {
            offset_selection(
                object,
                &path,
                &selected,
                Affine::identity(),
                "nonzero",
                amount,
                0.25,
                cleanup,
                &mut slots,
                &mut ids,
                &mut OffsetBudget::default(),
            )
            .unwrap()
        };
        let zero = call(0., false).copy.path;
        let positive = call(4., true).copy.path;
        assert_eq!(positive.subpaths.len(), 2);
        assert_ne!(positive.subpaths[0].id, positive.subpaths[1].id);
        assert_ne!(
            positive.subpaths[0].anchors[0].id,
            positive.subpaths[1].anchors[0].id
        );
        call(-3., false);
        assert_eq!(call(4., true).copy.path, positive);
        assert_eq!(call(0., true).copy.path, zero);
    }
    #[test]
    fn a_closed_mouth_keeps_its_new_hole_and_signed_membership_of_another_parent() {
        let points = [
            (0., 0.),
            (200., -10.),
            (205., 90.),
            (150., 95.),
            (150., 50.),
            (50., 50.),
            (50., 150.),
            (150., 150.),
            (148., 105.),
            (200., 110.),
            (195., 205.),
            (-5., 200.),
        ];
        let mut n = 1;
        let c = polygon(&points, true, &mut n);
        for reverse in [false, true] {
            let path = Path {
                subpaths: vec![c.clone()],
            };
            let mut path = if reverse { reversed(&path) } else { path };
            path.subpaths.push(polygon(
                &[(95., 95.), (105., 95.), (105., 105.), (95., 105.)],
                true,
                &mut n,
            ));
            let result =
                run_tolerance(&path, Affine::identity(), "nonzero", 15., true, 0.25).unwrap();
            assert_eq!(result.copy.path.subpaths.len(), 3);
            let signs = result.copy.path.subpaths[..2]
                .iter()
                .map(|s| {
                    area(
                        &s.anchors
                            .iter()
                            .map(|a| Point::new(a.point.x, a.point.y).unwrap())
                            .collect::<Vec<_>>(),
                    )
                    .signum()
                })
                .collect::<Vec<_>>();
            assert_eq!(signs[0], -signs[1]);
            assert_eq!(
                bounds(&result.copy.path.subpaths[2], Affine::identity()),
                (80., 80., 120., 120.)
            );
        }
    }
    #[test]
    fn smooth_circle_spans_stay_four_with_small_large_offsets_and_true_normal_error() {
        let path = cubic_circle();
        for amount in [-70., -1., 1., 80., 400.] {
            let result = offset_selection(
                ObjectId(1000),
                &path,
                &BTreeSet::from([Ref::Object(ObjectId(1000))]),
                Affine::identity(),
                "nonzero",
                amount,
                0.25,
                false,
                &mut OffsetSlots::default(),
                &mut IdAllocator::default(),
                &mut OffsetBudget::default(),
            )
            .unwrap();
            let sub = &result.copy.path.subpaths[0];
            assert_eq!(sub.segments.len(), 4, "amount={amount}");
            for (old, new) in path.subpaths[0].segments.iter().zip(&sub.segments) {
                let source = Curve::from_segment(&path, old, Affine::identity()).unwrap();
                let output =
                    Curve::from_segment(&result.copy.path, new, Affine::identity()).unwrap();
                assert!(
                    normal_error(&source, amount, std::slice::from_ref(&output)) < 0.25,
                    "amount={amount}"
                );
                for t in [0., 1.] {
                    let u = direction(&source, t).unwrap();
                    let v = direction(&output, t).unwrap();
                    assert!(cross(u, v).abs() < 1e-10);
                    assert!(u.0 * v.0 + u.1 * v.1 > 0.999999999);
                    assert!(
                        distance(output.at(t).unwrap(), parallel(&source, t, amount).unwrap())
                            < 1e-10
                    );
                }
            }
            assert!(result.sampled_deviation <= 0.25);
        }
    }
    #[test]
    fn inflection_is_a_failed_fit_boundary_not_a_required_new_node() {
        let source = Curve::Cubic(
            [(0., 0.), (40., 100.), (60., -100.), (100., 0.)]
                .map(|(x, y)| Point::new(x, y).unwrap()),
        );
        assert!((inflection_split(&source, 0., 1.).unwrap() - 0.5).abs() < 1e-12);
        for (amount, one) in [(0.01, true), (8., false)] {
            let mut curves = vec![];
            let mut deviation = 0.;
            fit_source(
                &source,
                amount,
                0.,
                1.,
                None,
                None,
                None,
                0.1875,
                0,
                &mut curves,
                &mut deviation,
                &mut OffsetBudget::default(),
            )
            .unwrap();
            assert_eq!(curves.len() == 1, one);
            assert!(curves.len() <= 8);
            let curves = curves.into_iter().map(|c| c.curve).collect::<Vec<_>>();
            assert!(normal_error(&source, amount, &curves) < 0.25);
            if !one {
                assert!(curves.iter().any(|c| distance(
                    c.at(1.).unwrap(),
                    parallel(&source, 0.5, amount).unwrap()
                ) < 1e-10));
            }
        }
    }
    #[test]
    fn interval_admission_detects_a_fold_between_fixed_stations_and_degenerate_tangents() {
        let c = 0.503;
        let source = Curve::Cubic(
            [
                (0., 100. * c * c),
                (100. / 3., 100. * c * c - 200. * c / 3.),
                (200. / 3., 100. * (1. - c) * (1. - c) - 200. * (1. - c) / 3.),
                (100., 100. * (1. - c) * (1. - c)),
            ]
            .map(|(x, y)| Point::new(x, y).unwrap()),
        );
        assert!(inflection_split(&source, 0., 1.).is_none());
        assert!((0..=256).all(|i| forward_offset(&source, i as f64 / 256., -50.000001)));
        assert!(!regular_offset(&source, -50.000001, 0, &mut OffsetBudget::default()).unwrap());
        assert!(regular_offset(&source, -40., 0, &mut OffsetBudget::default()).unwrap());
        let collapsed = Curve::Cubic(
            [(0., 0.), (0., 0.), (1., 1.), (2., 0.)].map(|(x, y)| Point::new(x, y).unwrap()),
        );
        assert!(!regular_offset(&collapsed, 1., 0, &mut OffsetBudget::default()).unwrap());
        assert!(regular_offset(&collapsed, -1., 0, &mut OffsetBudget::default()).unwrap());
        let mut n = 1;
        let mut sub = polygon(&[(0., 0.), (100., 0.)], false, &mut n);
        sub.segments[0].kind = SegmentKind::Cubic {
            first: Point::new(0., 0.).unwrap(),
            second: Point::new(100., 0.).unwrap(),
        };
        let result = run(
            &Path {
                subpaths: vec![sub],
            },
            Affine::identity(),
            "nonzero",
            5.,
            false,
        )
        .unwrap();
        assert_eq!(result.copy.path.subpaths[0].segments.len(), 1);
        assert!(matches!(
            result.copy.path.subpaths[0].segments[0].kind,
            SegmentKind::Line
        ));
    }
    #[test]
    fn noncollinear_collapsed_endpoint_keeps_accurate_outer_and_raw_inner_offsets() {
        for reverse in [false, true] {
            let mut n = 1;
            let mut sub = polygon(&[(0., 0.), (100., 0.)], false, &mut n);
            sub.segments[0].kind = SegmentKind::Cubic {
                first: Point::new(0., 0.).unwrap(),
                second: Point::new(60., 100.).unwrap(),
            };
            let mut path = Path {
                subpaths: vec![sub],
            };
            if reverse {
                let sub = &mut path.subpaths[0];
                sub.anchors.reverse();
                let e = &mut sub.segments[0];
                std::mem::swap(&mut e.start, &mut e.end);
                e.kind = SegmentKind::Cubic {
                    first: Point::new(60., 100.).unwrap(),
                    second: Point::new(0., 0.).unwrap(),
                };
            }
            let amount = if reverse { 8. } else { -8. };
            let output = run(&path, Affine::identity(), "nonzero", amount, false).unwrap();
            let source =
                Curve::from_segment(&path, &path.subpaths[0].segments[0], Affine::identity())
                    .unwrap();
            let curves = output.copy.path.subpaths[0]
                .segments
                .iter()
                .map(|e| Curve::from_segment(&output.copy.path, e, Affine::identity()).unwrap())
                .collect::<Vec<_>>();
            assert!(normal_error(&source, amount, &curves) < 0.01);
            assert!(run(&path, Affine::identity(), "nonzero", -amount, false).is_ok());
        }
    }
    #[test]
    fn broad_phase_retains_crossings_touches_and_near_parallel_ambiguity() {
        let mut seed = 17_u64;
        for scale in [0.001, 1., 1e6] {
            for origin in [0., 1e12] {
                for _ in 0..256 {
                    let mut point = || {
                        let mut next = || {
                            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                            ((seed >> 32) % 2001) as f64 / 100. - 10.
                        };
                        Point::new(origin + scale * next(), origin + scale * next()).unwrap()
                    };
                    let [a, b, c, d] = [point(), point(), point(), point()];
                    if disjoint_edges(a, b, c, d) {
                        assert!(matches!(intersection(a, b, c, d), Ok(None)));
                    }
                    // Shared endpoints and collinear overlaps must reach the same
                    // narrow predicate, including representable large translations.
                    assert!(!disjoint_edges(a, b, b, c));
                    assert!(!disjoint_edges(a, b, a, b));
                }
            }
        }
    }
    #[test]
    fn straight_verification_samples_exact_edges_without_artificial_subdivision() {
        let curves = (0..512)
            .map(|i| {
                Curve::Line(
                    Point::new(i as f64, 0.).unwrap(),
                    Point::new(i as f64 + 1., 0.).unwrap(),
                )
            })
            .collect::<Vec<_>>();
        let mut budget = OffsetBudget::default();
        let samples = curve_samples(&curves, 0.01, &mut budget).unwrap();
        assert_eq!(samples.len(), 513);
        assert_eq!(budget.points, 0); // verification does not consume source station slots
        assert!(budget.work < 1024);
        let cubic = Curve::Cubic([
            Point::new(0., 0.).unwrap(),
            Point::new(1., 0.).unwrap(),
            Point::new(2., 0.).unwrap(),
            Point::new(3., 0.).unwrap(),
        ]);
        // Historical cubic stations remain available for tiny hooks/contacts.
        assert_eq!(curve_samples(&[cubic], 0.01, &mut budget).unwrap().len(), 9);
    }
    fn polygon(points: &[(f64, f64)], closed: bool, next: &mut u128) -> Subpath {
        let id = SubpathId(*next);
        *next += 1;
        let anchors = points
            .iter()
            .map(|(x, y)| {
                let a = Anchor {
                    id: AnchorId(*next),
                    point: Point::new(*x, *y).unwrap(),
                    incoming: HandleMode::Free,
                    outgoing: HandleMode::Free,
                    symmetrical: false,
                };
                *next += 1;
                a
            })
            .collect::<Vec<_>>();
        let segments = (0..anchors.len() - usize::from(!closed))
            .map(|i| {
                let e = Segment {
                    id: SegmentId(*next),
                    start: anchors[i].id,
                    end: anchors[(i + 1) % anchors.len()].id,
                    kind: SegmentKind::Line,
                };
                *next += 1;
                e
            })
            .collect();
        Subpath {
            id,
            anchors,
            segments,
            closed,
        }
    }
    fn run(
        path: &Path,
        map: Affine<Local, Document>,
        rule: &str,
        amount: f64,
        clean: bool,
    ) -> Result<OffsetResult> {
        run_tolerance(path, map, rule, amount, clean, 0.01)
    }
    fn run_tolerance(
        path: &Path,
        map: Affine<Local, Document>,
        rule: &str,
        amount: f64,
        clean: bool,
        tolerance: f64,
    ) -> Result<OffsetResult> {
        offset_selection(
            ObjectId(1000),
            path,
            &[Ref::Object(ObjectId(1000))].into_iter().collect(),
            map,
            rule,
            amount,
            tolerance,
            clean,
            &mut OffsetSlots::default(),
            &mut IdAllocator::default(),
            &mut OffsetBudget::default(),
        )
    }
    fn reversed(path: &Path) -> Path {
        let mut path = path.clone();
        for sub in &mut path.subpaths {
            sub.anchors.reverse();
            sub.segments.reverse();
            for edge in &mut sub.segments {
                std::mem::swap(&mut edge.start, &mut edge.end);
                if let SegmentKind::Cubic { first, second } = &mut edge.kind {
                    std::mem::swap(first, second);
                }
            }
            if sub.closed {
                sub.segments.rotate_left(1);
            }
        }
        path
    }
    fn local_distance(a: Point<Local>, b: Point<Local>) -> f64 {
        (a.x - b.x).hypot(a.y - b.y)
    }
    #[test]
    fn dissolve_solves_same_span_intersection_and_keeps_only_true_offset_arms() {
        let mut n = 1;
        let mut sub = polygon(&[(0., 25.), (100., 25.)], false, &mut n);
        sub.segments[0].kind = SegmentKind::Cubic {
            first: Point::new(100. / 3., -25. / 3.).unwrap(),
            second: Point::new(200. / 3., -25. / 3.).unwrap(),
        };
        let path = Path {
            subpaths: vec![sub],
        };
        assert!(run(&path, Affine::identity(), "nonzero", -60., false).is_ok());
        for reversed_source in [false, true] {
            let path = if reversed_source {
                reversed(&path)
            } else {
                path.clone()
            };
            let amount = if reversed_source { 60. } else { -60. };
            let result = run(&path, Affine::identity(), "nonzero", amount, true).unwrap();
            assert_eq!(result.removed_loops, 1);
            let output = &result.copy.path.subpaths[0];
            assert!(!output.closed);
            let expected = Point::new(50., 61.).unwrap();
            let corner = output
                .anchors
                .iter()
                .min_by(|a, b| {
                    local_distance(a.point, expected).total_cmp(&local_distance(b.point, expected))
                })
                .unwrap();
            assert!(
                local_distance(corner.point, expected) < 0.0001,
                "{:?}",
                corner.point
            );
            assert_eq!(corner.incoming, HandleMode::Free);
            assert_eq!(corner.outgoing, HandleMode::Free);
            assert!(!corner.symmetrical);
            let source =
                Curve::from_segment(&path, &path.subpaths[0].segments[0], Affine::identity())
                    .unwrap();
            let left = 0.5 - 1100_f64.sqrt() / 100.;
            let right = 1. - left;
            let curves = output
                .segments
                .iter()
                .map(|e| Curve::from_segment(&result.copy.path, e, Affine::identity()).unwrap())
                .collect::<Vec<_>>();
            // Only retained source arms belong to the output error contract.
            for i in 0..=128 {
                for t in [
                    left * i as f64 / 128.,
                    right + (1. - right) * i as f64 / 128.,
                ] {
                    let p = parallel(&source, t, amount).unwrap();
                    let d = curves
                        .iter()
                        .map(|c| distance(p, c.closest(p, 0.0001).unwrap().0))
                        .fold(f64::INFINITY, f64::min);
                    assert!(d < 0.01, "{t} {d}");
                }
            }
            assert!(
                distance(
                    curves[0].at(0.).unwrap(),
                    parallel(&source, 0., amount).unwrap()
                ) < 1e-8
            );
            assert!(
                distance(
                    curves.last().unwrap().at(1.).unwrap(),
                    parallel(&source, 1., amount).unwrap()
                ) < 1e-8
            );
        }
    }
    #[test]
    fn dissolve_closed_bowl_and_cyclic_ellipse_folds_preserve_material_orientation() {
        let mut n = 1;
        let mut bowl = polygon(
            &[(0., 100.), (200., 100.), (200., 500.), (0., 500.)],
            true,
            &mut n,
        );
        bowl.segments[0].kind = SegmentKind::Cubic {
            first: Point::new(200. / 3., -100. / 3.).unwrap(),
            second: Point::new(400. / 3., -100. / 3.).unwrap(),
        };
        let bowl = Path {
            subpaths: vec![bowl],
        };
        let result = run(&bowl, Affine::identity(), "nonzero", -60., true).unwrap();
        assert!(result.removed_loops >= 1);
        assert!(
            result.copy.path.subpaths[0]
                .anchors
                .iter()
                .any(|a| local_distance(a.point, Point::new(100., 61.).unwrap()) < 0.0001)
        );
        let mut ellipse = cubic_circle();
        for a in &mut ellipse.subpaths[0].anchors {
            a.point.y *= 0.4;
        }
        for e in &mut ellipse.subpaths[0].segments {
            if let SegmentKind::Cubic { first, second } = &mut e.kind {
                first.y *= 0.4;
                second.y *= 0.4;
            }
        }
        for seam in 0..4 {
            let mut source = ellipse.clone();
            source.subpaths[0].anchors.rotate_left(seam);
            source.subpaths[0].segments.rotate_left(seam);
            for reverse in [false, true] {
                let source = if reverse {
                    reversed(&source)
                } else {
                    source.clone()
                };
                for map in [
                    Affine::identity(),
                    Affine::new([-1., 0., 0., 1., 230., 17.]).unwrap(),
                ] {
                    let result = run_tolerance(&source, map, "nonzero", -30., true, 0.25).unwrap();
                    assert_eq!(result.removed_loops, 2);
                    let sub = &result.copy.path.subpaths[0];
                    assert!(sub.closed);
                    assert_eq!(sub.segments.len(), 4);
                    for x in [-60.6217782649107, 60.6217782649107] {
                        assert!(
                            sub.anchors
                                .iter()
                                .any(|a| local_distance(a.point, Point::new(x, 0.).unwrap()) < 0.1)
                        );
                    }
                }
            }
        }
        assert!(
            run_tolerance(
                &cubic_circle(),
                Affine::identity(),
                "nonzero",
                -120.,
                true,
                0.25
            )
            .is_err()
        );
        let ordinary = run_tolerance(
            &cubic_circle(),
            Affine::identity(),
            "nonzero",
            400.,
            true,
            0.25,
        )
        .unwrap();
        assert_eq!(ordinary.copy.path.subpaths[0].segments.len(), 4);
        assert_eq!(ordinary.removed_loops, 0);
    }
    #[test]
    fn dissolve_clips_terminal_inversion_at_solved_cusp_without_backward_connector() {
        let mut n = 1;
        let mut sub = polygon(&[(0., 0.), (100., 0.)], false, &mut n);
        sub.segments[0].kind = SegmentKind::Cubic {
            first: Point::new(0., 0.).unwrap(),
            second: Point::new(60., 100.).unwrap(),
        };
        let source = Path {
            subpaths: vec![sub],
        };
        for reverse in [false, true] {
            let source = if reverse {
                reversed(&source)
            } else {
                source.clone()
            };
            let amount = if reverse { -8. } else { 8. };
            let raw =
                run_tolerance(&source, Affine::identity(), "nonzero", amount, false, 0.25).unwrap();
            let original =
                Curve::from_segment(&source, &source.subpaths[0].segments[0], Affine::identity())
                    .unwrap();
            let raw_curves = raw.copy.path.subpaths[0]
                .segments
                .iter()
                .map(|e| Curve::from_segment(&raw.copy.path, e, Affine::identity()).unwrap())
                .collect::<Vec<_>>();
            assert!(normal_error(&original, amount, &raw_curves) < 0.25);
            assert!(
                distance(
                    raw_curves[0].at(0.).unwrap(),
                    parallel(&original, 0., amount).unwrap()
                ) < 1e-12
            );
            assert!(
                distance(
                    raw_curves.last().unwrap().at(1.).unwrap(),
                    parallel(&original, 1., amount).unwrap()
                ) < 1e-12
            );
            assert_eq!(raw.removed_loops, 0);
            let result = run_tolerance(
                &source,
                Affine::identity(),
                "nonzero",
                if reverse { -8. } else { 8. },
                true,
                0.25,
            )
            .unwrap();
            let sub = &result.copy.path.subpaths[0];
            let cut = if reverse {
                sub.anchors.last().unwrap()
            } else {
                &sub.anchors[0]
            };
            assert!(
                local_distance(
                    cut.point,
                    Point::new(6.856713604864115, -4.121342649485496).unwrap()
                ) < 0.0001
            );
            assert_eq!(result.removed_loops, 1);
            assert!(!sub.closed);
            assert_eq!(cut.incoming, HandleMode::Free);
            assert_eq!(cut.outgoing, HandleMode::Free);
        }
    }
    #[test]
    fn closed_seam_bevel_is_explicit_even_when_last_source_is_line() {
        let mut n = 1;
        let path = Path {
            subpaths: vec![polygon(
                &[(0., 0.), (1000., -10.), (1000., 10.)],
                true,
                &mut n,
            )],
        };
        let (curves, _, _, bevels) = crossings::dissolved_offset(
            &path,
            &path.subpaths[0],
            Affine::identity(),
            10.,
            0.1875,
            1.,
            &mut OffsetBudget::default(),
        )
        .unwrap();
        assert_eq!(bevels, 1);
        assert_eq!(curves.len(), 1);
        let curves = &curves[0].curves;
        assert_eq!(curves.len(), 4);
        for i in 0..curves.len() {
            assert!(
                distance(
                    curves[i].curve.at(1.).unwrap(),
                    curves[(i + 1) % curves.len()].curve.at(0.).unwrap()
                ) < 1e-10
            );
        }
    }
    #[test]
    fn raw_trace_retains_reversed_middle_cusps_endpoints_and_signed_tangents() {
        let mut n = 1;
        let mut sub = polygon(&[(0., 25.), (100., 25.)], false, &mut n);
        sub.segments[0].kind = SegmentKind::Cubic {
            first: Point::new(100. / 3., -25. / 3.).unwrap(),
            second: Point::new(200. / 3., -25. / 3.).unwrap(),
        };
        let path = Path {
            subpaths: vec![sub],
        };
        for reverse in [false, true] {
            let path = if reverse {
                reversed(&path)
            } else {
                path.clone()
            };
            let amount = if reverse { 60. } else { -60. };
            let result =
                run_tolerance(&path, Affine::identity(), "nonzero", amount, false, 0.25).unwrap();
            assert_eq!(result.removed_loops, 0);
            let sub = &result.copy.path.subpaths[0];
            let source =
                Curve::from_segment(&path, &path.subpaths[0].segments[0], Affine::identity())
                    .unwrap();
            let curves = sub
                .segments
                .iter()
                .map(|e| Curve::from_segment(&result.copy.path, e, Affine::identity()).unwrap())
                .collect::<Vec<_>>();
            assert!(normal_error(&source, amount, &curves) < 0.25);
            assert!(
                distance(
                    curves[0].at(0.).unwrap(),
                    parallel(&source, 0., amount).unwrap()
                ) < 1e-12
            );
            assert!(
                distance(
                    curves.last().unwrap().at(1.).unwrap(),
                    parallel(&source, 1., amount).unwrap()
                ) < 1e-12
            );
            let half = (1.2_f64.powf(2. / 3.) - 1.).sqrt() / 2.;
            for t in [0.5 - half, 0.5 + half] {
                let expected = parallel(&source, t, amount).unwrap();
                let index = sub
                    .anchors
                    .iter()
                    .position(|a| (a.point.x - expected.x).hypot(a.point.y - expected.y) < 1e-7)
                    .unwrap();
                let incoming = direction(&curves[index - 1], 1.).unwrap();
                let outgoing = direction(&curves[index], 0.).unwrap();
                assert!(incoming.0 * outgoing.0 + incoming.1 * outgoing.1 < -0.999999);
                assert!(!sub.anchors[index].symmetrical);
            }
        }
        // A narrow negative interval missed by 256 fixed stations still exists
        // as an explicitly retained signed branch, rather than being dissolved.
        let c = 0.503;
        let mut sub = path.subpaths[0].clone();
        sub.anchors[0].point = Point::new(0., 100. * c * c).unwrap();
        sub.anchors[1].point = Point::new(100., 100. * (1. - c) * (1. - c)).unwrap();
        sub.segments[0].kind = SegmentKind::Cubic {
            first: Point::new(100. / 3., 100. * c * c - 200. * c / 3.).unwrap(),
            second: Point::new(200. / 3., 100. * (1. - c) * (1. - c) - 200. * (1. - c) / 3.)
                .unwrap(),
        };
        let result = run_tolerance(
            &Path {
                subpaths: vec![sub],
            },
            Affine::identity(),
            "nonzero",
            -50.000001,
            false,
            0.25,
        )
        .unwrap();
        assert!(result.copy.path.subpaths[0].segments.len() >= 3);
        assert_eq!(result.removed_loops, 0);
    }
    #[test]
    fn raw_inverted_circle_keeps_four_spans_and_ellipse_keeps_its_loop_tips() {
        let circle = cubic_circle();
        for map in [
            Affine::identity(),
            Affine::new([-1., 0., 0., 1., 230., 17.]).unwrap(),
        ] {
            let result = run_tolerance(&circle, map, "nonzero", -120., false, 0.25).unwrap();
            let sub = &result.copy.path.subpaths[0];
            assert_eq!(sub.segments.len(), 4);
            assert_eq!(result.removed_loops, 0);
            for (old, new) in circle.subpaths[0].segments.iter().zip(&sub.segments) {
                let source = Curve::from_segment(&circle, old, map).unwrap();
                let output = Curve::from_segment(&result.copy.path, new, map).unwrap();
                let signed = if map.values()[0] < 0. { 120. } else { -120. };
                assert!(normal_error(&source, signed, std::slice::from_ref(&output)) < 0.25);
                let a = direction(&source, 0.).unwrap();
                let b = direction(&output, 0.).unwrap();
                assert!(a.0 * b.0 + a.1 * b.1 < -0.999999);
            }
        }
        let mut ellipse = circle;
        for a in &mut ellipse.subpaths[0].anchors {
            a.point.y *= 0.4;
        }
        for e in &mut ellipse.subpaths[0].segments {
            if let SegmentKind::Cubic { first, second } = &mut e.kind {
                first.y *= 0.4;
                second.y *= 0.4;
            }
        }
        let raw =
            run_tolerance(&ellipse, Affine::identity(), "nonzero", -30., false, 0.25).unwrap();
        for x in [-70., 70.] {
            assert!(
                raw.copy.path.subpaths[0]
                    .anchors
                    .iter()
                    .any(|a| (a.point.x - x).hypot(a.point.y) < 1e-9)
            );
        }
        assert_eq!(raw.removed_loops, 0);
        let clean =
            run_tolerance(&ellipse, Affine::identity(), "nonzero", -30., true, 0.25).unwrap();
        assert_eq!(clean.removed_loops, 2);
        assert!(
            run_tolerance(
                &cubic_circle(),
                Affine::identity(),
                "nonzero",
                -120.,
                true,
                0.25
            )
            .is_err()
        );
    }
    fn bounds(sub: &Subpath, map: Affine<Local, Document>) -> (f64, f64, f64, f64) {
        let points = sub
            .anchors
            .iter()
            .map(|a| map.point(a.point).unwrap())
            .collect::<Vec<_>>();
        (
            points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min),
            points.iter().map(|p| p.y).fold(f64::INFINITY, f64::min),
            points.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max),
            points.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max),
        )
    }
    #[test]
    fn closed_outset_material_side_holes_evenodd_nonzero_and_reflection() {
        let mut n = 1;
        let outer = polygon(
            &[(0., 0.), (100., 0.), (100., 100.), (0., 100.)],
            true,
            &mut n,
        );
        let hole = polygon(
            &[(30., 30.), (30., 70.), (70., 70.), (70., 30.)],
            true,
            &mut n,
        );
        let p = Path {
            subpaths: vec![outer.clone(), hole],
        };
        let q = run(&p, Affine::identity(), "nonzero", 10., false).unwrap();
        assert_eq!(
            bounds(&q.copy.path.subpaths[0], Affine::identity()),
            (-10., -10., 110., 110.)
        );
        assert_eq!(
            bounds(&q.copy.path.subpaths[1], Affine::identity()),
            (40., 40., 60., 60.)
        );
        assert!(run(&p, Affine::identity(), "nonzero", -25., false).is_ok());
        assert!(run(&p, Affine::identity(), "nonzero", -15., true).is_err());
        assert!(
            run(
                &Path {
                    subpaths: vec![outer.clone()]
                },
                Affine::identity(),
                "nonzero",
                -60.,
                false
            )
            .is_ok()
        );
        let mut p = p;
        p.subpaths[1] = polygon(
            &[(30., 30.), (70., 30.), (70., 70.), (30., 70.)],
            true,
            &mut n,
        );
        assert!(run(&p, Affine::identity(), "nonzero", 10., false).is_err());
        let map = Affine::new([-2., 0., 0., 0.5, 200., 30.]).unwrap();
        let q = run(&p, map, "evenodd", 5., false).unwrap();
        assert_eq!(bounds(&q.copy.path.subpaths[0], map), (-5., 25., 205., 85.));
        assert_eq!(bounds(&q.copy.path.subpaths[1], map), (65., 50., 135., 60.));
    }
    #[test]
    fn tapered_stem_optional_cleanup_removes_loop_and_zero_duplicates_exactly() {
        let mut n = 1;
        let p = Path {
            subpaths: vec![polygon(
                &[
                    (0., 0.),
                    (160., 0.),
                    (160., 60.),
                    (100., 60.),
                    (85., 140.),
                    (75., 140.),
                    (60., 60.),
                    (0., 60.),
                ],
                true,
                &mut n,
            )],
        };
        let raw = run(&p, Affine::identity(), "nonzero", -15., false).unwrap();
        assert_eq!(raw.removed_loops, 0);
        let clean = run(&p, Affine::identity(), "nonzero", -15., true).unwrap();
        assert!(clean.removed_loops > 0);
        assert!(
            clean.copy.path.subpaths[0].anchors.len() < raw.copy.path.subpaths[0].anchors.len()
        );
        let zero = run(&p, Affine::identity(), "nonzero", 0., true).unwrap();
        for (a, b) in p.subpaths[0]
            .anchors
            .iter()
            .zip(&zero.copy.path.subpaths[0].anchors)
        {
            assert_eq!(a.point, b.point);
            assert_ne!(a.id, b.id);
        }
    }
    #[test]
    fn curved_open_run_is_fitted_in_document_space_and_positive_right() {
        let mut n = 1;
        let mut s = polygon(&[(0., 0.), (100., 0.)], false, &mut n);
        s.segments[0].kind = SegmentKind::Cubic {
            first: Point::new(20., 50.).unwrap(),
            second: Point::new(80., 50.).unwrap(),
        };
        let p = Path { subpaths: vec![s] };
        let q = run(&p, Affine::identity(), "nonzero", 8., false).unwrap();
        assert!(!q.copy.path.subpaths[0].closed);
        assert!(
            q.copy.path.subpaths[0]
                .segments
                .iter()
                .any(|e| matches!(e.kind, SegmentKind::Cubic { .. }))
        );
        assert!(q.sampled_deviation <= 0.01);
        let source =
            Curve::from_segment(&p, &p.subpaths[0].segments[0], Affine::identity()).unwrap();
        for i in 0..=20 {
            let target = parallel(&source, i as f64 / 20., 8.).unwrap();
            let mut error = f64::INFINITY;
            for edge in &q.copy.path.subpaths[0].segments {
                let c = Curve::from_segment(&q.copy.path, edge, Affine::identity()).unwrap();
                let (near, _) = c.closest(target, 0.0001).unwrap();
                error = error.min(distance(target, near));
            }
            assert!(error <= 0.01, "{i}: {error}");
        }

        let a = q.copy.path.subpaths[0].anchors[0].point;
        assert!((a.x - 8. * 50. / 20_f64.hypot(50.)).abs() < 1e-9);
        assert!((a.y + 8. * 20. / 20_f64.hypot(50.)).abs() < 1e-9);
    }
    #[test]
    fn ambiguous_touch_cusp_and_unsupported_curve_fail() {
        let mut n = 1;
        let p = Path {
            subpaths: vec![
                polygon(&[(0., 0.), (50., 0.), (50., 50.), (0., 50.)], true, &mut n),
                polygon(
                    &[(50., 0.), (100., 0.), (100., 50.), (50., 50.)],
                    true,
                    &mut n,
                ),
            ],
        };
        assert!(run(&p, Affine::identity(), "evenodd", 1., false).is_err());
        let mut p = Path {
            subpaths: vec![polygon(&[(0., 0.), (30., 0.), (0., 0.)], false, &mut n)],
        };
        assert!(run(&p, Affine::identity(), "nonzero", 1., false).is_err());
        p.subpaths[0].segments[0].kind = SegmentKind::Quadratic {
            control: Point::new(10., 10.).unwrap(),
        };
        assert!(run(&p, Affine::identity(), "nonzero", 1., false).is_err());
    }
}
