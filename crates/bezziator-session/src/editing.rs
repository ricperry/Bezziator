// SPDX-License-Identifier: GPL-3.0-or-later
//! Host-independent pivots, numeric units, snapping and proportional affine commands.
use super::*;
use bezziator_core::curves::{Bounds, Curve, norm_interval, path_bounds};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pivot {
    Median,
    Bounds,
    Active,
    Individual,
    DocumentCenter,
    Cursor,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Both,
    X,
    Y,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Falloff {
    Smooth,
    Linear,
    Constant,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motion {
    Move { x: f64, y: f64 },
    Rotate { degrees: f64 },
    Scale { x: f64, y: f64 },
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HandleMoveConstraint {
    #[default]
    Free,
    Angle,
    Length,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AnchorMoveConstraint {
    #[default]
    Free,
    CurveSlide,
    LocalNormal,
}
#[derive(Clone, Debug)]
pub struct EditSettings {
    pub pivot: Pivot,
    pub cursor: Point<Document>,
    pub axis: Axis,
    pub snap: bool,
    pub grid: f64,
    pub screen: Affine<Document, Viewport>,
    pub proportional: bool,
    pub connected: bool,
    pub radius: f64,
    pub falloff: Falloff,
    pub numeric: bool,
    pub handle_move_constraint: HandleMoveConstraint,
    pub anchor_move_constraint: AnchorMoveConstraint,
    pub slide_tolerance: f64,
    pub excluded_refs: BTreeSet<Ref>,
}
impl Default for EditSettings {
    fn default() -> Self {
        Self {
            pivot: Pivot::Median,
            cursor: Point::new(0., 0.).unwrap(),
            axis: Axis::Both,
            snap: false,
            grid: 10.,
            screen: Affine::identity(),
            proportional: false,
            connected: false,
            radius: 100.,
            falloff: Falloff::Smooth,
            numeric: false,
            handle_move_constraint: HandleMoveConstraint::Free,
            anchor_move_constraint: AnchorMoveConstraint::Free,
            slide_tolerance: 0.01,
            excluded_refs: BTreeSet::new(),
        }
    }
}
#[derive(Clone, Debug)]
pub struct Context {
    pub pivot: Point<Document>,
    pub reference: Option<f64>,
    pub active: Point<Document>,
    pub resolved: Option<Motion>,
    pub angles: Option<AngularReadout>,
    pub handle_move_constraint: HandleMoveConstraint,
    pub handle_notice: Option<&'static str>,
    pub anchor_move_constraint: AnchorMoveConstraint,
    pub slide_estimate: f64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AngularReadout {
    pub reference: f64,
    pub final_angle: f64,
    pub delta: f64,
}
#[derive(Clone, Copy, Debug)]
pub struct SnapFeedback {
    pub point: Point<Document>,
    pub kind: &'static str,
    pub target: Option<Ref>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Numeric {
    Empty,
    Incomplete,
    Valid(f64),
    Invalid(String),
}
pub fn numeric(
    text: &str,
    kind: &str,
    axis: Axis,
    root_to_css: Affine<Document, Viewport>,
) -> Numeric {
    let text = text.trim();
    if text.is_empty() {
        return Numeric::Empty;
    }
    if text.len() > 128 || !text.is_ascii() {
        return Numeric::Invalid("Use at most 128 ASCII characters".into());
    }
    let bytes = text.as_bytes();
    let mut i = 0;
    if matches!(bytes.first(), Some(b'+' | b'-')) {
        i += 1;
    }
    let mut digits = 0;
    while bytes.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
        digits += 1;
    }
    if bytes.get(i) == Some(&b'.') {
        i += 1;
        while bytes.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return if i == text.len() {
            Numeric::Incomplete
        } else {
            Numeric::Invalid("Enter a decimal number".into())
        };
    }
    if matches!(bytes.get(i), Some(b'e' | b'E')) {
        i += 1;
        if matches!(bytes.get(i), Some(b'+' | b'-')) {
            i += 1;
        }
        let start = i;
        while bytes.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        if start == i {
            return if i == text.len() {
                Numeric::Incomplete
            } else {
                Numeric::Invalid("Complete the exponent".into())
            };
        }
    }
    let Ok(mut value) = text[..i].parse::<f64>() else {
        return Numeric::Invalid("Invalid number".into());
    };
    if !value.is_finite() {
        return Numeric::Invalid("Number exceeds finite range".into());
    }
    let nonzero = text[..i]
        .split(['e', 'E'])
        .next()
        .unwrap_or("")
        .bytes()
        .any(|c| matches!(c, b'1'..=b'9'));
    if value == 0. && nonzero {
        return Numeric::Invalid("Nonzero value underflows the finite range".into());
    }
    let unit = text[i..].trim();
    let result = (|| -> Result<f64> {
        match kind {
            "rotate" => match unit {
                "" | "deg" => (),
                "rad" => value = value.to_degrees(),
                _ => return Err(Error("Rotate accepts deg or rad".into())),
            },
            "scale" => {
                if !unit.is_empty() {
                    return Err(Error("Scale is a dimensionless factor".into()));
                }
            }
            _ => {
                if !unit.is_empty() && unit != "u" {
                    let factor = match unit {
                        "px" => 1.,
                        "mm" => 96. / 25.4,
                        "cm" => 96. / 2.54,
                        "in" => 96.,
                        "pt" => 96. / 72.,
                        "pc" => 16.,
                        _ => return Err(Error("Move accepts u, px, mm, cm, in, pt or pc".into())),
                    };
                    let [a, b, c, d, _, _] = root_to_css.values();
                    let x = a.hypot(b);
                    let y = c.hypot(d);
                    if axis == Axis::Both && (x - y).abs() > 64. * f64::EPSILON * x.max(y) {
                        return Err(Error(
                            "Choose X or Y for physical units in an anisotropic viewport".into(),
                        ));
                    }
                    let scale = if axis == Axis::Y { y } else { x };
                    if scale <= 0. {
                        return Err(Error("Physical units need an invertible viewport".into()));
                    }
                    value = value * factor / scale;
                }
            }
        }
        finite(&[value])?;
        if value == 0. && nonzero {
            return Err(Error("Unit conversion underflows the finite range".into()));
        }
        Ok(value)
    })();
    match result {
        Ok(value) => Numeric::Valid(value),
        Err(e) => Numeric::Invalid(e.to_string()),
    }
}
fn anchor_point(doc: &SvgDocument, id: ObjectId, anchor: AnchorId) -> Result<Point<Document>> {
    let o = doc.object(id)?;
    o.local_to_document.point(
        o.path
            .as_ref()
            .and_then(|p| p.anchor(anchor))
            .ok_or_else(|| Error("stale anchor".into()))?
            .point,
    )
}
fn ref_point(doc: &SvgDocument, r: Ref) -> Result<Point<Document>> {
    let o = doc.object(r.object())?;
    let p = o
        .path
        .as_ref()
        .ok_or_else(|| Error("opaque target".into()))?;
    match r {
        Ref::Object(_) => o
            .local_to_document
            .point(path_bounds(p, Affine::identity())?.center()?.cast()),
        Ref::Anchor(_, a) => anchor_point(doc, o.id, a),
        Ref::Handle(_, a, s) => o
            .local_to_document
            .point(handles::handle(p, a, s).ok_or_else(|| Error("absent handle".into()))?),
        Ref::Segment(_, id) => Curve::from_segment(
            p,
            p.segment(id).ok_or_else(|| Error("stale segment".into()))?,
            o.local_to_document,
        )?
        .at(0.5),
        Ref::Subpath(_, id) => {
            let sub = p
                .subpaths
                .iter()
                .find(|s| s.id == id)
                .ok_or_else(|| Error("stale subpath".into()))?;
            path_bounds(
                &Path {
                    subpaths: vec![sub.clone()],
                },
                o.local_to_document,
            )?
            .center()
        }
    }
}
fn seeds(doc: &SvgDocument, selection: &Selection) -> Result<BTreeSet<(ObjectId, AnchorId)>> {
    let whole = selection
        .selected
        .iter()
        .filter_map(|r| {
            if let Ref::Object(id) = r {
                Some(*id)
            } else {
                None
            }
        })
        .collect::<BTreeSet<_>>();
    let mut seeds = BTreeSet::new();
    for r in &selection.selected {
        let id = r.object();
        if whole.contains(&id) {
            continue;
        }
        let p = doc
            .object(id)?
            .path
            .as_ref()
            .ok_or_else(|| Error("opaque target".into()))?;
        match *r {
            Ref::Anchor(_, a) => {
                seeds.insert((id, a));
            }
            Ref::Segment(_, s) => {
                let s = p.segment(s).ok_or_else(|| Error("stale segment".into()))?;
                seeds.extend([(id, s.start), (id, s.end)]);
            }
            Ref::Subpath(_, s) => {
                let s = p
                    .subpaths
                    .iter()
                    .find(|sub| sub.id == s)
                    .ok_or_else(|| Error("stale subpath".into()))?;
                seeds.extend(s.anchors.iter().map(|a| (id, a.id)));
            }
            _ => (),
        }
    }
    Ok(seeds)
}
fn participants(
    doc: &SvgDocument,
    selection: &Selection,
) -> Result<BTreeMap<Ref, Point<Document>>> {
    let seed = seeds(doc, selection)?;
    let whole = selection
        .selected
        .iter()
        .filter_map(|r| {
            if let Ref::Object(id) = r {
                Some(*id)
            } else {
                None
            }
        })
        .collect::<BTreeSet<_>>();
    let mut result = BTreeMap::new();
    for (id, a) in &seed {
        result.insert(Ref::Anchor(*id, *a), anchor_point(doc, *id, *a)?);
    }
    for r in &selection.selected {
        match *r {
            Ref::Object(_) => {
                result.insert(*r, ref_point(doc, *r)?);
            }
            Ref::Handle(id, a, _) if !whole.contains(&id) && !seed.contains(&(id, a)) => {
                result.insert(*r, ref_point(doc, *r)?);
            }
            _ => (),
        }
    }
    Ok(result)
}
fn ref_bounds(doc: &SvgDocument, r: Ref) -> Result<Bounds> {
    if matches!(r, Ref::Anchor(..) | Ref::Handle(..)) {
        return Ok(Bounds::point(ref_point(doc, r)?));
    }
    let o = doc.object(r.object())?;
    let p = o
        .path
        .as_ref()
        .ok_or_else(|| Error("opaque target".into()))?;
    match r {
        Ref::Object(_) => path_bounds(p, o.local_to_document),
        Ref::Subpath(_, id) => path_bounds(
            &Path {
                subpaths: vec![
                    p.subpaths
                        .iter()
                        .find(|s| s.id == id)
                        .ok_or_else(|| Error("stale subpath".into()))?
                        .clone(),
                ],
            },
            o.local_to_document,
        ),
        Ref::Segment(_, id) => Curve::from_segment(
            p,
            p.segment(id).ok_or_else(|| Error("stale segment".into()))?,
            o.local_to_document,
        )?
        .bounds(),
        _ => unreachable!(),
    }
}
pub fn document_center(doc: &SvgDocument) -> Result<Point<Document>> {
    doc.document_center()
}
fn resolved_bounds_refs(doc: &SvgDocument, selection: &Selection) -> Result<Vec<Ref>> {
    let seed = seeds(doc, selection)?;
    let whole = selection
        .selected
        .iter()
        .filter_map(|r| {
            if let Ref::Object(id) = r {
                Some(*id)
            } else {
                None
            }
        })
        .collect::<BTreeSet<_>>();
    Ok(selection
        .selected
        .iter()
        .copied()
        .filter(|r| match r {
            Ref::Object(_) => true,
            Ref::Handle(id, a, _) => !whole.contains(id) && !seed.contains(&(*id, *a)),
            _ => !whole.contains(&r.object()),
        })
        .collect())
}
fn context(doc: &SvgDocument, selection: &Selection, settings: &EditSettings) -> Result<Context> {
    let ps = participants(doc, selection)?;
    if ps.is_empty() {
        return Err(Error("select eligible transform targets".into()));
    }
    let bounds_refs = resolved_bounds_refs(doc, selection)?;
    let active_ref = selection
        .active
        .filter(|r| ps.contains_key(r) || bounds_refs.contains(r));
    let resolved_ref = active_ref.or_else(|| ps.keys().next().copied());
    let active = ref_point(doc, resolved_ref.unwrap())?;
    let pivot = match settings.pivot {
        Pivot::Cursor => settings.cursor,
        Pivot::DocumentCenter => document_center(doc)?,
        Pivot::Active => {
            let r = selection
                .active
                .ok_or_else(|| Error("Active pivot needs an active target".into()))?;
            if active_ref != Some(r) {
                return Err(Error(
                    "Active target is outside the eligible participants".into(),
                ));
            }
            active
        }
        Pivot::Bounds => {
            let mut bounds = None;
            for r in resolved_bounds_refs(doc, selection)? {
                let b = ref_bounds(doc, r)?;
                if let Some(ref mut bounds) = bounds {
                    Bounds::union(bounds, b);
                } else {
                    bounds = Some(b);
                }
            }
            bounds.ok_or_else(|| Error("no bounds".into()))?.center()?
        }
        _ => {
            let n = ps.len() as f64;
            Point::new(
                ps.values().map(|p| p.x / n).sum(),
                ps.values().map(|p| p.y / n).sum(),
            )?
        }
    };
    let ray = if let Some(r) = resolved_ref {
        match r {
            Ref::Object(id) => {
                let v = doc
                    .object(id)?
                    .local_to_document
                    .vector(Vector::new(1., 0.)?)?;
                Some((v.x, v.y))
            }
            Ref::Handle(id, a, _) => {
                let owner = anchor_point(doc, id, a)?;
                Some((active.x - owner.x, active.y - owner.y))
            }
            _ => Some((active.x - pivot.x, active.y - pivot.y)),
        }
    } else {
        None
    };
    let ray = ray.filter(|(x, y)| x.hypot(*y) > 0.).or_else(|| {
        ps.values()
            .map(|p| (p.x - pivot.x, p.y - pivot.y))
            .find(|(x, y)| x.hypot(*y) > 0.)
    });
    let reference = ray.map(|(x, y)| y.atan2(x).to_degrees());
    Ok(Context {
        pivot,
        reference,
        active,
        resolved: None,
        angles: None,
        handle_move_constraint: HandleMoveConstraint::Free,
        anchor_move_constraint: AnchorMoveConstraint::Free,
        slide_estimate: 0.,
        handle_notice: None,
    })
}
fn individual(
    doc: &SvgDocument,
    selection: &Selection,
    default: Point<Document>,
) -> Result<BTreeMap<Ref, Point<Document>>> {
    let mut result = BTreeMap::new();
    let mut owned = BTreeSet::new();
    for r in &selection.selected {
        if let Ref::Object(_) = r {
            result.insert(*r, ref_point(doc, *r)?);
        }
    }
    for r in &selection.selected {
        if let Ref::Subpath(id, sid) = *r {
            let pivot = ref_bounds(doc, *r)?.center()?;
            let p = doc.object(id)?.path.as_ref().unwrap();
            for a in &p.subpaths.iter().find(|s| s.id == sid).unwrap().anchors {
                owned.insert((id, a.id));
                result.insert(Ref::Anchor(id, a.id), pivot);
            }
        }
    }
    for o in doc.objects() {
        let Some(path) = &o.path else { continue };
        for sub in &path.subpaths {
            let mut pending = sub
                .segments
                .iter()
                .filter(|seg| selection.selected.contains(&Ref::Segment(o.id, seg.id)))
                .map(|s| s.id)
                .collect::<BTreeSet<_>>();
            while let Some(first) = pending.pop_first() {
                let mut stack = vec![first];
                let mut anchors = BTreeSet::new();
                let mut bounds = None;
                while let Some(id) = stack.pop() {
                    let seg = path.segment(id).unwrap();
                    anchors.extend([seg.start, seg.end]);
                    let b = Curve::from_segment(path, seg, o.local_to_document)?.bounds()?;
                    if let Some(ref mut bounds) = bounds {
                        Bounds::union(bounds, b);
                    } else {
                        bounds = Some(b);
                    }
                    let linked = pending
                        .iter()
                        .copied()
                        .filter(|id| {
                            let other = path.segment(*id).unwrap();
                            anchors.contains(&other.start) || anchors.contains(&other.end)
                        })
                        .collect::<Vec<_>>();
                    for id in linked {
                        pending.remove(&id);
                        stack.push(id);
                    }
                }
                let pivot = bounds.map(|b| b.center()).transpose()?.unwrap_or(default);
                for a in anchors {
                    if owned.insert((o.id, a)) {
                        result.insert(Ref::Anchor(o.id, a), pivot);
                    }
                }
            }
        }
    }
    for (id, a) in seeds(doc, selection)? {
        if owned.insert((id, a)) {
            result.insert(Ref::Anchor(id, a), anchor_point(doc, id, a)?);
        }
    }
    for r in &selection.selected {
        if let Ref::Handle(id, a, _) = *r
            && !owned.contains(&(id, a))
        {
            result.insert(*r, anchor_point(doc, id, a)?);
        }
    }
    Ok(result)
}
fn query_work(work: &mut usize) -> Result<()> {
    *work += 1;
    if *work > 1_000_000 {
        Err(Error("operation query work budget exceeded".into()))
    } else {
        Ok(())
    }
}
fn distances(
    doc: &SvgDocument,
    selection: &Selection,
    seed: &BTreeSet<(ObjectId, AnchorId)>,
    settings: &EditSettings,
    tolerance: f64,
    work: &mut usize,
) -> Result<BTreeMap<(ObjectId, AnchorId), (f64, f64)>> {
    let mut result = BTreeMap::new();
    for id in &selection.edit_scope {
        let o = doc.object(*id)?;
        let Some(p) = &o.path else { continue };
        for sub in &p.subpaths {
            if !settings.connected {
                for a in &sub.anchors {
                    let point = o.local_to_document.point(a.point)?;
                    let mut range = (f64::INFINITY, f64::INFINITY);
                    for (sid, sa) in seed {
                        query_work(work)?;
                        let r = norm_interval(point, anchor_point(doc, *sid, *sa)?)?;
                        range.0 = range.0.min(r.0);
                        range.1 = range.1.min(r.1);
                    }
                    result.insert((*id, a.id), range);
                }
                continue;
            }
            if !sub.anchors.iter().any(|a| seed.contains(&(*id, a.id))) {
                for a in &sub.anchors {
                    result.insert((*id, a.id), (f64::INFINITY, f64::INFINITY));
                }
                continue;
            }
            let mut edges = vec![Vec::new(); sub.anchors.len()];
            let indices = sub
                .anchors
                .iter()
                .enumerate()
                .map(|(i, a)| (a.id, i))
                .collect::<BTreeMap<_, _>>();
            for seg in &sub.segments {
                let length = Curve::from_segment(p, seg, o.local_to_document)?
                    .length_interval_with_budget(
                        tolerance / (sub.segments.len().max(1) as f64),
                        work,
                    )?;
                let a = indices[&seg.start];
                let b = indices[&seg.end];
                edges[a].push((b, length));
                edges[b].push((a, length));
            }
            let mut solve = |upper: bool| -> Result<Vec<f64>> {
                let mut values = vec![f64::INFINITY; sub.anchors.len()];
                let mut heap = std::collections::BinaryHeap::new();
                for (a, index) in &indices {
                    if seed.contains(&(*id, *a)) {
                        values[*index] = 0.;
                        heap.push(std::cmp::Reverse((0_u64, *index)));
                    }
                }
                while let Some(std::cmp::Reverse((bits, index))) = heap.pop() {
                    let d = f64::from_bits(bits);
                    if d > values[index] {
                        continue;
                    }
                    for (next, range) in &edges[index] {
                        query_work(work)?;
                        let candidate = if upper {
                            (d + range.1).next_up()
                        } else {
                            (d + range.0).next_down().max(0.)
                        };
                        if candidate < values[*next] {
                            values[*next] = candidate;
                            heap.push(std::cmp::Reverse((candidate.to_bits(), *next)));
                        }
                    }
                }
                Ok(values)
            };
            let lo = solve(false)?;
            let hi = solve(true)?;
            for (i, a) in sub.anchors.iter().enumerate() {
                result.insert((*id, a.id), (lo[i], hi[i]));
            }
        }
    }
    Ok(result)
}
fn weight(range: (f64, f64), radius: f64, falloff: Falloff) -> Result<(f64, f64)> {
    if radius <= 0. || range.0 > radius || !range.0.is_finite() {
        return Ok((0., 0.));
    }
    let f = |d: f64| {
        if d > radius {
            0.
        } else {
            let t = (d / radius).clamp(0., 1.);
            match falloff {
                Falloff::Smooth => 1. - 3. * t * t + 2. * t * t * t,
                Falloff::Linear => 1. - t,
                Falloff::Constant => 1.,
            }
        }
    };
    if falloff == Falloff::Constant && range.0 <= radius && range.1 > radius {
        return Err(Error(
            "proportional cutoff lies inside the distance uncertainty; adjust radius".into(),
        ));
    }
    let lo = f(range.1);
    let hi = f(range.0);
    if hi <= 64. * f64::EPSILON {
        return Ok((0., hi));
    }
    if 1. - lo <= 64. * f64::EPSILON {
        return Ok((1., 1. - lo));
    }
    Ok(((lo + hi) / 2., (hi - lo) / 2.))
}
fn affine(
    motion: Motion,
    pivot: Point<Document>,
    weight: f64,
) -> Result<Affine<Document, Document>> {
    match motion {
        Motion::Move { x, y } => translation(x * weight, y * weight),
        Motion::Rotate { degrees } => rotation(degrees * weight, pivot),
        Motion::Scale { x, y } => scaling(
            (1. - weight) + weight * x,
            (1. - weight) + weight * y,
            pivot,
        ),
    }
}
#[derive(Clone, Copy)]
struct HandleCapture {
    anchor: Point<Document>,
    point: Point<Document>,
}
fn close_point(a: Point<Document>, b: Point<Document>, scale: f64) -> bool {
    // A shared document translation must not hide an actual handle displacement.
    let error = (a.x - b.x).abs().max((a.y - b.y).abs());
    scale.is_finite() && error.is_finite() && error <= 128. * f64::EPSILON * scale
}
impl HandleCapture {
    fn radius(self) -> f64 {
        (self.point.x - self.anchor.x).hypot(self.point.y - self.anchor.y)
    }
    fn comparison_scale(self, point: Point<Document>) -> f64 {
        self.radius()
            .max((point.x - self.point.x).hypot(point.y - self.point.y))
    }
    fn project(
        self,
        kind: HandleMoveConstraint,
        delta: (f64, f64),
    ) -> Result<(Point<Document>, Option<&'static str>)> {
        let (vx, vy) = (self.point.x - self.anchor.x, self.point.y - self.anchor.y);
        let r = vx.hypot(vy);
        finite(&[r])?;
        if r == 0. {
            return Ok((self.point, Some("Collapsed handle unchanged")));
        }
        if delta == (0., 0.) {
            return Ok((self.point, None));
        }
        let candidate = apply_document_transform(translation(delta.0, delta.1)?, self.point)?;
        let (x, y) = (candidate.x - self.anchor.x, candidate.y - self.anchor.y);
        finite(&[x, y])?;
        let point = match kind {
            HandleMoveConstraint::Angle => {
                let (ux, uy) = (vx / r, vy / r);
                let distance = x * ux + y * uy;
                Point::new(self.anchor.x + ux * distance, self.anchor.y + uy * distance)?
            }
            HandleMoveConstraint::Length => {
                let length = x.hypot(y);
                finite(&[length])?;
                if length == 0. {
                    return Ok((
                        self.point,
                        Some("Candidate at anchor: captured handle retained"),
                    ));
                }
                Point::new(
                    self.anchor.x + r * (x / length),
                    self.anchor.y + r * (y / length),
                )?
            }
            HandleMoveConstraint::Free => candidate,
        };
        Ok((
            if close_point(point, self.point, self.comparison_scale(point)) {
                self.point
            } else {
                point
            },
            None,
        ))
    }
    fn compatible(self, kind: HandleMoveConstraint, p: Point<Document>) -> bool {
        let (vx, vy) = (self.point.x - self.anchor.x, self.point.y - self.anchor.y);
        let r = vx.hypot(vy);
        if r == 0. {
            return p == self.point;
        }
        let (x, y) = (p.x - self.anchor.x, p.y - self.anchor.y);
        let length = x.hypot(y);
        let tolerance = 128. * f64::EPSILON * r.max(length);
        if !length.is_finite() {
            return false;
        }
        match kind {
            HandleMoveConstraint::Angle => (x * (vy / r) - y * (vx / r)).abs() <= tolerance,
            HandleMoveConstraint::Length => (length - r).abs() <= tolerance,
            HandleMoveConstraint::Free => true,
        }
    }
}
fn handle_captures(
    doc: &SvgDocument,
    selection: &Selection,
    edit: bool,
) -> Result<BTreeMap<Ref, HandleCapture>> {
    if !edit || selection.selected.is_empty() {
        return Err(Error(
            "Handle locks require selected cubic handles in Edit Mode".into(),
        ));
    }
    let mut result = BTreeMap::new();
    for r in &selection.selected {
        let Ref::Handle(id, a, side) = *r else {
            return Err(Error("Handle locks require a handle-only selection".into()));
        };
        if !selection.edit_scope.contains(&id) {
            return Err(Error("Handle lock target is outside Edit scope".into()));
        }
        doc.check_editable(id, true)?;
        let object = doc.object(id)?;
        let path = object.path.as_ref().unwrap();
        let anchor = path
            .anchor(a)
            .ok_or_else(|| Error("Stale handle anchor".into()))?;
        let control = handles::handle(path, a, side)
            .ok_or_else(|| Error("Handle locks require actual cubic controls".into()))?;
        result.insert(
            *r,
            HandleCapture {
                anchor: checked_document_point(object.local_to_document, anchor.point)?,
                point: checked_document_point(object.local_to_document, control)?,
            },
        );
    }
    Ok(result)
}
struct SnapQuery<'a> {
    previous: Option<SnapFeedback>,
    work: &'a mut usize,
    constraint: Option<(HandleMoveConstraint, HandleCapture)>,
}
fn snap_move(
    doc: &SvgDocument,
    selection: &Selection,
    settings: &EditSettings,
    ctx: &Context,
    delta: (f64, f64),
    excluded: &BTreeSet<(ObjectId, AnchorId)>,
    query: SnapQuery<'_>,
) -> Result<(f64, f64, Option<SnapFeedback>)> {
    let (x, y) = delta;
    let target = apply_document_transform(translation(x, y)?, ctx.active)?;
    let screen = settings.screen.point(target)?;
    let mut candidates = Vec::new();
    let compatible = |p: Point<Document>| {
        if let Some((kind, capture)) = query.constraint {
            if !capture.compatible(kind, p) {
                return false;
            }
            let delta = match settings.axis {
                Axis::X => (p.x - capture.point.x, 0.),
                Axis::Y => (0., p.y - capture.point.y),
                Axis::Both => (p.x - capture.point.x, p.y - capture.point.y),
            };
            capture
                .project(kind, delta)
                .is_ok_and(|(actual, _)| close_point(actual, p, capture.comparison_scale(p)))
        } else {
            match settings.axis {
                Axis::X => (p.y - ctx.active.y).abs() <= 64. * f64::EPSILON * p.y.abs().max(1.),
                Axis::Y => (p.x - ctx.active.x).abs() <= 64. * f64::EPSILON * p.x.abs().max(1.),
                Axis::Both => true,
            }
        }
    };
    let mut add = |p: Point<Document>,
                   rank: u8,
                   order: usize,
                   id: u128,
                   kind,
                   target: Option<Ref>|
     -> Result<()> {
        if compatible(p) {
            let q = settings.screen.point(p)?;
            let d = (q.x - screen.x).hypot(q.y - screen.y);
            let retained = query.previous.is_some_and(|old| {
                old.kind == kind
                    && if target.is_some() {
                        old.target == target
                    } else {
                        old.point == p
                    }
            });
            if d <= if retained { 12. } else { 8. } {
                candidates.push((!retained, d, rank, usize::MAX - order, id, p, kind, target));
            }
        }
        Ok(())
    };
    for (order, o) in doc.objects().iter().enumerate() {
        if !o.visible
            || o.locked
            || doc.check_editable(o.id, false).is_err()
            || settings.excluded_refs.contains(&Ref::Object(o.id))
            || selection.selected.contains(&Ref::Object(o.id))
            || (!selection.edit_scope.is_empty() && !selection.edit_scope.contains(&o.id))
        {
            continue;
        }
        let Some(path) = &o.path else { continue };
        for sub in &path.subpaths {
            for a in &sub.anchors {
                query_work(query.work)?;
                if !excluded.contains(&(o.id, a.id))
                    && !settings.excluded_refs.contains(&Ref::Anchor(o.id, a.id))
                {
                    add(
                        o.local_to_document.point(a.point)?,
                        0,
                        order,
                        a.id.0,
                        "anchor",
                        Some(Ref::Anchor(o.id, a.id)),
                    )?;
                }
            }
            for seg in &sub.segments {
                query_work(query.work)?;
                if excluded.contains(&(o.id, seg.start))
                    || excluded.contains(&(o.id, seg.end))
                    || settings.excluded_refs.contains(&Ref::Segment(o.id, seg.id))
                {
                    continue;
                }
                let curve = Curve::from_segment(path, seg, o.local_to_document)?;
                let metric = curve.transformed(settings.screen)?;
                let (_, t) = metric.closest_with_budget(screen, 0.05, query.work)?;
                add(
                    curve.at(t)?,
                    1,
                    order,
                    seg.id.0,
                    "segment",
                    Some(Ref::Segment(o.id, seg.id)),
                )?;
            }
        }
    }
    if settings.grid.is_finite() && settings.grid > 0. {
        if let Some(old) = query.previous
            && old.kind == "grid"
            && ((settings.axis == Axis::Y && query.constraint.is_none())
                || (old.point.x / settings.grid).round() * settings.grid == old.point.x)
            && ((settings.axis == Axis::X && query.constraint.is_none())
                || (old.point.y / settings.grid).round() * settings.grid == old.point.y)
        {
            query_work(query.work)?;
            add(old.point, 2, 0, 0, "grid", None)?;
        }
        query_work(query.work)?;
        let gx = if settings.axis == Axis::Y && query.constraint.is_none() {
            target.x
        } else {
            (target.x / settings.grid).round() * settings.grid
        };
        let gy = if settings.axis == Axis::X && query.constraint.is_none() {
            target.y
        } else {
            (target.y / settings.grid).round() * settings.grid
        };
        add(Point::new(gx, gy)?, 2, 0, 0, "grid", None)?;
    }
    candidates.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then(a.1.total_cmp(&b.1))
            .then(a.2.cmp(&b.2))
            .then(a.3.cmp(&b.3))
            .then(a.4.cmp(&b.4))
    });
    if let Some((_, _, _, _, _, point, kind, target)) = candidates.first() {
        Ok((
            point.x - ctx.active.x,
            point.y - ctx.active.y,
            Some(SnapFeedback {
                point: *point,
                kind,
                target: *target,
            }),
        ))
    } else {
        Ok((x, y, None))
    }
}
impl Session {
    pub fn check_handle_move_constraint(&self) -> Result<()> {
        if self.construction_move_active() {
            return Err(Error(
                "Construction Move keeps its base fixed; handle constraints are unavailable".into(),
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
        handle_captures(doc, selection, edit).map(|_| ())
    }
    pub fn has_proportional_seeds(&self) -> Result<bool> {
        if self.construction_move_active() {
            return Ok(false);
        }
        let (doc, selection) = self
            .operation
            .as_ref()
            .map(|o| (&*o.seed, &o.selection))
            .unwrap_or((&*self.current.document, &self.current.selection));
        Ok(!seeds(doc, selection)?.is_empty())
    }
    pub fn edit_context(&self, settings: &EditSettings) -> Result<Context> {
        let (doc, selection) = self
            .operation
            .as_ref()
            .map(|o| (&*o.seed, &o.selection))
            .unwrap_or((&*self.current.document, &self.current.selection));
        context(doc, selection, settings)
    }
    pub fn invalidate_preview(&mut self, error: Error) {
        if let Some(o) = self.operation.as_mut() {
            o.validation_error = Some(error);
        }
    }
    pub fn snap_feedback(&self) -> Option<SnapFeedback> {
        self.operation.as_ref().and_then(|o| o.snap)
    }
    pub fn preview_edit(&mut self, mut motion: Motion, settings: &EditSettings) -> Result<Context> {
        let mut effective = settings.clone();
        // A stationary captured pointer is the identity even when an off-grid
        // active point is already inside the snap radius. Snapping begins with
        // displacement; returning exactly to the invocation point restores it.
        if !settings.numeric && matches!(motion, Motion::Move { x: 0., y: 0. }) {
            effective.snap = false;
        }
        effective.excluded_refs.extend(self.visibility_exclusions());
        if self.construction_move_active() {
            effective.proportional = false;
        }
        let settings = &effective;
        let operation = self
            .operation
            .as_ref()
            .ok_or_else(|| Error("no active operation".into()))?;
        let result = (|| {
            if operation.reference_transform {
                return Err(Error("Use the reference transform operation".into()));
            }
            if operation.construction_move
                && (!matches!(motion, Motion::Move { .. })
                    || settings.anchor_move_constraint != AnchorMoveConstraint::Free
                    || settings.handle_move_constraint != HandleMoveConstraint::Free)
            {
                return Err(Error("Construction Move keeps its base fixed; use plain Move without node/handle constraints".into()));
            }
            if operation.refinement.is_some() {
                return Err(Error("Apply or cancel refinement first".into()));
            }
            if operation.reshape.is_some() {
                return Err(Error(
                    "Finish or cancel segment reshape before transforming".into(),
                ));
            }
            if operation.drawing.is_some() {
                return Err(Error("finish drawing before transforming".into()));
            }
            finite(&[
                settings.cursor.x,
                settings.cursor.y,
                settings.grid,
                settings.radius,
            ])?;
            finite(&settings.screen.values())?;
            let doc = &operation.seed;
            let selection = &operation.selection;
            if settings.anchor_move_constraint != AnchorMoveConstraint::Free {
                if settings.handle_move_constraint != HandleMoveConstraint::Free {
                    return Err(Error("Choose one node or handle motion constraint".into()));
                }
                let Motion::Move { x, y } = motion else {
                    return Err(Error("Node constraints apply only to Move".into()));
                };
                let delta = (
                    if settings.axis == Axis::Y { 0. } else { x },
                    if settings.axis == Axis::X { 0. } else { y },
                );
                let (document, readout) = crate::anchor_motion::constrain(
                    doc,
                    selection,
                    operation.captured.edit_mode,
                    settings.anchor_move_constraint,
                    delta,
                    settings.slide_tolerance,
                )?;
                let mut ctx = context(
                    doc,
                    selection,
                    &EditSettings {
                        pivot: Pivot::Median,
                        ..settings.clone()
                    },
                )?;
                ctx.anchor_move_constraint = settings.anchor_move_constraint;
                ctx.resolved = Some(Motion::Move {
                    x: readout.delta.0,
                    y: readout.delta.1,
                });
                ctx.slide_estimate = readout.estimate;
                ctx.handle_notice = readout.notice;
                return Ok((document, ctx, None));
            }
            let captures = if settings.handle_move_constraint != HandleMoveConstraint::Free {
                if !matches!(motion, Motion::Move { .. }) {
                    return Err(Error("Handle locks apply only to Move".into()));
                }
                handle_captures(doc, selection, operation.captured.edit_mode)?
            } else {
                BTreeMap::new()
            };
            let reference = selection
                .active
                .filter(|r| captures.contains_key(r))
                .or_else(|| captures.keys().next().copied());
            let mut ctx = context(doc, selection, settings)?;
            if let Some(r) = reference {
                ctx.active = captures[&r].point;
            }
            ctx.handle_move_constraint = settings.handle_move_constraint;
            let mut seed = seeds(doc, selection)?;
            seed.retain(|(id, a)| {
                !settings.excluded_refs.contains(&Ref::Anchor(*id, *a))
                    && !settings.excluded_refs.contains(&Ref::Object(*id))
            });
            let mut expanded = selection.clone();
            let mut feedback = None;
            motion = match motion {
                Motion::Move { x, y } => {
                    finite(&[x, y])?;
                    Motion::Move {
                        x: if settings.axis == Axis::Y { 0. } else { x },
                        y: if settings.axis == Axis::X { 0. } else { y },
                    }
                }
                Motion::Scale { x, y } => {
                    finite(&[x, y])?;
                    Motion::Scale {
                        x: if settings.axis == Axis::Y { 1. } else { x },
                        y: if settings.axis == Axis::X { 1. } else { y },
                    }
                }
                Motion::Rotate { degrees } => {
                    finite(&[degrees])?;
                    if settings.snap {
                        let reference = ctx.reference.ok_or_else(|| {
                            Error("Angular snap needs a nonzero captured direction".into())
                        })?;
                        let delta = ((reference + degrees) / 15.).round() * 15. - reference;
                        let residual = (reference + delta).rem_euclid(15.);
                        finite(&[delta, residual])?;
                        if residual.min(15. - residual) > 1e-9 {
                            return Err(Error("Angular snap exceeds numeric precision; use a smaller equivalent rotation".into()));
                        }
                        Motion::Rotate { degrees: delta }
                    } else {
                        Motion::Rotate { degrees }
                    }
                }
            };
            let mut ranges = BTreeMap::new();
            let mut work = 0;
            if settings.proportional && !seed.is_empty() && settings.radius > 0. {
                let amplitude = match motion {
                    Motion::Move { x, y } => x.hypot(y),
                    Motion::Rotate { degrees } => {
                        degrees.to_radians().abs() * settings.radius.max(1.)
                    }
                    Motion::Scale { x, y } => {
                        (x - 1.).abs().max((y - 1.).abs()) * settings.radius.max(1.)
                    }
                };
                let distance_tolerance = (settings.radius * 1e-6)
                    .min(0.00125)
                    .min(0.00125 * settings.radius / (1.5 * amplitude.max(1.)));
                ranges = distances(
                    doc,
                    selection,
                    &seed,
                    settings,
                    distance_tolerance,
                    &mut work,
                )?;
            }
            let mut weights = BTreeMap::new();
            for (key, range) in ranges {
                if settings.excluded_refs.contains(&Ref::Anchor(key.0, key.1))
                    || settings.excluded_refs.contains(&Ref::Object(key.0))
                {
                    continue;
                }
                let (w, uncertainty) = if seed.contains(&key) {
                    (1., 0.)
                } else {
                    weight(range, settings.radius, settings.falloff)?
                };
                weights.insert(key, (w, uncertainty));
                if w > 0. {
                    expanded.selected.insert(Ref::Anchor(key.0, key.1));
                }
            }
            for key in &seed {
                weights.insert(*key, (1., 0.));
            }
            if settings.snap && !settings.numeric {
                if let Motion::Move { x, y } = motion {
                    let mut excluded = weights
                        .iter()
                        .filter(|(_, value)| value.0 > 0.)
                        .map(|(key, _)| *key)
                        .collect::<BTreeSet<_>>();
                    for r in &selection.selected {
                        if let Ref::Handle(id, a, _) = r {
                            excluded.insert((*id, *a));
                        }
                    }
                    let constraint =
                        reference.map(|r| (settings.handle_move_constraint, captures[&r]));
                    let projected = if let Some((kind, capture)) = constraint {
                        let point = capture.project(kind, (x, y))?.0;
                        (point.x - capture.point.x, point.y - capture.point.y)
                    } else {
                        (x, y)
                    };
                    let (sx, sy, snap) = if constraint.is_some_and(|(_, c)| c.radius() == 0.) {
                        (x, y, None)
                    } else {
                        snap_move(
                            doc,
                            selection,
                            settings,
                            &ctx,
                            projected,
                            &excluded,
                            SnapQuery {
                                previous: operation.snap,
                                work: &mut work,
                                constraint,
                            },
                        )?
                    };
                    motion = if snap.is_some() || constraint.is_none() {
                        let (sx, sy) = if constraint.is_some() {
                            match settings.axis {
                                Axis::X => (sx, 0.),
                                Axis::Y => (0., sy),
                                Axis::Both => (sx, sy),
                            }
                        } else {
                            (sx, sy)
                        };
                        Motion::Move { x: sx, y: sy }
                    } else {
                        motion
                    };
                    feedback = snap;
                } else if let Motion::Scale { x, y } = motion {
                    motion = Motion::Scale {
                        x: (x * 10.).round() / 10.,
                        y: (y * 10.).round() / 10.,
                    };
                }
            }
            let origins = if settings.pivot == Pivot::Individual {
                individual(doc, selection, ctx.pivot)?
            } else {
                BTreeMap::new()
            };
            let mut plan = BTreeMap::new();
            for (key, (w, uncertainty)) in &weights {
                let reference = Ref::Anchor(key.0, key.1);
                let point = anchor_point(doc, key.0, key.1)?;
                let pivot = origins
                    .get(&reference)
                    .copied()
                    .or_else(|| {
                        if settings.pivot == Pivot::Individual {
                            seed.iter()
                                .filter_map(|s| {
                                    let p = anchor_point(doc, s.0, s.1).ok()?;
                                    Some(((p.x - point.x).hypot(p.y - point.y), *s))
                                })
                                .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
                                .and_then(|(_, s)| origins.get(&Ref::Anchor(s.0, s.1)).copied())
                        } else {
                            None
                        }
                    })
                    .unwrap_or(ctx.pivot);
                let mut extent = (point.x - pivot.x).hypot(point.y - pivot.y);
                let object = doc.object(key.0)?;
                let path = object.path.as_ref().unwrap();
                for side in [Side::Incoming, Side::Outgoing] {
                    if let Some(handle) = handles::handle(path, key.1, side) {
                        let p = object.local_to_document.point(handle)?;
                        extent = extent.max((p.x - pivot.x).hypot(p.y - pivot.y));
                    }
                }
                let amplitude = match motion {
                    Motion::Move { x, y } => x.hypot(y),
                    Motion::Rotate { degrees } => extent * degrees.to_radians().abs(),
                    Motion::Scale { x, y } => extent * (x - 1.).abs().max((y - 1.).abs()),
                };
                finite(&[amplitude])?;
                if amplitude * uncertainty > 0.00125 {
                    return Err(Error("proportional distance uncertainty exceeds output tolerance; reduce motion or adjust radius".into()));
                }
                plan.insert(reference, affine(motion, pivot, *w)?);
            }
            for r in &selection.selected {
                match r {
                    Ref::Object(_) | Ref::Handle(..) => {
                        if let Ref::Handle(id, a, _) = r
                            && seed.contains(&(*id, *a))
                        {
                            continue;
                        }
                        let pivot = origins.get(r).copied().unwrap_or(ctx.pivot);
                        plan.insert(*r, affine(motion, pivot, 1.)?);
                    }
                    _ => (),
                }
            }
            let mut expected = BTreeMap::new();
            if let Motion::Move { x, y } = motion {
                for (r, capture) in &captures {
                    let (point, notice) =
                        capture.project(settings.handle_move_constraint, (x, y))?;
                    if notice.is_some() {
                        ctx.handle_notice = notice;
                    }
                    expected.insert(*r, point);
                    plan.insert(
                        *r,
                        translation(point.x - capture.point.x, point.y - capture.point.y)?,
                    );
                }
            }
            let default = affine(motion, ctx.pivot, 1.)?;
            let document = transform_document_plan(doc, &expanded, default, &plan)?;
            if operation.construction_move {
                crate::topology::validate_fixed(doc, &document, selection)?;
            }
            for (r, point) in &expected {
                if !close_point(
                    ref_point(&document, *r)?,
                    *point,
                    captures[r].comparison_scale(*point),
                ) {
                    return Err(Error(
                        "Handle pair constraints prevent this constrained Move".into(),
                    ));
                }
            }
            ctx.resolved = Some(if let Some(r) = reference {
                let point = ref_point(&document, r)?;
                Motion::Move {
                    x: point.x - captures[&r].point.x,
                    y: point.y - captures[&r].point.y,
                }
            } else {
                motion
            });
            if let Motion::Rotate { degrees } = motion {
                ctx.angles = ctx.reference.map(|reference| AngularReadout {
                    reference,
                    final_angle: (reference + degrees).rem_euclid(360.),
                    delta: degrees,
                });
            }
            Ok((document, ctx, feedback))
        })();
        match result {
            Ok((document, context, snap)) => {
                let o = self.operation.as_mut().unwrap();
                o.preview = Arc::new(document);
                o.validation_error = None;
                o.snap = snap;
                Ok(context)
            }
            Err(error) => {
                if settings.handle_move_constraint != HandleMoveConstraint::Free
                    || settings.anchor_move_constraint != AnchorMoveConstraint::Free
                {
                    self.operation.as_mut().unwrap().snap = None;
                }
                self.invalidate_preview(error.clone());
                Err(error)
            }
        }
    }
}
/// Host-owned numeric buffers with independent modal X/Y components.
#[derive(Clone, Debug, Default)]
pub struct NumericFields {
    scalar: String,
    components: [String; 2],
    active: usize,
    vector: bool,
}
impl NumericFields {
    pub fn current(&self) -> &str {
        if self.vector {
            &self.components[self.active]
        } else {
            &self.scalar
        }
    }
    pub fn push(&mut self, c: char) {
        let field = if self.vector {
            &mut self.components[self.active]
        } else {
            &mut self.scalar
        };
        if field.len() < 128 {
            field.push(c);
        }
    }
    pub fn backspace(&mut self) {
        if self.vector {
            self.components[self.active].pop();
        } else {
            self.scalar.pop();
        }
    }
    pub fn tab(&mut self) {
        if !self.vector {
            self.vector = true;
            self.components[0] = self.scalar.clone();
            self.active = 1;
        } else {
            self.active = 1 - self.active;
        }
    }
    pub fn is_empty(&self) -> bool {
        if self.vector {
            self.components.iter().all(|s| s.is_empty())
        } else {
            self.scalar.is_empty()
        }
    }
    pub fn readout(&self) -> String {
        if self.vector {
            format!(
                "X {} · Y {} · editing {}",
                self.components[0],
                self.components[1],
                if self.active == 0 { "X" } else { "Y" }
            )
        } else {
            self.scalar.clone()
        }
    }
    pub fn motion(
        &self,
        fallback: Motion,
        axis: Axis,
        map: Affine<Document, Viewport>,
    ) -> Result<Motion> {
        let kind = match fallback {
            Motion::Move { .. } => "move",
            Motion::Rotate { .. } => "rotate",
            Motion::Scale { .. } => "scale",
        };
        let parse = |text: &str, axis: Axis, default: f64| -> Result<f64> {
            match numeric(text, kind, axis, map) {
                Numeric::Empty => Ok(default),
                Numeric::Valid(v) => Ok(v),
                Numeric::Incomplete => Err(Error(
                    "Complete the numeric component before confirming".into(),
                )),
                Numeric::Invalid(e) => Err(Error(e)),
            }
        };
        if self.vector {
            match fallback {
                Motion::Move { x, y } => Ok(Motion::Move {
                    x: parse(&self.components[0], Axis::X, x)?,
                    y: parse(&self.components[1], Axis::Y, y)?,
                }),
                Motion::Scale { x, y } => Ok(Motion::Scale {
                    x: parse(&self.components[0], Axis::X, x)?,
                    y: parse(&self.components[1], Axis::Y, y)?,
                }),
                Motion::Rotate { degrees } => Ok(Motion::Rotate {
                    degrees: parse(&self.scalar, Axis::Both, degrees)?,
                }),
            }
        } else if self.scalar.is_empty() {
            Ok(fallback)
        } else {
            let value = parse(&self.scalar, axis, 0.)?;
            Ok(match fallback {
                Motion::Move { .. } => {
                    if axis == Axis::Y {
                        Motion::Move { x: 0., y: value }
                    } else {
                        Motion::Move { x: value, y: 0. }
                    }
                }
                Motion::Rotate { .. } => Motion::Rotate { degrees: value },
                Motion::Scale { .. } => Motion::Scale { x: value, y: value },
            })
        }
    }
}
