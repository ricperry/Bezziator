// SPDX-License-Identifier: GPL-3.0-or-later
//! Small document-space slide/fitting helpers. Deviation is sampled, not a certificate.
use crate::{curves::Curve, *};
pub const MAX_SAMPLES: usize = 2048;
pub const MAX_WORK: usize = 1_000_000;
fn tick(work: &mut usize) -> Result<()> {
    *work += 1;
    if *work > MAX_WORK {
        Err(Error("Slide sampling/refinement work limit reached".into()))
    } else {
        Ok(())
    }
}
fn mix(a: Point<Document>, b: Point<Document>, t: f64) -> Result<Point<Document>> {
    Point::new(a.x * (1. - t) + b.x * t, a.y * (1. - t) + b.y * t)
}
pub fn unit(x: f64, y: f64) -> Result<Option<(f64, f64)>> {
    let r = x.hypot(y);
    finite(&[r])?;
    Ok((r > 0.).then(|| (x / r, y / r)))
}
pub fn endpoint_direction(c: &Curve, end: bool) -> Result<Option<(f64, f64)>> {
    let p = match c {
        Curve::Line(a, b) => vec![*a, *b],
        Curve::Cubic(p) => p.to_vec(),
        _ => return Err(Error("Slide supports line/cubic curves only".into())),
    };
    let a = if end { p[p.len() - 1] } else { p[0] };
    for i in 1..p.len() {
        let b = if end { p[p.len() - 1 - i] } else { p[i] };
        let d = if end {
            (a.x - b.x, a.y - b.y)
        } else {
            (b.x - a.x, b.y - a.y)
        };
        if let Some(u) = unit(d.0, d.1)? {
            return Ok(Some(u));
        }
    }
    Ok(None)
}
/// Forward direction on both incident branches; a cusp deterministically uses outgoing.
pub fn node_tangent(
    incoming: Option<&Curve>,
    outgoing: Option<&Curve>,
) -> Result<(Option<(f64, f64)>, bool)> {
    let a = incoming
        .map(|c| endpoint_direction(c, true))
        .transpose()?
        .flatten();
    let b = outgoing
        .map(|c| endpoint_direction(c, false))
        .transpose()?
        .flatten();
    Ok(match (a, b) {
        (Some(a), Some(b)) => {
            let sum = (a.0 + b.0, a.1 + b.1);
            if sum.0.hypot(sum.1) <= 1e-12 {
                (Some(b), true)
            } else {
                (unit(sum.0, sum.1)?, false)
            }
        }
        (a, b) => (b.or(a), false),
    })
}
pub fn split(c: &Curve, t: f64) -> Result<(Curve, Curve)> {
    if !t.is_finite() || !(0.0..=1.0).contains(&t) {
        return Err(Error("Invalid slide parameter".into()));
    }
    Ok(match c {
        Curve::Line(a, b) => {
            let m = mix(*a, *b, t)?;
            (Curve::Line(*a, m), Curve::Line(m, *b))
        }
        Curve::Cubic(p) => {
            let a = mix(p[0], p[1], t)?;
            let b = mix(p[1], p[2], t)?;
            let c = mix(p[2], p[3], t)?;
            let d = mix(a, b, t)?;
            let e = mix(b, c, t)?;
            let f = mix(d, e, t)?;
            (Curve::Cubic([p[0], a, d, f]), Curve::Cubic([f, e, c, p[3]]))
        }
        _ => {
            return Err(Error(
                "Slide supports lines/cubics; convert the curve explicitly first".into(),
            ));
        }
    })
}
pub fn portion(c: &Curve, a: f64, b: f64) -> Result<Curve> {
    if a == 0. && b == 1. {
        return Ok(c.clone());
    }
    if a > b {
        return Err(Error("Crossed slide landmarks".into()));
    }
    let left = split(c, b)?.0;
    if b == 0. {
        return Ok(left);
    }
    Ok(split(&left, a / b)?.1)
}
pub fn length(c: &Curve, tolerance: f64, work: &mut usize) -> Result<f64> {
    tick(work)?;
    let origin = c.at(0.)?;
    let relative = c.transformed(translation(-origin.x, -origin.y)?)?;
    let (lo, hi) = relative.length_interval_with_budget(tolerance, work)?;
    tick(work)?;
    Ok(lo / 2. + hi / 2.)
}
pub fn distance_parameter(
    c: &Curve,
    distance: f64,
    total: f64,
    tolerance: f64,
    work: &mut usize,
) -> Result<f64> {
    finite(&[distance, total, tolerance])?;
    if total < 0. || tolerance <= 0. {
        return Err(Error("Invalid slide distance settings".into()));
    }
    if distance <= 0. || total == 0. {
        return Ok(0.);
    }
    if distance >= total {
        return Ok(1.);
    }
    if matches!(c, Curve::Line(..)) {
        return Ok(distance / total);
    }
    if distance > total / 2. {
        let reversed = match c {
            Curve::Line(a, b) => Curve::Line(*b, *a),
            Curve::Cubic(p) => Curve::Cubic([p[3], p[2], p[1], p[0]]),
            _ => return Err(Error("Unsupported slide curve".into())),
        };
        return Ok(1. - distance_parameter(&reversed, total - distance, total, tolerance, work)?);
    }
    let precision = tolerance.min(distance * 1e-4);
    let (mut a, mut b) = (0., 1.);
    for _ in 0..40 {
        tick(work)?;
        let t = (a + b) / 2.;
        let d = length(&portion(c, 0., t)?, tolerance / 8., work)?;
        if (d - distance).abs() <= precision {
            return Ok(t);
        }
        if d < distance { a = t } else { b = t }
    }
    Err(Error("Slide distance inversion did not converge".into()))
}
fn point_line(p: Point<Document>, a: Point<Document>, b: Point<Document>) -> Result<f64> {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len = dx.hypot(dy);
    if len == 0. {
        return Ok((p.x - a.x).hypot(p.y - a.y));
    }
    let t = (((p.x - a.x) * (dx / len) + (p.y - a.y) * (dy / len)) / len).clamp(0., 1.);
    Ok((p.x - a.x - t * dx).hypot(p.y - a.y - t * dy))
}
fn sample_leaf(
    c: &Curve,
    tolerance: f64,
    depth: u8,
    points: &mut Vec<Point<Document>>,
    work: &mut usize,
) -> Result<()> {
    tick(work)?;
    if points.len() >= MAX_SAMPLES {
        return Err(Error(
            "Slide sample limit reached; increase tolerance".into(),
        ));
    }
    let flat = match c {
        Curve::Line(..) => true,
        Curve::Cubic(p) => {
            point_line(p[1], p[0], p[3])?.max(point_line(p[2], p[0], p[3])?) <= tolerance
        }
        _ => return Err(Error("Unsupported slide curve".into())),
    };
    if flat && depth >= 3 {
        points.push(c.at(1.)?);
        return Ok(());
    }
    if depth >= 14 {
        return Err(Error("Slide subdivision limit reached".into()));
    }
    let (a, b) = split(c, 0.5)?;
    sample_leaf(&a, tolerance, depth + 1, points, work)?;
    sample_leaf(&b, tolerance, depth + 1, points, work)
}
pub fn samples(pieces: &[Curve], tolerance: f64, work: &mut usize) -> Result<Vec<Point<Document>>> {
    if pieces.is_empty() || !tolerance.is_finite() || tolerance <= 0. {
        return Err(Error(
            "Slide needs curves and a positive finite tolerance".into(),
        ));
    }
    let mut points = Vec::new();
    if let Some(c) = pieces.first() {
        points.push(c.at(0.)?)
    }
    for c in pieces {
        sample_leaf(c, tolerance, 0, &mut points, work)?
    }
    Ok(points)
}
fn controls(c: &Curve) -> Result<[Point<Document>; 4]> {
    match c {
        Curve::Cubic(p) => Ok(*p),
        Curve::Line(a, b) => Ok([*a, mix(*a, *b, 1. / 3.)?, mix(*a, *b, 2. / 3.)?, *b]),
        _ => Err(Error("Unsupported slide curve".into())),
    }
}
fn derivative(p: &[Point<Document>; 4], t: f64) -> (f64, f64) {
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
/// Fixed endpoints, nonnegative tangent magnitudes. Iterative parameter adjustment is
/// a practical fit, verified separately against samples in both directions.
pub fn fit(
    pieces: &[Curve],
    start: Point<Document>,
    end: Point<Document>,
    original: &Curve,
    blend: f64,
    tolerance: f64,
    work: &mut usize,
) -> Result<Curve> {
    fit_inner(pieces, start, end, original, blend, tolerance, work, false)
}
/// Offset stations are already sampled. Retain the same fitting solver and its
/// independent acceptance check without subdividing each exact line eight times.
pub(crate) fn fit_polyline(
    points: &[Point<Document>],
    tolerance: f64,
    work: &mut usize,
) -> Result<Curve> {
    let start = *points
        .first()
        .ok_or_else(|| Error("Offset needs stations".into()))?;
    let end = *points.last().unwrap();
    let pieces = points
        .windows(2)
        .map(|p| Curve::Line(p[0], p[1]))
        .collect::<Vec<_>>();
    fit_inner(
        &pieces,
        start,
        end,
        &Curve::Line(start, end),
        1.,
        tolerance,
        work,
        true,
    )
}
#[allow(clippy::too_many_arguments)]
fn fit_inner(
    pieces: &[Curve],
    start: Point<Document>,
    end: Point<Document>,
    original: &Curve,
    blend: f64,
    tolerance: f64,
    work: &mut usize,
    polyline_stations: bool,
) -> Result<Curve> {
    if pieces.is_empty()
        || !tolerance.is_finite()
        || tolerance <= 0.
        || !blend.is_finite()
        || !(0.0..=1.0).contains(&blend)
    {
        return Err(Error("Invalid slide fit settings".into()));
    }
    if pieces.len() == 1 {
        return Ok(pieces[0].clone());
    }
    let chord = (end.x - start.x, end.y - start.y);
    let size = chord.0.hypot(chord.1);
    if size > 0. {
        let mut previous = 0.;
        let mut straight = true;
        for c in pieces {
            for p in controls(c)? {
                let along = ((p.x - start.x) * (chord.0 / size)
                    + (p.y - start.y) * (chord.1 / size))
                    / size;
                if point_line(p, start, end)? > 128. * f64::EPSILON * size
                    || along + 128. * f64::EPSILON < previous
                    || along > 1. + 128. * f64::EPSILON
                {
                    straight = false;
                }
                previous = along;
            }
        }
        if straight {
            return Ok(Curve::Line(start, end));
        }
    }

    let u = endpoint_direction(&pieces[0], false)?.or(unit(end.x - start.x, end.y - start.y)?);
    let v = endpoint_direction(pieces.last().unwrap(), true)?
        .or(unit(end.x - start.x, end.y - start.y)?);
    let (Some(u), Some(v)) = (u, v) else {
        return Ok(Curve::Cubic([start; 4]));
    };
    let points = if polyline_stations {
        let mut points = vec![start];
        for piece in pieces {
            tick(work)?;
            points.push(piece.at(1.)?);
        }
        points
    } else {
        samples(pieces, tolerance / 4., work)?
    };
    let mut cumulative = vec![0.];
    for pair in points.windows(2) {
        cumulative.push(
            cumulative.last().unwrap() + (pair[1].x - pair[0].x).hypot(pair[1].y - pair[0].y),
        );
    }
    let total = *cumulative.last().unwrap();
    if total == 0. {
        return Ok(Curve::Cubic([start; 4]));
    }
    let mut params = cumulative.iter().map(|s| s / total).collect::<Vec<_>>();
    let chord = (end.x - start.x, end.y - start.y);
    let mut candidate = controls(original)?;
    for _ in 0..32 {
        let (mut c00, mut c01, mut c11, mut x0, mut x1) = (0., 0., 0., 0., 0.);
        for (point, t) in points.iter().zip(&params).skip(1).take(points.len() - 2) {
            tick(work)?;
            let q = 1. - t;
            let b1 = 3. * q * q * t;
            let b2 = 3. * q * t * t;
            let b3 = t * t * t;
            let mut a = (u.0 * b1, u.1 * b1);
            let mut b = (-v.0 * b2, -v.1 * b2);
            let mut rhs = (
                point.x - start.x - (b2 + b3) * chord.0,
                point.y - start.y - (b2 + b3) * chord.1,
            );
            // Eliminate tangential sample-parameter motion from the geometric residual.
            let d = derivative(&candidate, *t);
            if let Some(tangent) = unit(d.0, d.1)? {
                let normal = (-tangent.1, tangent.0);
                let project = |v: (f64, f64)| {
                    let x = v.0 * normal.0 + v.1 * normal.1;
                    (x * normal.0, x * normal.1)
                };
                a = project(a);
                b = project(b);
                rhs = project(rhs);
            }
            c00 += a.0 * a.0 + a.1 * a.1;
            c01 += a.0 * b.0 + a.1 * b.1;
            c11 += b.0 * b.0 + b.1 * b.1;
            x0 += a.0 * rhs.0 + a.1 * rhs.1;
            x1 += b.0 * rhs.0 + b.1 * rhs.1;
        }
        let determinant = c00 * c11 - c01 * c01;
        let mut options = vec![(0., 0.), ((x0 / c00).max(0.), 0.), (0., (x1 / c11).max(0.))];
        if determinant > 1e-14 * c00 * c11 {
            let a = (x0 * c11 - x1 * c01) / determinant;
            let b = (c00 * x1 - c01 * x0) / determinant;
            if a >= 0. && b >= 0. {
                options.push((a, b));
            }
        }
        let (a, b) = options
            .into_iter()
            .filter(|(a, b)| a.is_finite() && b.is_finite())
            .min_by(|(a, b), (c, d)| {
                let cost = |a: f64, b: f64| {
                    c00 * a * a + 2. * c01 * a * b + c11 * b * b - 2. * x0 * a - 2. * x1 * b
                };
                cost(*a, *b).total_cmp(&cost(*c, *d))
            })
            .ok_or_else(|| Error("Slide fit is numerically undefined".into()))?;
        candidate = [
            start,
            Point::new(start.x + u.0 * a, start.y + u.1 * a)?,
            Point::new(end.x - v.0 * b, end.y - v.1 * b)?,
            end,
        ];
        let curve = Curve::Cubic(candidate);
        for i in 1..points.len() - 1 {
            let mut t = params[i];
            for _ in 0..4 {
                tick(work)?;
                let point = curve.at(t)?;
                let d = derivative(&candidate, t);
                let denominator = d.0 * d.0 + d.1 * d.1;
                if denominator == 0. {
                    break;
                }
                let step =
                    ((point.x - points[i].x) * d.0 + (point.y - points[i].y) * d.1) / denominator;
                t = (t - step.clamp(-0.1, 0.1)).clamp(params[i - 1], 1.);
            }
            params[i] = t;
        }
    }
    let old = controls(original)?;
    let old1 = Point::new(
        start.x + (old[1].x - old[0].x),
        start.y + (old[1].y - old[0].y),
    )?;
    let old2 = Point::new(end.x + (old[2].x - old[3].x), end.y + (old[2].y - old[3].y))?;
    candidate[1] = mix(old1, candidate[1], blend)?;
    candidate[2] = mix(old2, candidate[2], blend)?;
    Ok(Curve::Cubic(candidate))
}
pub fn sampled_deviation(
    candidate: &Curve,
    pieces: &[Curve],
    tolerance: f64,
    work: &mut usize,
) -> Result<f64> {
    let mut error: f64 = 0.;
    for p in samples(pieces, tolerance / 4., work)? {
        let (q, _) = candidate.closest_with_budget(p, tolerance / 16., work)?;
        error = error.max((p.x - q.x).hypot(p.y - q.y));
        tick(work)?;
    }
    for p in samples(std::slice::from_ref(candidate), tolerance / 4., work)? {
        let mut distance = f64::INFINITY;
        for c in pieces {
            let (q, _) = c.closest_with_budget(p, tolerance / 16., work)?;
            distance = distance.min((p.x - q.x).hypot(p.y - q.y));
            tick(work)?;
        }
        error = error.max(distance);
    }
    finite(&[error])?;
    Ok(error)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(x: f64, y: f64) -> Point<Document> {
        Point::new(x, y).unwrap()
    }
    #[test]
    fn basis_degeneracy_cusp_and_subcurve() {
        let a = Curve::Cubic([p(0., 0.), p(0., 0.), p(5., 0.), p(10., 0.)]);
        let b = Curve::Line(p(10., 0.), p(10., 10.));
        let (t, cusp) = node_tangent(Some(&a), Some(&b)).unwrap();
        let t = t.unwrap();
        assert!(!cusp);
        assert!((t.0 - 0.5_f64.sqrt()).abs() < 1e-12);
        assert!((t.1 - 0.5_f64.sqrt()).abs() < 1e-12);
        let back = Curve::Line(p(10., 0.), p(0., 0.));
        assert_eq!(
            node_tangent(Some(&a), Some(&back)).unwrap(),
            (Some((-1., 0.)), true)
        );
        assert_eq!(
            node_tangent(None, Some(&Curve::Cubic([p(1., 2.); 4]))).unwrap(),
            (None, false)
        );
        let c = portion(&a, 0.2, 0.7).unwrap();
        for t in [0., 0.2, 0.5, 1.] {
            let x = c.at(t).unwrap();
            let y = a.at(0.2 + 0.5 * t).unwrap();
            assert!((x.x - y.x).abs() < 1e-12);
        }
    }
    #[test]
    fn sampled_fit_limits_and_parameter_settings() {
        let curve = Curve::Cubic([p(0., 0.), p(0., 40.), p(100., 40.), p(100., 0.)]);
        assert!(samples(std::slice::from_ref(&curve), 0., &mut 0).is_err());
        assert!(samples(std::slice::from_ref(&curve), 1e-15, &mut 0).is_err());
        assert!(distance_parameter(&curve, 1., 100., 0., &mut 0).is_err());
        assert!(distance_parameter(&curve, f64::NAN, 100., 0.01, &mut 0).is_err());
    }
}
