// SPDX-License-Identifier: GPL-3.0-or-later
//! Captured representative-point utilities; ownership and SVG live in the host layers.
use crate::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UtilityKind {
    Align,
    Space,
    Random,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UtilityAxis {
    X,
    Y,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UtilityReference {
    Active,
    Bounds,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UtilitySettings {
    pub kind: UtilityKind,
    pub axis: UtilityAxis,
    pub reference: UtilityReference,
    pub strength: f64,
}
/// Deterministic creative samples, generated once at operation capture. Not cryptographic.
pub fn random_samples(seed: u64, count: usize) -> Vec<[f64; 2]> {
    let mut state = seed;
    let mut next = || {
        state = state.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^= z >> 31;
        (z >> 11) as f64 / (1_u64 << 53) as f64
    };
    (0..count).map(|_| [next(), next()]).collect()
}
pub fn translations(
    points: &[Point<Document>],
    settings: UtilitySettings,
    active: Option<(Point<Document>, Option<usize>)>,
    random: &[[f64; 2]],
) -> Result<Vec<Vector<Document>>> {
    finite(&[settings.strength])?;
    if !(0. ..=1.).contains(&settings.strength) {
        return Err(Error("Utility strength must be between 0 and 1".into()));
    }
    if points.is_empty() {
        return Err(Error("Select utility items".into()));
    }
    for p in points {
        finite(&[p.x, p.y])?;
    }
    let coordinate = |p: Point<Document>| {
        if settings.axis == UtilityAxis::X {
            p.x
        } else {
            p.y
        }
    };
    let values = points.iter().map(|p| coordinate(*p)).collect::<Vec<_>>();
    let min = values.iter().copied().fold(f64::INFINITY, f64::min);
    let max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let mut targets = values.clone();
    match settings.kind {
        UtilityKind::Align => {
            let target = if settings.reference == UtilityReference::Active {
                let (p, index) = active.ok_or_else(|| {
                    Error("Align to Active needs an eligible active reference".into())
                })?;
                finite(&[p.x, p.y])?;
                if index.is_some_and(|i| i >= points.len()) {
                    return Err(Error("Stale active utility item".into()));
                }
                coordinate(p)
            } else {
                min / 2. + max / 2.
            };
            targets.fill(target);
        }
        UtilityKind::Space => {
            if points.len() > 1 {
                let mut order = (0..points.len()).collect::<Vec<_>>();
                order.sort_by(|a, b| values[*a].partial_cmp(&values[*b]).unwrap().then(a.cmp(b)));
                for (rank, index) in order.into_iter().enumerate() {
                    let t = rank as f64 / (points.len() - 1) as f64;
                    targets[index] = min * (1. - t) + max * t;
                }
            }
        }
        UtilityKind::Random => {
            if random.len() != points.len() {
                return Err(Error("Random samples do not match captured items".into()));
            }
            for (index, samples) in random.iter().enumerate() {
                let u = samples[usize::from(settings.axis == UtilityAxis::Y)];
                if !u.is_finite() || !(0. ..1.).contains(&u) {
                    return Err(Error("Invalid captured random sample".into()));
                }
                targets[index] = min * (1. - u) + max * u;
            }
        }
    }
    let scale = (max - min).abs().max(1.);
    finite(&[scale])?;
    targets
        .iter()
        .zip(values)
        .map(|(target, old)| {
            let amount = (*target - old) * settings.strength;
            finite(&[amount])?;
            let amount = if amount.abs() <= 128. * f64::EPSILON * scale {
                0.
            } else {
                // These tools place coordinates, rather than promise an exact real delta.
                // Round the intended representative once, then translate by its actual
                // representable displacement. Never report an underflowed move as success.
                let placed = old + amount;
                finite(&[placed])?;
                let represented = placed - old;
                if represented == 0. {
                    return Err(Error(
                        "Utility placement is below document coordinate precision".into(),
                    ));
                }
                represented
            };
            if settings.axis == UtilityAxis::X {
                Vector::new(amount, 0.)
            } else {
                Vector::new(0., amount)
            }
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spacing_source_ties_active_bounds_and_random_capture() {
        let p = [
            Point::new(40., 10.).unwrap(),
            Point::new(0., 30.).unwrap(),
            Point::new(10., 20.).unwrap(),
            Point::new(10., 40.).unwrap(),
        ];
        let mut s = UtilitySettings {
            kind: UtilityKind::Space,
            axis: UtilityAxis::X,
            reference: UtilityReference::Bounds,
            strength: 1.,
        };
        let d = translations(&p, s, None, &[]).unwrap();
        assert!((p[2].x + d[2].x - 40. / 3.).abs() < 1e-12);
        assert!((p[3].x + d[3].x - 80. / 3.).abs() < 1e-12);
        assert_eq!(d[0].x, 0.);
        s.kind = UtilityKind::Align;
        s.reference = UtilityReference::Active;
        let d = translations(&p, s, Some((p[2], Some(2))), &[]).unwrap();
        assert_eq!(d[2].x, 0.);
        assert_eq!(d[0].x, -30.);
        s.reference = UtilityReference::Bounds;
        assert_eq!(translations(&p, s, None, &[]).unwrap()[0].x, -20.);
        s.kind = UtilityKind::Random;
        let random = random_samples(77, p.len());
        let one = translations(&p, s, None, &random).unwrap();
        s.strength = 0.;
        assert!(
            translations(&p, s, None, &random)
                .unwrap()
                .iter()
                .all(|d| d.x == 0. && d.y == 0.)
        );
        s.strength = 1.;
        assert_eq!(translations(&p, s, None, &random).unwrap(), one);
        assert_ne!(random_samples(78, p.len()), random);
    }
}
