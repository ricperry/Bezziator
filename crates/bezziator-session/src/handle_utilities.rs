// SPDX-License-Identifier: GPL-3.0-or-later
//! Immediate handle edits on the existing aggregate/history owner.
use crate::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandleUtility {
    MatchAngle,
    MatchLength,
    Rotate15,
}
#[derive(Clone, Copy)]
struct Target {
    anchor: Point<Local>,
    ray: Vector<Document>,
    length: f64,
}
fn close(a: Vector<Document>, b: Vector<Document>) -> bool {
    let scale = a.x.abs().max(a.y.abs()).max(b.x.abs()).max(b.y.abs());
    a == b || (a.x - b.x).abs().max((a.y - b.y).abs()) <= 128. * f64::EPSILON * scale
}
impl Session {
    fn utility_targets(&self, utility: HandleUtility) -> Result<BTreeMap<Ref, Target>> {
        if self.operation.is_some() {
            return Err(Error("Finish or cancel the current operation".into()));
        }
        if !self.current.edit_mode {
            return Err(Error("Handle utilities require Edit Mode".into()));
        }
        let mut result = BTreeMap::new();
        for reference in &self.current.selection.selected {
            let Ref::Handle(id, anchor, side) = *reference else {
                continue;
            };
            if !self.current.selection.edit_scope.contains(&id) {
                return Err(Error("Selected handle is outside Edit scope".into()));
            }
            let object = self.current.document.object(id)?;
            self.current.document.check_editable(id, true)?;
            let path = object
                .path
                .as_ref()
                .ok_or_else(|| Error("Selected path is not editable".into()))?;
            let a = path
                .anchor(anchor)
                .ok_or_else(|| Error("Stale handle anchor".into()))?
                .point;
            let p = handles::handle(path, anchor, side).ok_or_else(|| {
                Error(
                    "Select actual cubic handles; absent or line handles are not materialized"
                        .into(),
                )
            })?;
            let map = object.local_to_document;
            checked_document_point(map, a)?;
            checked_document_point(map, p)?;
            let ray = map.vector(Vector::new(p.x - a.x, p.y - a.y)?)?;
            let length = ray.x.hypot(ray.y);
            finite(&[length])?;
            result.insert(
                *reference,
                Target {
                    anchor: a,
                    ray,
                    length,
                },
            );
        }
        if result.is_empty() {
            return Err(Error("Select actual cubic handles in Edit scope".into()));
        }
        if utility != HandleUtility::Rotate15 {
            let active = self
                .current
                .selection
                .active
                .and_then(|r| result.get(&r))
                .ok_or_else(|| Error("Matching requires a selected active cubic handle".into()))?;
            if utility == HandleUtility::MatchAngle && active.length == 0. {
                return Err(Error(
                    "The active handle has no angle because it is collapsed".into(),
                ));
            }
            if utility == HandleUtility::MatchLength
                && active.length > 0.
                && result.values().any(|t| t.length == 0.)
            {
                return Err(Error(
                    "A collapsed target has no direction for a positive matched length".into(),
                ));
            }
        }
        Ok(result)
    }
    /// Shared eligibility with GTK; unrelated selected ref kinds never expand utility targets.
    pub fn check_handle_utility(&self, utility: HandleUtility) -> Result<()> {
        self.utility_targets(utility).map(|_| ())
    }
    pub fn apply_handle_utility(&mut self, utility: HandleUtility) -> Result<bool> {
        let targets = self.utility_targets(utility)?;
        let active = self
            .current
            .selection
            .active
            .and_then(|r| targets.get(&r))
            .copied();
        let mut wanted = BTreeMap::new();
        let mut moved: BTreeMap<ObjectId, BTreeMap<AnchorId, BTreeSet<Side>>> = BTreeMap::new();
        let mut paths = BTreeMap::new();
        let (sin, cos) = 15_f64.to_radians().sin_cos();
        for (reference, t) in &targets {
            let ray = match utility {
                HandleUtility::MatchAngle if t.length > 0. => {
                    let a = active.unwrap();
                    Vector::new(a.ray.x / a.length * t.length, a.ray.y / a.length * t.length)?
                }
                HandleUtility::MatchLength if active.unwrap().length == 0. => Vector::new(0., 0.)?,
                HandleUtility::MatchLength => {
                    let length = active.unwrap().length;
                    Vector::new(t.ray.x / t.length * length, t.ray.y / t.length * length)?
                }
                HandleUtility::Rotate15 => {
                    Vector::new(cos * t.ray.x - sin * t.ray.y, sin * t.ray.x + cos * t.ray.y)?
                }
                _ => t.ray,
            };
            let length = ray.x.hypot(ray.y);
            finite(&[length])?;
            let requested_length = if utility == HandleUtility::MatchLength {
                active.unwrap().length
            } else {
                t.length
            };
            let length_tolerance = 128. * f64::EPSILON * requested_length.max(length);
            if (length - requested_length).abs() > length_tolerance {
                return Err(Error(
                    "Requested handle length exceeds floating precision".into(),
                ));
            }
            if requested_length > 0. {
                let expected = match utility {
                    HandleUtility::MatchAngle => {
                        let a = active.unwrap();
                        Vector::new(a.ray.x / a.length, a.ray.y / a.length)?
                    }
                    HandleUtility::MatchLength => {
                        Vector::new(t.ray.x / t.length, t.ray.y / t.length)?
                    }
                    HandleUtility::Rotate15 => Vector::new(
                        cos * (t.ray.x / t.length) - sin * (t.ray.y / t.length),
                        sin * (t.ray.x / t.length) + cos * (t.ray.y / t.length),
                    )?,
                };
                if length == 0. || !close(Vector::new(ray.x / length, ray.y / length)?, expected) {
                    return Err(Error(
                        "Requested handle direction exceeds floating precision".into(),
                    ));
                }
            }
            wanted.insert(*reference, ray);
            if close(t.ray, ray) {
                continue;
            }
            let Ref::Handle(id, anchor, side) = *reference else {
                unreachable!()
            };
            let object = self.current.document.object(id)?;
            let map = object.local_to_document;
            let local_ray = map.inverse()?.vector(ray)?;
            let local = Point::new(t.anchor.x + local_ray.x, t.anchor.y + local_ray.y)?;
            checked_document_point(map, local)?;
            let actual = map.vector(Vector::new(local.x - t.anchor.x, local.y - t.anchor.y)?)?;
            if !close(actual, ray) {
                return Err(Error(
                    "Requested handle cannot be represented in this coordinate mapping".into(),
                ));
            }
            let path = paths
                .entry(id)
                .or_insert_with(|| object.path.clone().unwrap());
            for sub in &mut path.subpaths {
                for segment in &mut sub.segments {
                    if let SegmentKind::Cubic { first, second } = &mut segment.kind {
                        if side == Side::Outgoing && segment.start == anchor {
                            *first = local
                        }
                        if side == Side::Incoming && segment.end == anchor {
                            *second = local
                        }
                    }
                }
            }
            moved
                .entry(id)
                .or_default()
                .entry(anchor)
                .or_default()
                .insert(side);
        }
        if moved.is_empty() {
            return Ok(false);
        }
        for (id, path) in &mut paths {
            let original = self.current.document.object(*id)?.path.as_ref().unwrap();
            let edits = &moved[id];
            let mut drivers = BTreeMap::new();
            for sub in &mut path.subpaths {
                for a in &mut sub.anchors {
                    let Some(sides) = edits.get(&a.id) else {
                        continue;
                    };
                    if a.incoming == HandleMode::Automatic {
                        a.incoming = HandleMode::Aligned
                    }
                    if a.outgoing == HandleMode::Automatic {
                        a.outgoing = HandleMode::Aligned
                    }
                    if sides.contains(&Side::Incoming) && a.incoming == HandleMode::Vector {
                        a.incoming = HandleMode::Free
                    }
                    if sides.contains(&Side::Outgoing) && a.outgoing == HandleMode::Vector {
                        a.outgoing = HandleMode::Free
                    }
                    let selected = |side| targets.contains_key(&Ref::Handle(*id, a.id, side));
                    let driver = match self.current.selection.active {
                        Some(Ref::Handle(o, anchor, side))
                            if o == *id && anchor == a.id && selected(side) =>
                        {
                            side
                        }
                        _ if selected(Side::Incoming) && selected(Side::Outgoing) => Side::Incoming,
                        _ => *sides.first().unwrap(),
                    };
                    drivers.insert(a.id, driver);
                }
            }
            let frontier = handles::constraint_frontier(original, path);
            handles::regenerate_affected(path, &drivers, &frontier)?;
            // A constrained pair may move dependent controls, but must not override an explicit request.
            let object = self.current.document.object(*id)?;
            for (reference, t) in &targets {
                let Ref::Handle(o, anchor, side) = *reference else {
                    unreachable!()
                };
                if o != *id {
                    continue;
                }
                let p = handles::handle(path, anchor, side)
                    .ok_or_else(|| Error("Handle disappeared".into()))?;
                let actual = object
                    .local_to_document
                    .vector(Vector::new(p.x - t.anchor.x, p.y - t.anchor.y)?)?;
                if !close(actual, wanted[reference]) {
                    return Err(Error(
                        "Handle pair constraints prevent this handle edit".into(),
                    ));
                }
            }
            path.validate()?;
        }
        let mut document = (*self.current.document).clone();
        for (id, path) in paths {
            document = document.author_geometry(id, &path)?;
        }
        self.operation = Some(Operation {
            reference_transform: false,
            captured: self.current.clone(),
            seed: self.current.document.clone(),
            preview: Arc::new(document),
            selection: self.current.selection.clone(),
            validation_error: None,
            drawing: None,
            reshape: None,
            refinement: None,
            snap: None,
            construction_move: false,
            reversed_handles: BTreeSet::new(),
            relocated_refs: BTreeMap::new(),
            focus_adoption: None,
            visibility_copies: BTreeMap::new(),
        });
        self.confirm()
    }
}
