// SPDX-License-Identifier: GPL-3.0-or-later
//! Frozen per-anchor projection and once-per-span slide fitting, using the normal transaction.
use super::*;
use crate::editing::AnchorMoveConstraint;
use bezziator_core::{anchor_motion as math, curves::Curve};
#[derive(Default)]
pub(super) struct Readout {
    pub delta: (f64, f64),
    pub estimate: f64,
    pub notice: Option<&'static str>,
}
pub(super) fn eligible(doc: &SvgDocument, selection: &Selection, edit: bool) -> Result<()> {
    if !edit || selection.selected.is_empty() {
        return Err(Error("Select only nodes in Edit Mode".into()));
    }
    for r in &selection.selected {
        let Ref::Anchor(id, a) = *r else {
            return Err(Error("Node motion needs a node-only selection".into()));
        };
        if !selection.edit_scope.contains(&id) {
            return Err(Error("Node motion target is outside Edit scope".into()));
        }
        doc.check_editable(id, true)?;
        let o = doc.object(id)?;
        o.local_to_document.inverse()?;
        if o.path.as_ref().unwrap().anchor(a).is_none() {
            return Err(Error("Stale node motion target".into()));
        }
    }
    Ok(())
}
fn curves(path: &Path, sub: &Subpath, map: Affine<Local, Document>) -> Result<Vec<Curve>> {
    sub.segments
        .iter()
        .map(|s| Curve::from_segment(path, s, map))
        .collect()
}
fn basis(cs: &[Curve], index: usize, closed: bool) -> Result<(Option<(f64, f64)>, bool)> {
    let incoming = if index > 0 {
        cs.get(index - 1)
    } else if closed {
        cs.last()
    } else {
        None
    };
    math::node_tangent(incoming, cs.get(index))
}
fn close(a: Point<Document>, b: Point<Document>, scale: f64) -> bool {
    scale.is_finite() && (a.x - b.x).abs().max((a.y - b.y).abs()) <= 256. * f64::EPSILON * scale
}
struct Chain {
    curves: Vec<Curve>,
    prefix: Vec<f64>,
    closed: bool,
    tolerance: f64,
}
impl Chain {
    fn new(curves: Vec<Curve>, closed: bool, tolerance: f64, work: &mut usize) -> Result<Self> {
        let mut prefix = vec![0.];
        for c in &curves {
            let length = math::length(c, tolerance / 32., work)?;
            let next = prefix.last().unwrap() + length;
            finite(&[next])?;
            prefix.push(next);
        }
        Ok(Self {
            curves,
            prefix,
            closed,
            tolerance,
        })
    }
    fn total(&self) -> f64 {
        *self.prefix.last().unwrap()
    }
    fn point(&self, station: f64, work: &mut usize) -> Result<Point<Document>> {
        let total = self.total();
        let mut s = station;
        if self.closed && total > 0. {
            s = s.rem_euclid(total)
        }
        if s < 0. {
            let p = self.curves[0].at(0.)?;
            let u = math::endpoint_direction(&self.curves[0], false)?
                .ok_or_else(|| Error("Endpoint extension has no tangent".into()))?;
            return Point::new(p.x + u.0 * s, p.y + u.1 * s);
        }
        if s > total {
            let c = self.curves.last().unwrap();
            let p = c.at(1.)?;
            let u = math::endpoint_direction(c, true)?
                .ok_or_else(|| Error("Endpoint extension has no tangent".into()))?;
            return Point::new(p.x + u.0 * (s - total), p.y + u.1 * (s - total));
        }
        for (i, c) in self.curves.iter().enumerate() {
            if s <= self.prefix[i + 1] {
                let t = math::distance_parameter(
                    c,
                    s - self.prefix[i],
                    self.prefix[i + 1] - self.prefix[i],
                    self.tolerance / 32.,
                    work,
                )?;
                return c.at(t);
            }
        }
        self.curves.last().unwrap().at(1.)
    }
    fn pieces(
        &self,
        a: f64,
        b: f64,
        point: Point<Document>,
        work: &mut usize,
    ) -> Result<Vec<Curve>> {
        if a > b {
            return Err(Error(
                "Selected slide nodes cross their source order".into(),
            ));
        }
        if a == b {
            return Ok(vec![Curve::Line(point, point)]);
        }
        let mut pieces = Vec::new();
        let total = self.total();
        if !self.closed && a < 0. {
            pieces.push(Curve::Line(
                self.point(a, work)?,
                self.point(b.min(0.), work)?,
            ));
        }
        for cycle in if self.closed { -1..=1 } else { 0..=0 } {
            let offset = cycle as f64 * total;
            for (i, c) in self.curves.iter().enumerate() {
                let lo = a.max(self.prefix[i] + offset);
                let hi = b.min(self.prefix[i + 1] + offset);
                if lo >= hi {
                    continue;
                }
                let length = self.prefix[i + 1] - self.prefix[i];
                let t0 = math::distance_parameter(
                    c,
                    lo - self.prefix[i] - offset,
                    length,
                    self.tolerance / 32.,
                    work,
                )?;
                let t1 = math::distance_parameter(
                    c,
                    hi - self.prefix[i] - offset,
                    length,
                    self.tolerance / 32.,
                    work,
                )?;
                pieces.push(math::portion(c, t0, t1)?);
            }
        }
        if !self.closed && b > total {
            pieces.push(Curve::Line(
                self.point(a.max(total), work)?,
                self.point(b, work)?,
            ));
        }
        if pieces.is_empty() {
            pieces.push(Curve::Line(point, point));
        }
        Ok(pieces)
    }
}
struct Span {
    curve: Curve,
    pieces: Vec<Curve>,
}
pub(super) fn constrain(
    doc: &SvgDocument,
    selection: &Selection,
    edit: bool,
    kind: AnchorMoveConstraint,
    delta: (f64, f64),
    tolerance: f64,
) -> Result<(SvgDocument, Readout)> {
    eligible(doc, selection, edit)?;
    finite(&[delta.0, delta.1, tolerance])?;
    if tolerance <= 0. {
        return Err(Error("Slide tolerance must be positive".into()));
    }
    if delta == (0., 0.) {
        return Ok((doc.clone(), Readout::default()));
    }
    let mut readout = Readout::default();
    let mut plan = BTreeMap::new();
    let mut spans: BTreeMap<(ObjectId, SegmentId), Span> = BTreeMap::new();
    let mut expected = BTreeMap::new();
    let mut work = 0;
    for o in doc.objects() {
        let selected = selection
            .selected
            .iter()
            .filter_map(|r| match r {
                Ref::Anchor(id, a) if *id == o.id => Some(*a),
                _ => None,
            })
            .collect::<BTreeSet<_>>();
        if selected.is_empty() {
            continue;
        }
        let path = o.path.as_ref().unwrap();
        for sub in &path.subpaths {
            if !sub.anchors.iter().any(|a| selected.contains(&a.id)) {
                continue;
            }
            let cs = curves(path, sub, o.local_to_document)?;
            if kind == AnchorMoveConstraint::LocalNormal {
                for (i, a) in sub.anchors.iter().enumerate() {
                    if !selected.contains(&a.id) {
                        continue;
                    }
                    let (u, cusp) = basis(&cs, i, sub.closed)?;
                    if cusp {
                        readout.notice = Some("Cusp: outgoing branch used")
                    }
                    let Some(u) = u else {
                        readout.notice = Some("Undefined node direction: unchanged");
                        continue;
                    };
                    let n = (-u.1, u.0);
                    let d = delta.0 * n.0 + delta.1 * n.1;
                    let p = checked_document_point(o.local_to_document, a.point)?;
                    let target = apply_document_transform(translation(n.0 * d, n.1 * d)?, p)?;
                    plan.insert(
                        Ref::Anchor(o.id, a.id),
                        translation(target.x - p.x, target.y - p.y)?,
                    );
                    expected.insert(Ref::Anchor(o.id, a.id), target);
                }
                continue;
            }
            if sub
                .segments
                .iter()
                .any(|s| !matches!(s.kind, SegmentKind::Line | SegmentKind::Cubic { .. }))
            {
                return Err(Error("Curve Slide supports line/cubic spans; literal Close, quadratic and arc spans need explicit conversion".into()));
            }
            if cs.is_empty() {
                readout.notice = Some("Undefined node direction: unchanged");
                continue;
            }
            let chain = Chain::new(cs, sub.closed, tolerance, &mut work)?;
            let mut stations = chain.prefix[..sub.anchors.len()].to_vec();
            let original = stations.clone();
            let mut points = sub
                .anchors
                .iter()
                .map(|a| checked_document_point(o.local_to_document, a.point))
                .collect::<Result<Vec<_>>>()?;
            for (i, a) in sub.anchors.iter().enumerate() {
                if !selected.contains(&a.id) {
                    continue;
                }
                let (u, cusp) = basis(&chain.curves, i, sub.closed)?;
                if cusp {
                    readout.notice = Some("Cusp: outgoing branch used")
                }
                let Some(u) = u else {
                    readout.notice = Some("Undefined node direction: unchanged");
                    continue;
                };
                let distance = delta.0 * u.0 + delta.1 * u.1;
                finite(&[distance])?;
                if distance == 0. {
                    continue;
                }
                let available = if distance > 0. {
                    if i < chain.curves.len() {
                        Some(chain.prefix[i + 1] - chain.prefix[i])
                    } else {
                        None
                    }
                } else if i > 0 {
                    Some(chain.prefix[i] - chain.prefix[i - 1])
                } else if sub.closed {
                    Some(chain.prefix[chain.curves.len()] - chain.prefix[chain.curves.len() - 1])
                } else {
                    None
                };
                let d = available.map_or(distance, |length| {
                    distance.signum() * distance.abs().min(length)
                });
                if d != distance {
                    readout.notice = Some("Clamped at adjacent source node")
                }
                stations[i] += d;
                points[i] = chain.point(stations[i], &mut work)?;
                let p = checked_document_point(o.local_to_document, a.point)?;
                plan.insert(
                    Ref::Anchor(o.id, a.id),
                    translation(points[i].x - p.x, points[i].y - p.y)?,
                );
                expected.insert(Ref::Anchor(o.id, a.id), points[i]);
            }
            for (i, seg) in sub.segments.iter().enumerate() {
                let j = (i + 1) % sub.anchors.len();
                let end = stations[j] + if j == 0 { chain.total() } else { 0. };
                if stations[i] > end {
                    return Err(Error(
                        "Selected slide nodes cross their source order".into(),
                    ));
                }
                if stations[i] == original[i] && stations[j] == original[j] {
                    continue;
                }
                let pieces = chain.pieces(stations[i], end, points[i], &mut work)?;
                let consumed = (stations[i] - original[i])
                    .abs()
                    .max((stations[j] - original[j]).abs());
                let x = (consumed / (tolerance * 0.25)).min(1.);
                let blend = x * x * (3. - 2. * x);
                let curve = math::fit(
                    &pieces,
                    points[i],
                    points[j],
                    &chain.curves[i],
                    blend,
                    tolerance,
                    &mut work,
                )?;
                spans.insert((o.id, seg.id), Span { curve, pieces });
            }
        }
    }
    if plan.is_empty() {
        return Ok((doc.clone(), readout));
    }
    let mut materialized = doc.clone();
    let mut paths = BTreeMap::new();
    for ((id, sid), span) in &spans {
        let path = paths
            .entry(*id)
            .or_insert_with(|| doc.object(*id).unwrap().path.clone().unwrap());
        let seg = path.segment(*sid).unwrap();
        if matches!(span.curve, Curve::Cubic(..)) && matches!(seg.kind, SegmentKind::Line) {
            handles::materialize_lines(
                path,
                &BTreeMap::from([
                    (seg.start, BTreeSet::from([Side::Outgoing])),
                    (seg.end, BTreeSet::from([Side::Incoming])),
                ]),
            )?;
        }
    }
    for (id, path) in paths {
        if doc.object(id)?.path.as_ref() != Some(&path) {
            materialized = materialized.author_geometry(id, &path)?;
        }
    }
    let mut targets = Selection {
        edit_scope: selection.edit_scope.clone(),
        selected: plan.keys().copied().collect(),
        active: None,
    };
    for ((id, sid), span) in &spans {
        let o = materialized.object(*id)?;
        let path = o.path.as_ref().unwrap();
        let seg = path.segment(*sid).unwrap();
        let controls = match &span.curve {
            Curve::Cubic(p) => Some([p[1], p[2]]),
            Curve::Line(a, b) => Some([*a, *b]),
            _ => None,
        };
        if let (Some(p), SegmentKind::Cubic { first, second }) = (controls, seg.kind.clone()) {
            for (a, side, old, wanted) in [
                (seg.start, Side::Outgoing, first, p[0]),
                (seg.end, Side::Incoming, second, p[1]),
            ] {
                let old = checked_document_point(o.local_to_document, old)?;
                let r = Ref::Handle(*id, a, side);
                targets.selected.insert(r);
                plan.insert(r, translation(wanted.x - old.x, wanted.y - old.y)?);
            }
        }
    }
    targets.active = selection.active.filter(|r| targets.selected.contains(r));
    let document = transform_document_plan(&materialized, &targets, Affine::identity(), &plan)?;
    for (r, wanted) in &expected {
        let Ref::Anchor(id, a) = *r else {
            unreachable!()
        };
        let old = doc.object(id)?;
        let before = checked_document_point(
            old.local_to_document,
            old.path.as_ref().unwrap().anchor(a).unwrap().point,
        )?;
        let o = document.object(id)?;
        let actual = checked_document_point(
            o.local_to_document,
            o.path.as_ref().unwrap().anchor(a).unwrap().point,
        )?;
        if !close(
            actual,
            *wanted,
            (wanted.x - before.x)
                .hypot(wanted.y - before.y)
                .max(delta.0.hypot(delta.1)),
        ) {
            return Err(Error(
                "Node constraints prevent the requested motion".into(),
            ));
        }
    }
    if kind == AnchorMoveConstraint::CurveSlide {
        for o in document.objects() {
            let old = doc.object(o.id)?;
            let Some(path) = o.path.as_ref() else {
                continue;
            };
            let before = old.path.as_ref().unwrap();
            for sub in &path.subpaths {
                for seg in &sub.segments {
                    let previous = before.segment(seg.id).unwrap();
                    if seg.kind == previous.kind
                        && path.anchor(seg.start).unwrap().point
                            == before.anchor(seg.start).unwrap().point
                        && path.anchor(seg.end).unwrap().point
                            == before.anchor(seg.end).unwrap().point
                    {
                        continue;
                    }
                    let actual = Curve::from_segment(path, seg, o.local_to_document)?;
                    let fallback;
                    let pieces = if let Some(span) = spans.get(&(o.id, seg.id)) {
                        &span.pieces
                    } else {
                        fallback = vec![Curve::from_segment(
                            before,
                            previous,
                            old.local_to_document,
                        )?];
                        &fallback
                    };
                    let estimate = math::sampled_deviation(&actual, pieces, tolerance, &mut work)?;
                    readout.estimate = readout.estimate.max(estimate);
                    if estimate > tolerance {
                        return Err(Error(format!(
                            "Slide sampled deviation {estimate:.4} u exceeds tolerance {tolerance:.4} u; reduce motion or increase tolerance"
                        )));
                    }
                }
            }
        }
    }
    let reference = selection
        .active
        .filter(|r| expected.contains_key(r))
        .or_else(|| expected.keys().next().copied());
    if let Some(Ref::Anchor(id, a)) = reference {
        let old = doc.object(id)?;
        let before = checked_document_point(
            old.local_to_document,
            old.path.as_ref().unwrap().anchor(a).unwrap().point,
        )?;
        let o = document.object(id)?;
        let after = checked_document_point(
            o.local_to_document,
            o.path.as_ref().unwrap().anchor(a).unwrap().point,
        )?;
        readout.delta = (after.x - before.x, after.y - before.y);
    }
    Ok((document, readout))
}
impl Session {
    pub fn check_anchor_move_constraint(&self) -> Result<()> {
        if self.construction_move_active() {
            return Err(Error(
                "Construction Move keeps its base fixed; Slide/Normal constraints are unavailable"
                    .into(),
            ));
        }
        let (doc, selection, edit) = self
            .operation
            .as_ref()
            .map(|o| (&*o.seed, &o.selection, o.captured.edit_mode))
            .unwrap_or((
                &*self.current.document,
                &self.current.selection,
                self.current.edit_mode,
            ));
        eligible(doc, selection, edit)
    }
}
