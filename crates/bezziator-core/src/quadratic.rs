// SPDX-License-Identifier: GPL-3.0-or-later
//! Degree elevation with outward error bounds for parsed binary64 inputs.
use crate::*;
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScalarElevation {
    pub value: f64,
    pub radius: f64,
    pub ideal: [f64; 2],
}
pub fn up_add(a: f64, b: f64) -> Result<f64> {
    finite(&[a, b])?;
    if a < 0. || b < 0. {
        return Err(Error("negative bound".into()));
    }
    let v = if a == 0. {
        b
    } else if b == 0. {
        a
    } else {
        (a + b).next_up()
    };
    finite(&[v])?;
    Ok(v)
}
pub fn up_mul(a: f64, b: f64) -> Result<f64> {
    finite(&[a, b])?;
    if a < 0. || b < 0. {
        return Err(Error("negative bound".into()));
    }
    let v = if a == 0. || b == 0. {
        0.
    } else if a == 1. {
        b
    } else if b == 1. {
        a
    } else {
        (a * b).next_up()
    };
    finite(&[v])?;
    Ok(v)
}
fn divide(x: f64) -> [f64; 2] {
    if x == 0. {
        [0., 0.]
    } else {
        let v = x / 3.;
        [v.next_down(), v.next_up()]
    }
}
/// Candidate and enclosure of (p+2q)/3. No decimal-source or painted-error claim.
pub fn elevate_scalar(p: f64, q: f64) -> Result<ScalarElevation> {
    finite(&[p, q])?;
    if p == q {
        return Ok(ScalarElevation {
            value: p,
            radius: 0.,
            ideal: [p, p],
        });
    }
    let value = if (p >= 0.) == (q >= 0.) {
        p + (q - p) * (2. / 3.)
    } else {
        p / 3. + (q / 3.) * 2.
    };
    let a = divide(p);
    let b = divide(q);
    let b = if q == 0. {
        b
    } else {
        [(b[0] * 2.).next_down(), (b[1] * 2.).next_up()]
    };
    let ideal = [(a[0] + b[0]).next_down(), (a[1] + b[1]).next_up()];
    finite(&[value, ideal[0], ideal[1]])?;
    let distance = |v: f64| {
        if v == value {
            0.
        } else {
            (value - v).abs().next_up()
        }
    };
    let radius = distance(ideal[0]).max(distance(ideal[1]));
    finite(&[radius])?;
    Ok(ScalarElevation {
        value,
        radius,
        ideal,
    })
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElevatedQuadratic {
    pub first: Point<Local>,
    pub second: Point<Local>,
    pub control_radii: [[f64; 2]; 2],
    pub document_bound: f64,
}
/// Endpoints are copied exactly. Translation cancels from the certificate.
pub fn elevate(
    p0: Point<Local>,
    q: Point<Local>,
    p2: Point<Local>,
    map: Affine<Local, Document>,
) -> Result<ElevatedQuadratic> {
    let x1 = elevate_scalar(p0.x, q.x)?;
    let y1 = elevate_scalar(p0.y, q.y)?;
    let x2 = elevate_scalar(p2.x, q.x)?;
    let y2 = elevate_scalar(p2.y, q.y)?;
    let first = Point::new(x1.value, y1.value)?;
    let second = Point::new(x2.value, y2.value)?;
    for p in [p0, q, p2, first, second] {
        map.point(p)?;
    }
    let [a, b, c, d, _, _] = map.values();
    let propagated = |rx, ry| -> Result<f64> {
        up_add(
            up_add(up_mul(a.abs(), rx)?, up_mul(c.abs(), ry)?)?,
            up_add(up_mul(b.abs(), rx)?, up_mul(d.abs(), ry)?)?,
        )
    };
    let document_bound = up_mul(
        (4_f64 / 9.).next_up(),
        up_add(
            propagated(x1.radius, y1.radius)?,
            propagated(x2.radius, y2.radius)?,
        )?,
    )?;
    Ok(ElevatedQuadratic {
        first,
        second,
        control_radii: [[x1.radius, y1.radius], [x2.radius, y2.radius]],
        document_bound,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_and_extreme_cases() {
        for v in [0., -0., f64::MAX, -f64::MAX, f64::from_bits(1)] {
            assert_eq!(elevate_scalar(v, v).unwrap().radius, 0.)
        }
        for (p, q) in [
            (0., 3.),
            (-f64::MAX, f64::MAX),
            (0., f64::from_bits(1)),
            (1e308, -1e308),
        ] {
            let r = elevate_scalar(p, q).unwrap();
            assert!(r.value.is_finite() && r.radius.is_finite());
            assert!(r.ideal[0] <= r.ideal[1]);
        }
        assert!(elevate_scalar(f64::NAN, 0.).is_err());
    }
    #[test]
    fn polynomial_controls_and_translation_independent_bound() {
        let p = |x, y| Point::new(x, y).unwrap();
        let a = elevate(p(0., 0.), p(3., 6.), p(6., 0.), Affine::identity()).unwrap();
        assert_eq!(a.first, p(2., 4.));
        assert_eq!(a.second, p(4., 4.));
        let b = elevate(
            p(0., 0.),
            p(3., 6.),
            p(6., 0.),
            Affine::new([1., 0., 0., 1., 1e100, -1e100]).unwrap(),
        )
        .unwrap();
        assert_eq!(a.document_bound, b.document_bound);
        assert_eq!(
            elevate(p(1e308, 0.), p(1e308, 0.), p(1e308, 0.), Affine::identity())
                .unwrap()
                .document_bound,
            0.
        );
    }
}
