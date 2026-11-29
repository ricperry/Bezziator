// SPDX-License-Identifier: GPL-3.0-or-later
//! Explicit elliptical-arc approximation. Never used by Open, Save or picking.
use crate::{curves::Curve, *};
#[derive(Debug)]
pub struct ArcCubics {
    pub pieces: Vec<[Point<Local>; 4]>,
    pub document_bound: f64,
}
/// Cubic Hermite interpolation of each angular interval. For every unit
/// direction, |f''''| <= ||[u v]||F; Hermite error <= R * angle^4 / 384.
/// Retain supplied endpoints exactly and include their reconstructed mismatch.
/// The conservative floating-point allowance rejects unresolved tiny tolerances.
pub fn approximate(
    path: &Path,
    segment: &Segment,
    map: Affine<Local, Document>,
    tolerance: f64,
) -> Result<ArcCubics> {
    finite(&[tolerance])?;
    if tolerance <= 0. {
        return Err(Error("Arc conversion needs a positive tolerance".into()));
    }
    let curve = Curve::from_segment(path, segment, Affine::identity())?;
    let a = path.anchor(segment.start).unwrap().point;
    let b = path.anchor(segment.end).unwrap().point;
    let Curve::Arc {
        center,
        u,
        v,
        start,
        sweep,
    } = curve
    else {
        return Ok(ArcCubics {
            pieces: vec![[a, a, b, b]],
            document_bound: 0.,
        });
    };
    let du = map.vector(Vector::new(u.x, u.y)?)?;
    let dv = map.vector(Vector::new(v.x, v.y)?)?;
    let radius = du.x.hypot(du.y).hypot(dv.x.hypot(dv.y));
    let linear = map.values()[..4].iter().map(|x| x * x).sum::<f64>().sqrt();
    let scale = center.x.abs().max(center.y.abs()) + u.x.hypot(u.y) + v.x.hypot(v.y);
    let rounding = 4096. * f64::EPSILON * (scale * linear + radius + 1.);
    finite(&[radius, rounding])?;
    let point = |theta: f64| -> Result<Point<Local>> {
        let (s, c) = theta.sin_cos();
        Point::new(center.x + u.x * c + v.x * s, center.y + u.y * c + v.y * s)
    };
    let distance = |x: Point<Local>, y: Point<Local>| -> Result<f64> {
        let d = map.vector(Vector::new(x.x - y.x, x.y - y.y)?)?;
        Ok(d.x.hypot(d.y))
    };
    let mismatch = distance(a, point(start)?)?.max(distance(b, point(start + sweep)?)?);
    let allowance = rounding + mismatch;
    if allowance >= tolerance / 2. {
        return Err(Error(
            "Arc conversion tolerance is below the numerical coordinate envelope".into(),
        ));
    }
    let mut count = 1usize;
    while radius * (sweep.abs() / count as f64).powi(4) / 384. + allowance > tolerance {
        count = count.checked_mul(2).filter(|n| *n <= 4096).ok_or_else(|| {
            Error("Arc conversion exceeds 4096 cubics per arc; increase tolerance".into())
        })?;
    }
    let step = sweep / count as f64;
    let derivative = |theta: f64| {
        let (s, c) = theta.sin_cos();
        (
            step * (-u.x * s + v.x * c) / 3.,
            step * (-u.y * s + v.y * c) / 3.,
        )
    };
    let mut pieces = Vec::with_capacity(count);
    let mut p = a;
    for i in 0..count {
        let t = start + i as f64 * step;
        let q = if i + 1 == count { b } else { point(t + step)? };
        let d = derivative(t);
        let e = derivative(t + step);
        pieces.push([
            p,
            Point::new(p.x + d.0, p.y + d.1)?,
            Point::new(q.x - e.0, q.y - e.1)?,
            q,
        ]);
        p = q;
    }
    Ok(ArcCubics {
        pieces,
        document_bound: radius * step.powi(4) / 384. + allowance,
    })
}
