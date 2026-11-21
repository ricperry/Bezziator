// SPDX-License-Identifier: GPL-3.0-or-later
//! Per-contour offset intersection dissolution. Samples propose parameter cells;
//! intersections and retained geometry use the actual directed normal curves.
use super::*;
mod arrangement;

#[derive(Clone)]
enum Geometry {
    Normal(Curve, f64),
    Line(Point<Document>, Point<Document>, (f64, f64)),
}
#[derive(Clone)]
struct Span {
    geometry: Geometry,
    a: f64,
    b: f64,
    start: Option<AnchorId>,
    end: Option<AnchorId>,
    origin: Option<SegmentId>,
    first: Option<Point<Document>>,
    last: Option<Point<Document>>,
}
impl Span {
    fn at(&self, t: f64) -> Result<Point<Document>> {
        if t == 0.
            && let Some(p) = self.first
        {
            return Ok(p);
        }
        if t == 1.
            && let Some(p) = self.last
        {
            return Ok(p);
        }
        let t = self.a + (self.b - self.a) * t;
        match &self.geometry {
            Geometry::Normal(c, d) => parallel(c, t, *d),
            Geometry::Line(a, b, _) => Curve::Line(*a, *b).at(t),
        }
    }
    fn derivative(&self, t: f64) -> Result<(f64, f64)> {
        let parameter = self.a + (self.b - self.a) * t;
        let v = match &self.geometry {
            Geometry::Line(a, b, _) => delta(*a, *b),
            Geometry::Normal(c, d) => {
                let v = velocity(c, parameter);
                let speed = v.0.hypot(v.1);
                if speed == 0. {
                    // A one-sided endpoint limit; Newton never treats an actual
                    // stationary/tangential crossing as a transverse solution.
                    let h = 1e-6;
                    let a = t.max(h) - h;
                    let b = (t + h).min(1.);
                    let v = delta(self.at(a)?, self.at(b)?);
                    return Ok((v.0 / (b - a), v.1 / (b - a)));
                }
                let acceleration = match c {
                    Curve::Cubic(p) => (
                        6. * ((1. - parameter) * (p[2].x - 2. * p[1].x + p[0].x)
                            + parameter * (p[3].x - 2. * p[2].x + p[1].x)),
                        6. * ((1. - parameter) * (p[2].y - 2. * p[1].y + p[0].y)
                            + parameter * (p[3].y - 2. * p[2].y + p[1].y)),
                    ),
                    _ => (0., 0.),
                };
                let g = 1. + d * cross(v, acceleration) / speed.powi(3);
                (g * v.0, g * v.1)
            }
        };
        finite(&[v.0, v.1])?;
        Ok((v.0 * (self.b - self.a), v.1 * (self.b - self.a)))
    }
    fn trim(&self, a: f64, b: f64) -> Self {
        let mut span = self.clone();
        span.a = self.a + (self.b - self.a) * a;
        span.b = self.a + (self.b - self.a) * b;
        if a != 0. {
            span.start = None;
            span.first = None;
        }
        if b != 1. {
            span.end = None;
            span.last = None;
        }
        span
    }
    fn forward(&self, budget: &mut OffsetBudget) -> Result<bool> {
        match &self.geometry {
            Geometry::Normal(c, d) => regular_offset(&between(c, self.a, self.b)?, *d, 0, budget),
            Geometry::Line(_, _, u) => {
                let v = delta(self.at(0.)?, self.at(1.)?);
                Ok(u.0 * v.0 + u.1 * v.1 > 0.)
            }
        }
    }
}
fn between(c: &Curve, a: f64, b: f64) -> Result<Curve> {
    let left = if b == 1. {
        c.clone()
    } else {
        motion::split(c, b)?.0
    };
    if a == 0. {
        Ok(left)
    } else {
        Ok(motion::split(&left, a / b)?.1)
    }
}
fn line(
    a: Point<Document>,
    b: Point<Document>,
    axis: (f64, f64),
    origin: Option<SegmentId>,
    start: Option<AnchorId>,
    end: Option<AnchorId>,
) -> Span {
    Span {
        geometry: Geometry::Line(a, b, axis),
        a: 0.,
        b: 1.,
        start,
        end,
        origin,
        first: None,
        last: None,
    }
}
#[allow(clippy::too_many_arguments)]
fn trace_interval(
    span: &Span,
    a: f64,
    b: f64,
    p: Point<Document>,
    q: Point<Document>,
    tol: f64,
    depth: usize,
    out: &mut Vec<(f64, Point<Document>)>,
    budget: &mut OffsetBudget,
) -> Result<()> {
    budget.tick()?;
    let exact_line = matches!(&span.geometry, Geometry::Line(..))
        || matches!(&span.geometry,Geometry::Normal(c,_) if straight_source(c));
    let mut flat = exact_line || depth >= 3;
    if !exact_line {
        for fraction in [0.25, 0.5, 0.75] {
            if line_distance(span.at(a + (b - a) * fraction)?, p, q) > tol {
                flat = false;
            }
        }
    }
    if flat {
        budget.point()?;
        out.push((b, q));
        return Ok(());
    }
    if depth >= 18 {
        return Err(Error(
            "Offset crossing sampling cannot resolve this curve".into(),
        ));
    }
    let m = (a + b) / 2.;
    let r = span.at(m)?;
    trace_interval(span, a, m, p, r, tol, depth + 1, out, budget)?;
    trace_interval(span, m, b, r, q, tol, depth + 1, out, budget)
}
fn stations(
    span: &Span,
    tol: f64,
    budget: &mut OffsetBudget,
) -> Result<Vec<(f64, Point<Document>)>> {
    let p = span.at(0.)?;
    let q = span.at(1.)?;
    let mut points = vec![(0., p)];
    budget.point()?;
    trace_interval(span, 0., 1., p, q, tol, 0, &mut points, budget)?;
    Ok(points)
}
fn construction(
    path: &Path,
    sub: &Subpath,
    map: Affine<Local, Document>,
    amount: f64,
    tol: f64,
    dissolve: bool,
    budget: &mut OffsetBudget,
) -> Result<(Vec<Span>, usize)> {
    let mut source = vec![];
    let mut samples = vec![];
    for edge in &sub.segments {
        let curve = Curve::from_segment(path, edge, map)?;
        if !drawable(&curve) {
            continue;
        }
        let span = Span {
            geometry: Geometry::Normal(curve.clone(), amount),
            a: 0.,
            b: 1.,
            start: Some(edge.start),
            end: Some(edge.end),
            origin: Some(edge.id),
            first: None,
            last: None,
        };
        samples.push(stations(&span, tol, budget)?);
        source.push(span);
    }
    if source.is_empty() {
        return Err(Error("Offset has no nonzero tangent span".into()));
    }
    let mut bevels = 0;
    let mut inward_axes = vec![None; source.len()];
    for i in 0..source.len() {
        if i == 0 && !sub.closed {
            continue;
        }
        let previous = (i + source.len() - 1) % source.len();
        let Geometry::Normal(a, _) = &source[previous].geometry else {
            unreachable!()
        };
        let Geometry::Normal(b, _) = &source[i].geometry else {
            unreachable!()
        };
        let end = samples[previous].last().unwrap().1;
        let start = samples[i][0].1;
        let incoming = direction(a, 1.)?;
        let outgoing = direction(b, 0.)?;
        if let Some(p) = join(end, incoming, start, outgoing, amount)? {
            let before = delta(end, p);
            let after = delta(start, p);
            let inward = before.0 * incoming.0 + before.1 * incoming.1 < 0.
                && after.0 * outgoing.0 + after.1 * outgoing.1 > 0.;
            if dissolve && !sub.closed && inward && (!straight_source(a) || !straight_source(b)) {
                // Keep both true normal arms. The connector closes the local
                // corner loop; intersection refinement trims it at Q(t)=Q(s).
                // Moving only a sampled endpoint to the tangent miter can
                // overshoot its neighbor and manufacture a reversed chord.
                inward_axes[i] = Some(incoming);
                continue;
            }
            samples[previous].last_mut().unwrap().1 = p;
            samples[i][0].1 = p;
        } else {
            bevels += 1;
        }
    }
    let mut result = vec![];
    for (i, (span, points)) in source.iter().zip(&samples).enumerate() {
        let Geometry::Normal(c, _) = &span.geometry else {
            unreachable!()
        };
        if let Some(previous) = result.last() {
            let previous: &Span = previous;
            let a = previous.at(1.)?;
            let b = points[0].1;
            if distance(a, b) > 1e-12 {
                result.push(line(
                    a,
                    b,
                    inward_axes[i].unwrap_or_else(|| delta(a, b)),
                    None,
                    previous.end,
                    span.start,
                ));
            }
        }
        if matches!(c, Curve::Line(..)) || straight_source(c) {
            result.push(line(
                points[0].1,
                points.last().unwrap().1,
                direction(c, 0.)?,
                span.origin,
                span.start,
                span.end,
            ));
            continue;
        }
        let shifted_start = distance(points[0].1, span.at(0.)?) > 1e-12;
        let shifted_end = distance(points.last().unwrap().1, span.at(1.)?) > 1e-12;
        let first = usize::from(shifted_start);
        let last = points.len() - 1 - usize::from(shifted_end);
        if shifted_start {
            result.push(line(
                points[0].1,
                points[1].1,
                direction(c, points[1].0 / 2.)?,
                span.origin,
                span.start,
                None,
            ));
        }
        if first < last {
            let mut middle = span.trim(points[first].0, points[last].0);
            if shifted_start {
                middle.start = None;
            }
            if shifted_end {
                middle.end = None;
            }
            result.push(middle);
        }
        if shifted_end {
            result.push(line(
                points[last].1,
                points[last + 1].1,
                direction(c, (points[last].0 + 1.) / 2.)?,
                span.origin,
                None,
                span.end,
            ));
        }
    }
    if sub.closed {
        let last = result.last().unwrap();
        let a = last.at(1.)?;
        let b = result[0].at(0.)?;
        if distance(a, b) > 1e-12 {
            result.push(line(a, b, delta(a, b), None, last.end, source[0].start));
        }
    }
    Ok((result, bevels))
}
#[derive(Clone, Copy)]
struct TraceEdge {
    span: usize,
    a: f64,
    b: f64,
    p: Point<Document>,
    q: Point<Document>,
}
fn trace(spans: &[Span], tol: f64, budget: &mut OffsetBudget) -> Result<Vec<TraceEdge>> {
    let mut output = vec![];
    for (span, s) in spans.iter().enumerate() {
        let mut roots = vec![];
        let mut signs = vec![];
        if let Geometry::Normal(c, d) = &s.geometry {
            signs.extend([s.a, s.b]);
            cusp_roots(c, *d, s.a, s.b, tol, 0, &mut roots, &mut signs, budget)?;
            // Only a change of phase needs an internal trace landmark. A
            // stationary contact can yield several rounded zero samples; it
            // must not create a cloud of coincident candidate edges.
            signs.append(&mut roots);
            signs.sort_by(f64::total_cmp);
            let phases = signs
                .into_iter()
                .map(|t| Ok((t, multiplier(c, t, *d)?)))
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .filter(|(_, phase)| phase.abs() > 128. * f64::EPSILON)
                .collect::<Vec<_>>();
            for pair in phases.windows(2) {
                let left = pair[0].1;
                let right = pair[1].1;
                if left * right < 0. {
                    let (mut a, mut b) = (pair[0].0, pair[1].0);
                    for _ in 0..48 {
                        budget.tick()?;
                        let m = (a + b) / 2.;
                        if multiplier(c, m, *d)?.signum() == left.signum() {
                            a = m
                        } else {
                            b = m
                        }
                    }
                    roots.push((a + b) / 2.);
                }
            }
        }
        roots.sort_by(f64::total_cmp);
        roots.dedup_by(|a, b| (*a - *b).abs() <= 128. * f64::EPSILON);
        let mut cuts = vec![0.];
        cuts.extend(
            roots
                .into_iter()
                .map(|t| (t - s.a) / (s.b - s.a))
                .filter(|t| *t > 128. * f64::EPSILON && *t < 1. - 128. * f64::EPSILON),
        );
        cuts.push(1.);
        let mut points = vec![(0., s.at(0.)?)];
        budget.point()?;
        for pair in cuts.windows(2) {
            trace_interval(
                s,
                pair[0],
                pair[1],
                s.at(pair[0])?,
                s.at(pair[1])?,
                tol,
                0,
                &mut points,
                budget,
            )?;
        }
        output.extend(points.windows(2).map(|p| TraceEdge {
            span,
            a: p[0].0,
            b: p[1].0,
            p: p[0].1,
            q: p[1].1,
        }));
    }
    Ok(output)
}
struct Hit {
    first: usize,
    second: usize,
    t: f64,
    s: f64,
    point: Point<Document>,
}
fn solve(
    spans: &[Span],
    a: TraceEdge,
    b: TraceEdge,
    t: f64,
    s: f64,
    tol: f64,
    budget: &mut OffsetBudget,
) -> Result<Hit> {
    let (mut t, mut s) = (a.a + (a.b - a.a) * t, b.a + (b.b - b.a) * s);
    let ta = (
        (a.a - 2. * (a.b - a.a)).max(0.),
        (a.b + 2. * (a.b - a.a)).min(1.),
    );
    let sb = (
        (b.a - 2. * (b.b - b.a)).max(0.),
        (b.b + 2. * (b.b - b.a)).min(1.),
    );
    for _ in 0..24 {
        budget.tick()?;
        let p = spans[a.span].at(t)?;
        let q = spans[b.span].at(s)?;
        let u = spans[a.span].derivative(t)?;
        let v = spans[b.span].derivative(s)?;
        let den = cross(u, v);
        if den.abs() <= 1e-10 * u.0.hypot(u.1) * v.0.hypot(v.1) {
            return Err(Error(
                "Offset crossing is tangent/overlapping; adjust distance or tolerance".into(),
            ));
        }
        let f = delta(q, p);
        let dt = -cross(f, v) / den;
        let ds = -cross(f, u) / den;
        let rounding = 256.
            * f64::EPSILON
            * p.x
                .abs()
                .max(p.y.abs())
                .max(q.x.abs())
                .max(q.y.abs())
                .max(1.);
        if distance(p, q) <= tol / 256.
            && (dt.abs().max(ds.abs()) <= 1e-12 || distance(p, q) <= rounding)
        {
            if a.span == b.span && s - t < 1e-8 {
                return Err(Error(
                    "Offset intersection converged to an unresolved cusp".into(),
                ));
            }
            return Ok(Hit {
                first: a.span,
                second: b.span,
                t,
                s,
                point: Point::new(p.x / 2. + q.x / 2., p.y / 2. + q.y / 2.)?,
            });
        }
        t = (t + dt).clamp(ta.0, ta.1);
        s = (s + ds).clamp(sb.0, sb.1);
    }
    Err(Error(
        "Offset crossing cannot be resolved at this tolerance".into(),
    ))
}
fn first_crossing(
    spans: &[Span],
    closed: bool,
    tol: f64,
    budget: &mut OffsetBudget,
) -> Result<Option<Hit>> {
    let edges = trace(spans, tol / 16., budget)?;
    first_crossing_in_mesh(spans, &edges, closed, tol, budget)
}
fn first_crossing_in_mesh(
    spans: &[Span],
    edges: &[TraceEdge],
    closed: bool,
    tol: f64,
    budget: &mut OffsetBudget,
) -> Result<Option<Hit>> {
    for i in 0..edges.len() {
        budget.tick()?;
        for j in i + 2..edges.len() {
            if closed && i == 0 && j + 1 == edges.len() {
                continue;
            }
            let (a, b) = (edges[i], edges[j]);
            if disjoint_edges(a.p, a.q, b.p, b.q) {
                continue;
            }
            budget.tick()?;
            let u = delta(a.p, a.q);
            let v = delta(b.p, b.q);
            let w = delta(a.p, b.p);
            let den = cross(u, v);
            let scale = u.0.hypot(u.1) * v.0.hypot(v.1);
            if den.abs() <= 128. * f64::EPSILON * scale {
                intersection(a.p, a.q, b.p, b.q)?;
                continue;
            }
            let t = cross(w, v) / den;
            let s = cross(w, u) / den;
            if (0. ..=1.).contains(&t) && (0. ..=1.).contains(&s) {
                return solve(spans, a, b, t, s, tol, budget).map(Some);
            }
        }
    }
    Ok(None)
}
fn branches(spans: &[Span], hit: &Hit) -> (Vec<Span>, Vec<Span>) {
    let mut outside = spans[..hit.first].to_vec();
    if hit.t > 1e-12 {
        let mut a = spans[hit.first].trim(0., hit.t);
        a.end = None;
        a.last = Some(hit.point);
        outside.push(a);
    }
    if hit.s < 1. - 1e-12 {
        let mut b = spans[hit.second].trim(hit.s, 1.);
        b.start = None;
        b.first = Some(hit.point);
        outside.push(b);
    }
    outside.extend_from_slice(&spans[hit.second + 1..]);
    let mut inside = vec![];
    if hit.first == hit.second {
        let mut s = spans[hit.first].trim(hit.t, hit.s);
        s.start = None;
        s.end = None;
        s.first = Some(hit.point);
        s.last = Some(hit.point);
        inside.push(s);
    } else {
        if hit.t < 1. - 1e-12 {
            let mut s = spans[hit.first].trim(hit.t, 1.);
            s.start = None;
            s.first = Some(hit.point);
            inside.push(s);
        }
        inside.extend_from_slice(&spans[hit.first + 1..hit.second]);
        if hit.s > 1e-12 {
            let mut s = spans[hit.second].trim(0., hit.s);
            s.end = None;
            s.last = Some(hit.point);
            inside.push(s);
        }
    }
    (outside, inside)
}
fn all_forward(spans: &[Span], budget: &mut OffsetBudget) -> Result<bool> {
    for s in spans {
        if !s.forward(budget)? {
            return Ok(false);
        }
    }
    Ok(!spans.is_empty())
}
// The sign remains finite at a collapsed endpoint by writing v=f*w with
// linear w and Q'=(f+d*cross(w,w')/|w|^3)*w. This is only used to cut an
// inverted terminal arm; internal folds still need a resolved crossing.
fn multiplier(c: &Curve, t: f64, d: f64) -> Result<f64> {
    let Curve::Cubic(p) = c else {
        return Ok(1.);
    };
    let value = if p[0] == p[1] || p[2] == p[3] {
        let (u, v, f) = if p[0] == p[1] {
            let u = delta(p[0], p[2]);
            let v = delta(p[2], p[3]);
            ((6. * u.0, 6. * u.1), (3. * v.0, 3. * v.1), t)
        } else {
            let u = delta(p[0], p[1]);
            let v = delta(p[1], p[3]);
            ((3. * u.0, 3. * u.1), (6. * v.0, 6. * v.1), 1. - t)
        };
        let w = ((1. - t) * u.0 + t * v.0, (1. - t) * u.1 + t * v.1);
        f + d * cross(u, v) / w.0.hypot(w.1).powi(3)
    } else {
        let v = velocity(c, t);
        let a = (
            6. * ((1. - t) * (p[2].x - 2. * p[1].x + p[0].x) + t * (p[3].x - 2. * p[2].x + p[1].x)),
            6. * ((1. - t) * (p[2].y - 2. * p[1].y + p[0].y) + t * (p[3].y - 2. * p[2].y + p[1].y)),
        );
        1. + d * cross(v, a) / v.0.hypot(v.1).powi(3)
    };
    finite(&[value])?;
    Ok(value)
}
// Convex derivative bounds classify validation cells, never editable spans.
// Positive and negative normal-derivative signs are equally valid in raw mode.
fn acceleration(p: &[Point<Document>; 4], t: f64) -> (f64, f64) {
    (
        6. * ((1. - t) * (p[2].x - 2. * p[1].x + p[0].x) + t * (p[3].x - 2. * p[2].x + p[1].x)),
        6. * ((1. - t) * (p[2].y - 2. * p[1].y + p[0].y) + t * (p[3].y - 2. * p[2].y + p[1].y)),
    )
}
fn derivative_sign(c: &Curve, d: f64, start: f64, end: f64) -> i8 {
    let Curve::Cubic(p) = c else {
        return 1;
    };
    if p[0] == p[1] || p[2] == p[3] {
        let (u, v, flo, fhi) = if p[0] == p[1] {
            let u = delta(p[0], p[2]);
            let v = delta(p[2], p[3]);
            ((6. * u.0, 6. * u.1), (3. * v.0, 3. * v.1), start, end)
        } else {
            let u = delta(p[0], p[1]);
            let v = delta(p[1], p[3]);
            (
                (3. * u.0, 3. * u.1),
                (6. * v.0, 6. * v.1),
                1. - end,
                1. - start,
            )
        };
        let at = |t: f64| ((1. - t) * u.0 + t * v.0, (1. - t) * u.1 + t * v.1);
        let (a, b) = (at(start), at(end));
        if ![a.0, a.1, b.0, b.1].iter().all(|x| x.is_finite()) {
            return 0;
        }
        let lower = line_distance(
            Point::new(0., 0.).unwrap(),
            Point::new(a.0, a.1).unwrap(),
            Point::new(b.0, b.1).unwrap(),
        );
        let upper = a.0.hypot(a.1).max(b.0.hypot(b.1));
        let k = d * cross(u, v);
        if lower <= 0. {
            return 0;
        }
        let (lo, hi) = if k >= 0. {
            (flo + k / upper.powi(3), fhi + k / lower.powi(3))
        } else {
            (flo + k / lower.powi(3), fhi + k / upper.powi(3))
        };
        return if lo > 1e-10 {
            1
        } else if hi < -1e-10 {
            -1
        } else {
            0
        };
    }
    // Restrict ORIGINAL analytic velocity and acceleration. Repeated splitting
    // of position controls loses second differences near tiny cusp cells.
    let (first, last) = (velocity(c, start), velocity(c, end));
    let acc = acceleration(p, start);
    let v = [
        first,
        (
            first.0 + (end - start) * acc.0 / 2.,
            first.1 + (end - start) * acc.1 / 2.,
        ),
        last,
    ];
    let a = [acc, acceleration(p, end)];
    let axis = |axis: usize| {
        let v = v.map(|v| if axis == 0 { v.0 } else { v.1 });
        let lo = v.into_iter().fold(f64::INFINITY, f64::min);
        let hi = v.into_iter().fold(f64::NEG_INFINITY, f64::max);
        if lo > 0. {
            lo
        } else if hi < 0. {
            -hi
        } else {
            0.
        }
    };
    let lower = axis(0).hypot(axis(1));
    let upper = v.iter().map(|v| v.0.hypot(v.1)).fold(0., f64::max);
    let values = v
        .into_iter()
        .flat_map(|v| a.map(|a| d * cross(v, a)))
        .collect::<Vec<_>>();
    let lo = values.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = values.into_iter().fold(f64::NEG_INFINITY, f64::max);
    if lower > 0. && (lo >= 0. || 1. + lo / lower.powi(3) > 1e-10) {
        1
    } else if hi < 0. && 1. + hi / upper.powi(3) < -1e-10 {
        -1
    } else {
        0
    }
}
#[allow(clippy::too_many_arguments)]
fn cusp_roots(
    original: &Curve,
    d: f64,
    a: f64,
    b: f64,
    tol: f64,
    depth: usize,
    roots: &mut Vec<f64>,
    sign_samples: &mut Vec<f64>,
    budget: &mut OffsetBudget,
) -> Result<()> {
    budget.tick()?;
    if derivative_sign(original, d, a, b) != 0 {
        sign_samples.push((a + b) / 2.);
        return Ok(());
    }
    if depth >= 24 {
        let mut previous = (a, multiplier(original, a, d)?);
        let mut found = false;
        for i in 1..=8 {
            let t = a + (b - a) * i as f64 / 8.;
            let value = multiplier(original, t, d)?;
            sign_samples.push(t);
            if previous.1 * value < 0. {
                let (mut left, mut right) = (previous.0, t);
                let sign = previous.1.signum();
                for _ in 0..48 {
                    budget.tick()?;
                    let m = (left + right) / 2.;
                    if multiplier(original, m, d)?.signum() == sign {
                        left = m
                    } else {
                        right = m
                    }
                }
                roots.push((left + right) / 2.);
                found = true;
            } else if value == 0. && t > 0. && t < 1. {
                roots.push(t);
                found = true;
            }
            previous = (t, value);
        }
        if found {
            return Ok(());
        }
        let p = parallel(original, a, d)?;
        let size = (1..=8)
            .map(|i| parallel(original, a + (b - a) * i as f64 / 8., d).map(|q| distance(p, q)))
            .collect::<Result<Vec<_>>>()?
            .into_iter()
            .fold(0., f64::max);
        // An unresolved same-sign stationary contact need not create a node;
        // the independent full-trace fit still has to accept its geometry.
        if size <= tol / 1024. {
            return Ok(());
        }
        if depth >= 30 {
            return Err(Error(
                "Raw offset cusp cannot be resolved at this tolerance; loosen tolerance".into(),
            ));
        }
    }
    let m = (a + b) / 2.;
    cusp_roots(
        original,
        d,
        a,
        m,
        tol,
        depth + 1,
        roots,
        sign_samples,
        budget,
    )?;
    cusp_roots(
        original,
        d,
        m,
        b,
        tol,
        depth + 1,
        roots,
        sign_samples,
        budget,
    )
}
/// Retain the full directed trace, including every reversed branch and endpoint.
/// Only isolated cusp parameters partition the editable fit, never sample cells.
pub(super) fn raw_offset(
    path: &Path,
    sub: &Subpath,
    map: Affine<Local, Document>,
    amount: f64,
    tol: f64,
    budget: &mut OffsetBudget,
) -> Result<(Vec<Fitted>, f64, usize)> {
    let (spans, bevels) = construction(path, sub, map, amount, tol / 16., false, budget)?;
    let mut output = vec![];
    let mut deviation: f64 = 0.;
    for span in spans {
        match &span.geometry {
            Geometry::Line(..) => output.push(Fitted {
                curve: Curve::Line(span.at(0.)?, span.at(1.)?),
                start: span.start,
                end: span.end,
                origin: span.origin,
            }),
            Geometry::Normal(c, d) => {
                let mut roots = vec![];
                let mut sign_samples = vec![span.a, span.b];
                cusp_roots(
                    c,
                    *d,
                    span.a,
                    span.b,
                    tol,
                    0,
                    &mut roots,
                    &mut sign_samples,
                    budget,
                )?;
                sign_samples.sort_by(f64::total_cmp);
                for pair in sign_samples.windows(2) {
                    let left_sign = multiplier(c, pair[0], *d)?;
                    let right_sign = multiplier(c, pair[1], *d)?;
                    if left_sign * right_sign < 0. {
                        let (mut left, mut right) = (pair[0], pair[1]);
                        for _ in 0..48 {
                            budget.tick()?;
                            let m = (left + right) / 2.;
                            if multiplier(c, m, *d)?.signum() == left_sign.signum() {
                                left = m
                            } else {
                                right = m
                            }
                        }
                        roots.push((left + right) / 2.);
                    }
                }
                roots.sort_by(f64::total_cmp);
                roots.dedup_by(|a, b| (*a - *b).abs() <= 128. * f64::EPSILON);
                let mut boundaries = vec![span.a];
                boundaries.extend(roots.into_iter().filter(|t| {
                    *t > span.a + 128. * f64::EPSILON && *t < span.b - 128. * f64::EPSILON
                }));
                boundaries.push(span.b);
                let first = output.len();
                for (index, pair) in boundaries.windows(2).enumerate() {
                    let sign = multiplier(c, (pair[0] + pair[1]) / 2., *d)?.signum();
                    let sign = if sign == 0. { 1. } else { sign };
                    fit_source_direction(
                        c,
                        *d,
                        pair[0],
                        pair[1],
                        sign,
                        if index == 0 { span.start } else { None },
                        if index + 2 == boundaries.len() {
                            span.end
                        } else {
                            None
                        },
                        span.origin,
                        tol * 0.75,
                        0,
                        &mut output,
                        &mut deviation,
                        budget,
                    )?;
                }
                deviation = deviation.max(verify_sampled_source(
                    &between(c, span.a, span.b)?,
                    *d,
                    &output[first..],
                    tol,
                    budget,
                )?);
            }
        }
    }
    Ok((output, deviation, bevels))
}
fn trim_open_ends(spans: &mut Vec<Span>, tol: f64, budget: &mut OffsetBudget) -> Result<usize> {
    let mut removed = 0;
    for first in [true, false] {
        loop {
            budget.tick()?;
            let Some(span) = (if first { spans.first() } else { spans.last() }) else {
                break;
            };
            if span.forward(budget)? {
                break;
            }
            let Geometry::Normal(c, d) = &span.geometry else {
                if first {
                    spans.remove(0);
                } else {
                    spans.pop();
                }
                removed += 1;
                continue;
            };
            let at = |u: f64| multiplier(c, span.a + (span.b - span.a) * u, *d);
            let start = if first { 0. } else { 1. };
            if at(start)? >= 0. {
                break;
            }
            let mut negative = start;
            let mut positive = None;
            for i in 1..=128 {
                budget.tick()?;
                let u = if first {
                    i as f64 / 128.
                } else {
                    1. - i as f64 / 128.
                };
                if at(u)? > 0. {
                    positive = Some(u);
                    break;
                }
                negative = u;
            }
            let Some(mut positive) = positive else {
                return Err(Error(
                    "Offset terminal inversion has no resolved forward branch; reduce distance"
                        .into(),
                ));
            };
            for _ in 0..48 {
                budget.tick()?;
                let mid = (negative + positive) / 2.;
                if at(mid)? > 0. {
                    positive = mid;
                } else {
                    negative = mid;
                }
            }
            let root = (negative + positive) / 2.;
            let point = span.at(root)?;
            // Stay a bounded geometric distance inside the regular arm, then
            // restore its exact cusp endpoint. No backward connector is added.
            let mut step = if first {
                (1. - root) * 1e-4
            } else {
                -root * 1e-4
            };
            for _ in 0..24 {
                if distance(point, span.at(root + step)?) <= tol / 512. {
                    break;
                }
                step /= 2.;
            }
            if distance(point, span.at(root + step)?) > tol / 512. {
                return Err(Error(
                    "Offset terminal cusp cannot be resolved at this tolerance".into(),
                ));
            }
            let mut retained = if first {
                span.trim(root + step, 1.)
            } else {
                span.trim(0., root + step)
            };
            if first {
                retained.start = None;
                retained.first = Some(point);
            } else {
                retained.end = None;
                retained.last = Some(point);
            }
            if first {
                spans[0] = retained;
            } else {
                *spans.last_mut().unwrap() = retained;
            }
            removed += 1;
            break;
        }
    }
    Ok(removed)
}
fn move_endpoint(curve: &mut Curve, first: bool, point: Point<Document>) -> Result<f64> {
    let old = curve.at(if first { 0. } else { 1. })?;
    let v = delta(old, point);
    match curve {
        Curve::Line(a, b) => {
            if first {
                *a = point
            } else {
                *b = point
            }
        }
        Curve::Cubic(p) => {
            let (end, handle) = if first { (0, 1) } else { (3, 2) };
            p[end] = point;
            p[handle] = Point::new(p[handle].x + v.0, p[handle].y + v.1)?;
        }
        _ => return Err(Error("Unexpected offset fit".into())),
    }
    Ok(v.0.hypot(v.1))
}
fn fit(spans: &[Span], tol: f64, budget: &mut OffsetBudget) -> Result<(Vec<Fitted>, f64)> {
    let mut output = vec![];
    let mut deviation: f64 = 0.;
    for span in spans {
        let first = output.len();
        match &span.geometry {
            Geometry::Line(a, b, _) => output.push(Fitted {
                curve: Curve::Line(
                    Curve::Line(*a, *b).at(span.a)?,
                    Curve::Line(*a, *b).at(span.b)?,
                ),
                start: span.start,
                end: span.end,
                origin: span.origin,
            }),
            Geometry::Normal(c, d) => {
                let piece = between(c, span.a, span.b)?;
                let a = velocity(&piece, 0.);
                let b = velocity(&piece, 1.);
                if a.0.hypot(a.1) > 0. && b.0.hypot(b.1) > 0. {
                    fit_source(
                        c,
                        *d,
                        span.a,
                        span.b,
                        span.start,
                        span.end,
                        span.origin,
                        tol * 0.75,
                        0,
                        &mut output,
                        &mut deviation,
                        budget,
                    )?;
                } else {
                    let samples = stations(span, tol / 16., budget)?
                        .into_iter()
                        .map(|(_, point)| Sample {
                            point,
                            anchor: None,
                            edge: span.origin,
                            corner: false,
                        })
                        .collect::<Vec<_>>();
                    fit_chain(&samples, tol * 0.5, &mut output, &mut deviation, budget)?;
                    output[first].start = span.start;
                    output.last_mut().unwrap().end = span.end;
                    deviation = deviation.max(verify_sampled_source(
                        &piece,
                        *d,
                        &output[first..],
                        tol * 0.75,
                        budget,
                    )?);
                }
            }
        }
        if let Some(p) = span.first {
            deviation += move_endpoint(&mut output[first].curve, true, p)?;
        }
        if let Some(p) = span.last {
            deviation += move_endpoint(&mut output.last_mut().unwrap().curve, false, p)?;
        }
    }
    if deviation > tol {
        return Err(Error(
            "Resolved offset intersections exceed the fitting tolerance".into(),
        ));
    }
    Ok((output, deviation))
}
// Leaf cycles may share the exact corner created by their parent split. Any
// other contact/crossing remains unresolved and must not disappear in filtering.
#[cfg(test)]
fn independent_cycles(
    cycles: &[Vec<Span>],
    tol: f64,
    budget: &mut OffsetBudget,
) -> Result<Vec<f64>> {
    let meshes = cycles
        .iter()
        .map(|cycle| trace(cycle, tol / 16., budget))
        .collect::<Result<Vec<_>>>()?;
    let (areas, contacts) = collect_cycle_contacts(cycles, &meshes, tol, budget)?;
    if !contacts.is_empty() {
        return Err(Error("Sibling cycles need arrangement routing".into()));
    }
    Ok(areas)
}
struct Contact {
    first_cycle: usize,
    second_cycle: usize,
    first_span: usize,
    second_span: usize,
    t: f64,
    s: f64,
    point: Point<Document>,
}
fn collect_cycle_contacts(
    cycles: &[Vec<Span>],
    meshes: &[Vec<TraceEdge>],
    tol: f64,
    budget: &mut OffsetBudget,
) -> Result<(Vec<f64>, Vec<Contact>)> {
    let areas = meshes
        .iter()
        .map(|mesh| {
            let points = mesh.iter().map(|edge| edge.p).collect::<Vec<_>>();
            if points.len() < 3 { 0. } else { area(&points) }
        })
        .collect::<Vec<_>>();
    finite(&areas)?;
    let mut contacts = vec![];
    for i in 0..cycles.len() {
        for j in i + 1..cycles.len() {
            let mut joined = None;
            let mut checked = Vec::<(usize, usize, f64, f64)>::new();

            for a in &meshes[i] {
                for b in &meshes[j] {
                    if disjoint_edges(a.p, a.q, b.p, b.q) {
                        continue;
                    }
                    budget.tick()?;
                    let ac = &cycles[i][a.span];
                    let bc = &cycles[j][b.span];
                    let corners = |span: &Span, edge: &TraceEdge| {
                        [
                            if edge.a == 0. { span.first } else { None },
                            if edge.b == 1. { span.last } else { None },
                        ]
                    };
                    if let Some(p) = corners(ac, a)
                        .into_iter()
                        .flatten()
                        .find(|p| corners(bc, b).into_iter().flatten().any(|q| *p == q))
                    {
                        let u = delta(p, if a.p == p { a.q } else { a.p });
                        let v = delta(p, if b.p == p { b.q } else { b.p });
                        let scale = u.0.hypot(u.1) * v.0.hypot(v.1);
                        if cross(u, v).abs() <= 256. * f64::EPSILON * scale
                            && u.0 * v.0 + u.1 * v.1 > 0.
                        {
                            return Err(Error(
                                "Dissolved cycles overlap beyond a shared intersection corner"
                                    .into(),
                            ));
                        }
                        continue;
                    }
                    if intersection(a.p, a.q, b.p, b.q)?.is_some() {
                        let u = delta(a.p, a.q);
                        let v = delta(b.p, b.q);
                        let w = delta(a.p, b.p);
                        let den = cross(u, v);
                        if den == 0. {
                            return Err(Error(
                                "Dissolved cycles have an unresolved tangent contact".into(),
                            ));
                        }
                        let spans = joined.get_or_insert_with(|| {
                            let mut spans = cycles[i].clone();
                            spans.extend_from_slice(&cycles[j]);
                            spans
                        });
                        let mut be = *b;
                        be.span += cycles[i].len();
                        let hit = solve(
                            spans,
                            *a,
                            be,
                            cross(w, v) / den,
                            cross(w, u) / den,
                            tol,
                            budget,
                        )?;
                        if checked.iter().any(|&(x, y, t, s)| {
                            x == a.span
                                && y == b.span
                                && (hit.t - t).abs() < 1e-10
                                && (hit.s - s).abs() < 1e-10
                        }) {
                            continue;
                        }
                        checked.push((a.span, b.span, hit.t, hit.s));
                        contacts.push(Contact {
                            first_cycle: i,
                            second_cycle: j,
                            first_span: a.span,
                            second_span: b.span,
                            t: hit.t,
                            s: hit.s,
                            point: hit.point,
                        });
                    }
                }
            }
        }
    }

    Ok((areas, contacts))
}
fn cycle_order(cycle: &[Span], sub: &Subpath) -> (usize, f64) {
    cycle
        .iter()
        .filter_map(|span| {
            span.origin
                .and_then(|id| sub.segments.iter().position(|e| e.id == id))
                .map(|index| (index, span.a))
        })
        .min_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)))
        .unwrap_or((usize::MAX, 0.))
}
fn inverted_interval(
    c: &Curve,
    d: f64,
    a: f64,
    b: f64,
    depth: usize,
    budget: &mut OffsetBudget,
) -> Result<bool> {
    budget.tick()?;
    match derivative_sign(c, d, a, b) {
        -1 => Ok(true),
        1 => Ok(false),
        _ => {
            if depth >= 18 || multiplier(c, (a + b) / 2., d)? >= 0. {
                return Ok(false);
            }
            let m = (a + b) / 2.;
            Ok(inverted_interval(c, d, a, m, depth + 1, budget)?
                && inverted_interval(c, d, m, b, depth + 1, budget)?)
        }
    }
}
fn all_inverted(cycle: &[Span], budget: &mut OffsetBudget) -> Result<bool> {
    for span in cycle {
        let inverted = match &span.geometry {
            Geometry::Normal(c, d) => inverted_interval(c, *d, span.a, span.b, 0, budget)?,
            Geometry::Line(_, _, axis) => {
                let v = delta(span.at(0.)?, span.at(1.)?);
                axis.0 * v.0 + axis.1 * v.1 < 0.
            }
        };
        if !inverted {
            return Ok(false);
        }
    }
    Ok(!cycle.is_empty())
}
#[allow(clippy::too_many_arguments)]
pub(super) fn dissolved_offset(
    path: &Path,
    sub: &Subpath,
    map: Affine<Local, Document>,
    amount: f64,
    tol: f64,
    orientation: f64,
    budget: &mut OffsetBudget,
) -> Result<(Vec<Boundary>, f64, usize, usize)> {
    let (mut spans, bevels) = construction(path, sub, map, amount, tol / 16., true, budget)?;
    let mut removed = 0;
    if !sub.closed {
        while let Some(hit) = first_crossing(&spans, false, tol, budget)? {
            spans = branches(&spans, &hit).0;
            removed += 1;
            if removed > MAX_POINTS || spans.is_empty() {
                return Err(Error(
                    "Dissolving crossings would collapse the contour".into(),
                ));
            }
        }
        removed += trim_open_ends(&mut spans, tol, budget)?;
        if !all_forward(&spans, budget)? {
            return Err(Error("Offset has an unresolved inverted/cusp branch without a solvable crossing; reduce distance".into()));
        }
        let (curves, error) = fit(&spans, tol, budget)?;
        return Ok((
            vec![Boundary {
                curves,
                polarity: 1,
            }],
            error,
            removed,
            bevels,
        ));
    }
    let mut pending = vec![spans];
    let mut cycles = vec![];
    let mut meshes = vec![];
    while let Some(spans) = pending.pop() {
        budget.tick()?;
        let mesh = trace(&spans, tol / 16., budget)?;
        if let Some(hit) = first_crossing_in_mesh(&spans, &mesh, true, tol, budget)? {
            let (outside, inside) = branches(&spans, &hit);
            if outside.is_empty() || inside.is_empty() {
                return Err(Error(
                    "Offset crossing has a degenerate material cycle".into(),
                ));
            }
            pending.push(inside);
            pending.push(outside);
            removed += 1;
            if removed > MAX_POINTS {
                return Err(Error("Offset cycle limit reached; loosen tolerance".into()));
            }
        } else {
            cycles.push(spans);
            meshes.push(mesh);
        }
    }
    // A composite net area is never used to discard a branch. Resolve both
    // children first, then classify every simple leaf against its parent.
    let mut candidates = vec![];
    let mut candidate_meshes = vec![];
    let mut forward = vec![];
    for (cycle, mesh) in cycles.into_iter().zip(meshes) {
        let valid = all_forward(&cycle, budget)?;
        // Local direction proves this entire SIMPLE leaf unusable; unlike a
        // net-negative composite it cannot hide a forward material cycle.
        if !valid && all_inverted(&cycle, budget)? {
            continue;
        }
        candidates.push(cycle);
        candidate_meshes.push(mesh);
        forward.push(valid);
    }
    let cycles = candidates;
    let meshes = candidate_meshes;
    let (areas, contacts) = collect_cycle_contacts(&cycles, &meshes, tol, budget)?;
    let needs_routing = !contacts.is_empty()
        || areas.iter().zip(&forward).any(|(area, valid)| {
            (*area * orientation < 0. && *valid) || (*area * orientation > 0. && !*valid)
        });
    let mut retained = if !needs_routing {
        let mut retained = vec![];
        for ((cycle, area), valid) in cycles.into_iter().zip(areas).zip(forward) {
            if area * orientation <= 0. {
                continue;
            }
            if !valid {
                return Err(Error("A parent-oriented offset cycle retains an unresolved inverted/cusp branch; no material regions were discarded".into()));
            }
            retained.push((cycle, 1));
        }
        retained
    } else {
        let routed = arrangement::route(&cycles, &meshes, &contacts, tol, orientation, budget)?;
        let mut retained = vec![];
        for (cycle, polarity) in routed {
            if !all_forward(&cycle, budget)? {
                if all_inverted(&cycle, budget)? {
                    continue;
                }
                return Err(Error("A routed offset boundary has an unresolved inverted/cusp branch; no material regions were discarded".into()));
            }
            retained.push((cycle, polarity));
        }
        retained
    };
    if retained.is_empty() {
        return Err(Error(
            "Dissolving crossings would collapse/reverse the contour".into(),
        ));
    }
    retained.sort_by(|a, b| {
        let a = cycle_order(&a.0, sub);
        let b = cycle_order(&b.0, sub);
        a.0.cmp(&b.0).then_with(|| a.1.total_cmp(&b.1))
    });
    let mut output = vec![];
    let mut deviation: f64 = 0.;
    for (cycle, polarity) in retained {
        let (curves, error) = fit(&cycle, tol, budget)?;
        deviation = deviation.max(error);
        output.push(Boundary { curves, polarity });
    }
    Ok((output, deviation, removed, bevels))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sibling_cycles_allow_only_endpoint_contact_at_a_resolved_corner() {
        let p = Point::new(0., 0.).unwrap();
        let triangle = |x: f64, y: f64| {
            let points = [p, Point::new(x, 0.).unwrap(), Point::new(0., y).unwrap()];
            let mut spans = (0..3)
                .map(|i| {
                    line(
                        points[i],
                        points[(i + 1) % 3],
                        delta(points[i], points[(i + 1) % 3]),
                        None,
                        None,
                        None,
                    )
                })
                .collect::<Vec<_>>();
            spans[0].first = Some(p);
            spans[2].last = Some(p);
            spans
        };
        assert!(
            independent_cycles(
                &[triangle(10., 10.), triangle(5., -10.)],
                0.25,
                &mut OffsetBudget::default()
            )
            .is_err()
        );
        assert!(
            independent_cycles(
                &[triangle(10., 10.), triangle(-5., -10.)],
                0.25,
                &mut OffsetBudget::default()
            )
            .is_ok()
        );
    }
    #[test]
    fn exact_line_vertex_correction_is_charged_to_the_fitting_budget() {
        let mut span = line(
            Point::new(0., 0.).unwrap(),
            Point::new(10., 0.).unwrap(),
            (1., 0.),
            None,
            None,
            None,
        );
        span.first = Some(Point::new(0., 0.2).unwrap());
        assert!(fit(&[span.clone()], 0.1, &mut OffsetBudget::default()).is_err());
        let (_, error) = fit(&[span], 1., &mut OffsetBudget::default()).unwrap();
        assert!((error - 0.2).abs() < 1e-12);
    }
}
