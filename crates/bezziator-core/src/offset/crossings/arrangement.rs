// SPDX-License-Identifier: GPL-3.0-or-later
//! Bounded per-parent routing for transverse intersections between simple leaves.
//! Reuses their source-parameter meshes; no document-wide Boolean operations.
use super::*;

struct Vertices {
    parent: Vec<usize>,
    points: Vec<Point<Document>>,
}
impl Vertices {
    fn add(&mut self, p: Point<Document>) -> usize {
        let i = self.parent.len();
        self.parent.push(i);
        self.points.push(p);
        i
    }
    fn root(&mut self, i: usize) -> usize {
        if self.parent[i] != i {
            self.parent[i] = self.root(self.parent[i]);
        }
        self.parent[i]
    }
    fn join(&mut self, a: usize, b: usize, tol: f64) -> Result<()> {
        let a = self.root(a);
        let b = self.root(b);
        if distance(self.points[a], self.points[b]) > tol / 64. {
            return Err(Error(
                "Offset intersection vertices cannot be reconciled at this tolerance".into(),
            ));
        }
        if a != b {
            self.parent[a.max(b)] = a.min(b);
        }
        Ok(())
    }
}
struct Edge {
    span: Span,
    from: usize,
    to: usize,
    points: Vec<Point<Document>>,
}
fn from(edges: &[Edge], h: usize) -> usize {
    if h.is_multiple_of(2) {
        edges[h / 2].from
    } else {
        edges[h / 2].to
    }
}
fn to(edges: &[Edge], h: usize) -> usize {
    from(edges, h ^ 1)
}
fn ray(span: &Span, end: bool) -> Result<(f64, f64)> {
    let t = if end { 1. } else { 0. };
    let sign = if end { -1. } else { 1. };
    let mut v = span.derivative(t)?;
    let scale = distance(span.at(0.)?, span.at(1.)?).max(1.);
    if v.0.hypot(v.1) <= 256. * f64::EPSILON * scale {
        let p = span.at(t)?;
        let q = span.at(if end { 1. - 1e-6 } else { 1e-6 })?;
        v = delta(p, q);
    } else {
        v = (sign * v.0, sign * v.1);
    }
    motion::unit(v.0, v.1)?
        .ok_or_else(|| Error("Offset routing has an undefined one-sided tangent".into()))
}
fn points(edges: &[Edge], walk: &[usize]) -> Vec<Point<Document>> {
    let mut out = vec![];
    for &h in walk {
        if h.is_multiple_of(2) {
            out.extend(edges[h / 2].points.iter().copied());
        } else {
            out.extend(edges[h / 2].points.iter().rev().copied());
        }
    }
    out
}
fn winding(mesh: &[TraceEdge], p: Point<Document>, budget: &mut OffsetBudget) -> Result<i32> {
    let mut w = 0;
    for e in mesh {
        budget.tick()?;
        let side = cross(delta(e.p, e.q), delta(e.p, p));
        if e.p.y <= p.y && e.q.y > p.y && side > 0. {
            w += 1;
        }
        if e.p.y > p.y && e.q.y <= p.y && side < 0. {
            w -= 1;
        }
    }
    Ok(w)
}
fn continues(a: &Span, b: &Span) -> bool {
    if a.origin != b.origin
        || a.end.is_some()
        || b.start.is_some()
        || (a.b - b.a).abs() > 128. * f64::EPSILON
    {
        return false;
    }
    match (&a.geometry, &b.geometry) {
        (Geometry::Normal(_, d), Geometry::Normal(_, e)) => a.origin.is_some() && d == e,
        (Geometry::Line(p, q, u), Geometry::Line(r, s, v)) => p == r && q == s && u == v,
        _ => false,
    }
}
fn coalesce(spans: Vec<Span>) -> Vec<Span> {
    let mut result = Vec::<Span>::new();
    for span in spans {
        if let Some(last) = result.last_mut()
            && continues(last, &span)
        {
            last.b = span.b;
            last.end = span.end;
            last.last = span.last;
        } else {
            result.push(span);
        }
    }
    while result.len() > 1 && continues(result.last().unwrap(), &result[0]) {
        let mut last = result.pop().unwrap();
        let first = result.remove(0);
        last.b = first.b;
        last.end = first.end;
        last.last = first.last;
        result.insert(0, last);
    }
    result
}
pub(super) fn route(
    cycles: &[Vec<Span>],
    meshes: &[Vec<TraceEdge>],
    contacts: &[Contact],
    tol: f64,
    orientation: f64,
    budget: &mut OffsetBudget,
) -> Result<Vec<(Vec<Span>, i8)>> {
    let mut vertices = Vertices {
        parent: vec![],
        points: vec![],
    };
    let mut starts = vec![];
    let mut known = std::collections::BTreeMap::new();
    for cycle in cycles {
        let mut nodes = vec![];
        for i in 0..cycle.len() {
            budget.tick()?;
            let p = cycle[i].at(0.)?;
            let q = cycle[(i + cycle.len() - 1) % cycle.len()].at(1.)?;
            if distance(p, q) > tol / 64. {
                return Err(Error(
                    "Offset routing has a disconnected source interval".into(),
                ));
            }
            let v = vertices.add(Point::new(p.x / 2. + q.x / 2., p.y / 2. + q.y / 2.)?);
            if let Some(corner) = cycle[i]
                .first
                .or(cycle[(i + cycle.len() - 1) % cycle.len()].last)
            {
                let bits = |x: f64| if x == 0. { 0 } else { x.to_bits() };
                let key = (bits(corner.x), bits(corner.y));
                if let Some(&old) = known.get(&key) {
                    vertices.join(v, old, tol)?;
                } else {
                    known.insert(key, v);
                }
            }
            nodes.push(v);
        }
        starts.push(nodes);
    }
    let mut cuts = cycles
        .iter()
        .enumerate()
        .map(|(c, cycle)| {
            (0..cycle.len())
                .map(|s| vec![(0., starts[c][s]), (1., starts[c][(s + 1) % cycle.len()])])
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    for contact in contacts {
        budget.tick()?;
        let node = vertices.add(contact.point);
        for (c, s, t) in [
            (contact.first_cycle, contact.first_span, contact.t),
            (contact.second_cycle, contact.second_span, contact.s),
        ] {
            if t <= 1e-12 {
                vertices.join(node, starts[c][s], tol)?;
            } else if t >= 1. - 1e-12 {
                vertices.join(node, starts[c][(s + 1) % cycles[c].len()], tol)?;
            } else {
                cuts[c][s].push((t, node));
            }
        }
    }
    let mut edges = vec![];
    for (c, cycle) in cycles.iter().enumerate() {
        for (s, span) in cycle.iter().enumerate() {
            let cuts = &mut cuts[c][s];
            cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut unique = Vec::<(f64, usize)>::new();
            for &(t, node) in cuts.iter() {
                let node = vertices.root(node);
                if let Some(&(old, old_node)) = unique.last()
                    && (t - old).abs() <= 2e-12
                {
                    vertices.join(old_node, node, tol)?;
                    continue;
                }
                unique.push((t, node));
            }
            for pair in unique.windows(2) {
                budget.tick()?;
                let (a, b) = (pair[0].0, pair[1].0);
                let (from, to) = (vertices.root(pair[0].1), vertices.root(pair[1].1));
                let mut part = span.trim(a, b);
                part.first = Some(vertices.points[from]);
                part.last = Some(vertices.points[to]);
                let mut points = vec![vertices.points[from]];
                points.extend(
                    meshes[c]
                        .iter()
                        .filter(|e| e.span == s && e.b > a && e.b < b)
                        .map(|e| e.q),
                );
                points.push(vertices.points[to]);
                edges.push(Edge {
                    span: part,
                    from,
                    to,
                    points,
                });
            }
        }
    }
    if edges.is_empty() || edges.len() > MAX_POINTS {
        return Err(Error("Offset routing edge limit/collapse".into()));
    }
    // Contacts may have joined vertices after an earlier edge was appended.
    for edge in &mut edges {
        edge.from = vertices.root(edge.from);
        edge.to = vertices.root(edge.to);
        edge.span.first = Some(vertices.points[edge.from]);
        edge.span.last = Some(vertices.points[edge.to]);
        edge.points[0] = vertices.points[edge.from];
        *edge.points.last_mut().unwrap() = vertices.points[edge.to];
    }
    let mut outgoing = vec![vec![]; vertices.points.len()];
    let mut angles = vec![0.; edges.len() * 2];
    for (index, edge) in edges.iter().enumerate() {
        for end in [false, true] {
            let h = 2 * index + usize::from(end);
            let v = ray(&edge.span, end)?;
            angles[h] = v.1.atan2(v.0);
            outgoing[from(&edges, h)].push(h);
        }
    }
    for list in &mut outgoing {
        list.sort_by(|a, b| angles[*a].total_cmp(&angles[*b]));
        let separated = |order: &[usize], values: &[f64]| {
            (0..order.len()).all(|i| {
                order.len() < 2
                    || (values[order[(i + 1) % order.len()]] - values[order[i]])
                        .rem_euclid(std::f64::consts::TAU)
                        > 1e-10
            })
        };
        if separated(list, &angles) {
            continue;
        }
        let canonical = |mut order: Vec<usize>| {
            if !order.is_empty() {
                let index = order.iter().enumerate().min_by_key(|(_, h)| **h).unwrap().0;
                order.rotate_left(index);
            }
            order
        };
        let mut accepted = false;
        for iteration in 0..16 {
            budget.tick()?;
            let step = 1e-3 * 0.5_f64.powi(iteration);
            let mut orders = vec![];
            let mut samples = vec![];
            for step in [step, step / 2.] {
                let mut values = angles.clone();
                for &h in list.iter() {
                    let edge = &edges[h / 2];
                    let p = vertices.points[from(&edges, h)];
                    let q = edge
                        .span
                        .at(if h.is_multiple_of(2) { step } else { 1. - step })?;
                    let v = delta(p, q);
                    if v.0.hypot(v.1) <= 256. * f64::EPSILON * p.x.abs().max(p.y.abs()).max(1.) {
                        continue;
                    }
                    values[h] = v.1.atan2(v.0);
                }
                let mut order = list.clone();
                order.sort_by(|a, b| values[*a].total_cmp(&values[*b]));
                if !separated(&order, &values) {
                    orders.clear();
                    break;
                }
                orders.push(order);
                samples.push(values);
            }
            if orders.len() == 2 && canonical(orders[0].clone()) == canonical(orders[1].clone()) {
                *list = orders.pop().unwrap();
                angles = samples.pop().unwrap();
                accepted = true;
                break;
            }
        }
        if !accepted {
            return Err(Error(
                "Offset routing has ambiguous one-sided tangent/overlap ordering".into(),
            ));
        }
    }
    let mut component = vec![usize::MAX; outgoing.len()];
    let mut representatives = vec![];
    for v in 0..outgoing.len() {
        if outgoing[v].is_empty() || component[v] != usize::MAX {
            continue;
        }
        let id = representatives.len();
        representatives.push(v);
        component[v] = id;
        let mut stack = vec![v];
        while let Some(a) = stack.pop() {
            for &h in &outgoing[a] {
                let b = to(&edges, h);
                if component[b] == usize::MAX {
                    component[b] = id;
                    stack.push(b);
                }
            }
        }
    }
    let next = |h: usize, right: bool| -> Result<usize> {
        let list = &outgoing[to(&edges, h)];
        let position = list
            .iter()
            .position(|x| *x == h ^ 1)
            .ok_or_else(|| Error("Broken offset half-edge twin".into()))?;
        Ok(list[if right {
            (position + 1) % list.len()
        } else {
            (position + list.len() - 1) % list.len()
        }])
    };
    let mut face = vec![usize::MAX; edges.len() * 2];
    let mut faces = vec![];
    let mut areas = vec![];
    let mut face_component = vec![];
    for start in 0..face.len() {
        if face[start] != usize::MAX {
            continue;
        }
        let id = faces.len();
        let mut walk = vec![];
        let mut h = start;
        loop {
            budget.tick()?;
            if face[h] != usize::MAX {
                if h == start {
                    break;
                }
                return Err(Error("Offset face routing is not a closed cycle".into()));
            }
            face[h] = id;
            walk.push(h);
            h = next(h, false)?;
        }
        let p = points(&edges, &walk);
        let area = if p.len() < 3 { 0. } else { area(&p) };
        finite(&[area])?;
        areas.push(area);
        face_component.push(component[from(&edges, start)]);
        faces.push(walk);
    }
    let mut adjacent = vec![vec![]; faces.len()];
    for e in 0..edges.len() {
        let (left, right) = (face[2 * e], face[2 * e + 1]);
        if left == right {
            return Err(Error(
                "Offset routing has a non-separating/overlapping edge".into(),
            ));
        }
        adjacent[right].push((left, 1));
        adjacent[left].push((right, -1));
    }
    let cycle_component = starts
        .iter()
        .map(|s| {
            let v = vertices.root(s[0]);
            component[v]
        })
        .collect::<Vec<_>>();
    let mut wind = vec![None; faces.len()];
    for (id, &vertex) in representatives.iter().enumerate() {
        let exterior = (0..faces.len())
            .filter(|i| face_component[*i] == id)
            .min_by(|a, b| areas[*a].total_cmp(&areas[*b]))
            .ok_or_else(|| Error("Offset routing has no exterior face".into()))?;
        let mut background = 0;
        for (c, mesh) in meshes.iter().enumerate() {
            if cycle_component[c] != id {
                background += winding(mesh, vertices.points[vertex], budget)?;
            }
        }
        wind[exterior] = Some(background);
        let mut stack = vec![exterior];
        while let Some(a) = stack.pop() {
            let w = wind[a].unwrap();
            for &(b, delta) in &adjacent[a] {
                budget.tick()?;
                let expected = w + delta;
                if let Some(old) = wind[b] {
                    if old != expected {
                        return Err(Error("Offset face winding is inconsistent".into()));
                    }
                } else {
                    wind[b] = Some(expected);
                    stack.push(b);
                }
            }
        }
    }
    let selected = wind
        .into_iter()
        .map(|w| w.is_some_and(|w| w as f64 * orientation > 0.))
        .collect::<Vec<_>>();
    let mut boundary = vec![false; edges.len() * 2];
    for e in 0..edges.len() {
        let (left, right) = (selected[face[2 * e]], selected[face[2 * e + 1]]);
        if left != right {
            let h = 2 * e + usize::from(!left);
            let h = if orientation > 0. { h } else { h ^ 1 };
            if !h.is_multiple_of(2) {
                return Err(Error(
                    "Offset winding would reverse an original source fragment".into(),
                ));
            }
            boundary[h] = true;
        }
    }
    let mut visited = vec![false; boundary.len()];
    let mut result = vec![];
    for start in 0..boundary.len() {
        if !boundary[start] || visited[start] {
            continue;
        }
        let mut h = start;
        let mut walk = vec![];
        loop {
            budget.tick()?;
            if visited[h] {
                if h == start {
                    break;
                }
                return Err(Error(
                    "Offset boundary routing overlaps another cycle".into(),
                ));
            }
            visited[h] = true;
            walk.push(h);
            let list = &outgoing[to(&edges, h)];
            let position = list.iter().position(|x| *x == h ^ 1).unwrap();
            let mut found = None;
            for step in 1..=list.len() {
                let index = if orientation > 0. {
                    (position + list.len() - step) % list.len()
                } else {
                    (position + step) % list.len()
                };
                if boundary[list[index]] {
                    found = Some(list[index]);
                    break;
                }
            }
            h = found.ok_or_else(|| Error("Offset material boundary has an open end".into()))?;
        }
        let p = points(&edges, &walk);
        let area = area(&p);
        if area.abs() < 1e-12 {
            return Err(Error("Offset material boundary has zero area".into()));
        }
        let polarity = if area * orientation > 0. { 1 } else { -1 };
        result.push((
            coalesce(
                walk.into_iter()
                    .map(|h| edges[h / 2].span.clone())
                    .collect(),
            ),
            polarity,
        ));
    }
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn disconnected_nested_faces_keep_hole_polarity_for_both_parent_directions() {
        for orientation in [1., -1.] {
            let rectangle = |a: f64, b: f64, sign: f64| {
                let mut p = [
                    Point::new(a, a).unwrap(),
                    Point::new(b, a).unwrap(),
                    Point::new(b, b).unwrap(),
                    Point::new(a, b).unwrap(),
                ];
                if sign < 0. {
                    p.reverse();
                }
                (0..4)
                    .map(|i| {
                        line(
                            p[i],
                            p[(i + 1) % 4],
                            delta(p[i], p[(i + 1) % 4]),
                            None,
                            None,
                            None,
                        )
                    })
                    .collect::<Vec<_>>()
            };
            let cycles = vec![
                rectangle(0., 10., orientation),
                rectangle(3., 7., -orientation),
            ];
            let mut budget = OffsetBudget::default();
            let meshes = cycles
                .iter()
                .map(|cycle| trace(cycle, 0.01, &mut budget).unwrap())
                .collect::<Vec<_>>();
            let boundaries = route(&cycles, &meshes, &[], 0.25, orientation, &mut budget).unwrap();
            assert_eq!(boundaries.len(), 2);
            assert!(boundaries.iter().any(|(_, p)| *p == 1));
            assert!(boundaries.iter().any(|(_, p)| *p == -1));
            assert!(
                boundaries
                    .iter()
                    .all(|(cycle, _)| all_forward(cycle, &mut budget).unwrap())
            );
        }
    }
    #[test]
    fn straight_through_contact_fragments_merge_but_authored_nodes_remain() {
        let mut source = line(
            Point::new(0., 0.).unwrap(),
            Point::new(10., 0.).unwrap(),
            (1., 0.),
            Some(SegmentId(10)),
            Some(AnchorId(1)),
            Some(AnchorId(2)),
        );
        let left = source.trim(0., 0.5);
        let right = source.trim(0.5, 1.);
        let merged = coalesce(vec![left.clone(), right.clone()]);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].start, source.start);
        assert_eq!(merged[0].end, source.end);
        source = left;
        source.end = Some(AnchorId(3));
        let mut right = right;
        right.start = Some(AnchorId(3));
        assert_eq!(coalesce(vec![source, right]).len(), 2);
    }
}
