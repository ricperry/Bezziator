// SPDX-License-Identifier: GPL-3.0-or-later
//! Fixed-endpoint Bernstein deformation in the existing captured-start operation.
use super::*;
#[derive(Clone, Debug)]
pub(super) struct ReshapeTarget {
    reference: Ref,
    parameter: f64,
}
fn target(
    document: &SvgDocument,
    selection: &Selection,
    reference: Ref,
    parameter: f64,
) -> Result<ReshapeTarget> {
    handles::reshape_control_deltas(parameter, (0., 0.))?;
    let Ref::Segment(id, segment) = reference else {
        return Err(Error("Select segments to reshape".into()));
    };
    if !selection.edit_scope.contains(&id) {
        return Err(Error("Reshape target is outside Edit scope".into()));
    }
    document.check_editable(id, true)?;
    let object = document.object(id)?;
    object.local_to_document.inverse()?;
    let path = object.path.as_ref().unwrap();
    let segment = path
        .segment(segment)
        .ok_or_else(|| Error("Stale reshape segment".into()))?;
    match segment.kind {
        SegmentKind::Line | SegmentKind::Cubic { .. } => (),
        SegmentKind::Close => {
            return Err(Error(
                "Reshape does not convert a literal close seam; select an interior line or cubic"
                    .into(),
            ));
        }
        _ => {
            return Err(Error(
                "Reshape supports lines and cubics; convert the selected curve explicitly first"
                    .into(),
            ));
        }
    }
    // Same existing partial-edit guard as transforms, including mixed Q/A paths.
    if path.subpaths.iter().flat_map(|s| &s.segments).any(|s| {
        matches!(
            s.kind,
            SegmentKind::Quadratic { .. } | SegmentKind::Arc { .. }
        )
    }) {
        return Err(Error(
            "Partial quadratic/arc edit requires explicit conversion".into(),
        ));
    }
    for a in [segment.start, segment.end] {
        checked_document_point(object.local_to_document, path.anchor(a).unwrap().point)?;
    }
    if let SegmentKind::Cubic { first, second } = segment.kind {
        checked_document_point(object.local_to_document, first)?;
        checked_document_point(object.local_to_document, second)?;
    }
    Ok(ReshapeTarget {
        reference,
        parameter,
    })
}
fn selected_targets(session: &Session) -> Result<Vec<ReshapeTarget>> {
    if !session.edit_mode() || session.selection().selected.is_empty() {
        return Err(Error("Select segments in Edit Mode to reshape".into()));
    }
    session
        .selection()
        .selected
        .iter()
        .map(|r| target(session.document(), session.selection(), *r, 0.5))
        .collect()
}
fn close_delta(a: (f64, f64), b: (f64, f64), scale: f64) -> bool {
    let error = (a.0 - b.0).abs().max((a.1 - b.1).abs());
    scale.is_finite() && error.is_finite() && error <= 256. * f64::EPSILON * scale
}
impl Session {
    /// Availability for the explicit midpoint batch action; mixed selections do not expand.
    pub fn check_segment_reshape(&self) -> Result<()> {
        selected_targets(self).map(|_| ())
    }
    pub fn begin_selected_segment_reshape(&mut self) -> Result<()> {
        let targets = selected_targets(self)?;
        self.begin_reshape_targets(targets)
    }
    /// Direct drag captures just this picked segment and parameter, preserving the selection.
    pub fn begin_segment_reshape(&mut self, reference: Ref, parameter: f64) -> Result<()> {
        if !self.edit_mode() {
            return Err(Error("Segment reshape requires Edit Mode".into()));
        }
        let target = target(self.document(), self.selection(), reference, parameter)?;
        self.begin_reshape_targets(vec![target])
    }
    fn begin_reshape_targets(&mut self, targets: Vec<ReshapeTarget>) -> Result<()> {
        if self.operation.is_some() {
            return Err(Error("Operation already active".into()));
        }
        self.operation = Some(Operation {
            reference_transform: false,
            captured: self.current.clone(),
            seed: self.current.document.clone(),
            selection: self.current.selection.clone(),
            preview: self.current.document.clone(),
            validation_error: None,
            drawing: None,
            reshape: Some(targets),
            refinement: None,
            snap: None,
            construction_move: false,
            reversed_handles: BTreeSet::new(),
            relocated_refs: BTreeMap::new(),
            focus_adoption: None,
            visibility_copies: BTreeMap::new(),
        });
        Ok(())
    }
    /// Returns the achieved displacement of the first grabbed point for the modal readout.
    /// All targets use the same requested document displacement, with no snapping/influence.
    pub fn preview_segment_reshape(&mut self, x: f64, y: f64) -> Result<(f64, f64)> {
        let operation = self
            .operation
            .as_ref()
            .ok_or_else(|| Error("No active segment reshape".into()))?;
        let result = (|| {
            let targets = operation
                .reshape
                .as_ref()
                .ok_or_else(|| Error("Segment reshape is not active".into()))?;
            finite(&[x, y])?;
            if x == 0. && y == 0. {
                return Ok((operation.seed.clone(), (0., 0.)));
            }
            let mut materialized = (*operation.seed).clone();
            let mut paths = BTreeMap::new();
            for t in targets {
                let Ref::Segment(id, sid) = t.reference else {
                    unreachable!()
                };
                let path = paths
                    .entry(id)
                    .or_insert_with(|| operation.seed.object(id).unwrap().path.clone().unwrap());
                let seg = path.segment(sid).unwrap();
                if matches!(seg.kind, SegmentKind::Line) {
                    let sides = BTreeMap::from([
                        (seg.start, BTreeSet::from([Side::Outgoing])),
                        (seg.end, BTreeSet::from([Side::Incoming])),
                    ]);
                    handles::materialize_lines(path, &sides)?;
                }
            }
            for (id, path) in paths {
                if operation.seed.object(id)?.path.as_ref() != Some(&path) {
                    materialized = materialized.author_geometry(id, &path)?;
                }
            }
            let mut selection = Selection {
                edit_scope: operation.selection.edit_scope.clone(),
                ..Default::default()
            };
            let mut plan = BTreeMap::new();
            let mut requests = Vec::new();
            for t in targets {
                let Ref::Segment(id, sid) = t.reference else {
                    unreachable!()
                };
                let object = materialized.object(id)?;
                let path = object.path.as_ref().unwrap();
                let segment = path.segment(sid).unwrap();
                let SegmentKind::Cubic { first, second } = segment.kind else {
                    unreachable!()
                };
                let deltas = handles::reshape_control_deltas(t.parameter, (x, y))?;
                let controls = [
                    checked_document_point(object.local_to_document, first)?,
                    checked_document_point(object.local_to_document, second)?,
                ];
                let refs = [
                    Ref::Handle(id, segment.start, Side::Outgoing),
                    Ref::Handle(id, segment.end, Side::Incoming),
                ];
                for (i, r) in refs.into_iter().enumerate() {
                    selection.selected.insert(r);
                    plan.insert(r, translation(deltas[i].0, deltas[i].1)?);
                }
                let b1 = 3. * (1. - t.parameter) * (1. - t.parameter) * t.parameter;
                let b2 = 3. * (1. - t.parameter) * t.parameter * t.parameter;
                requests.push((refs, controls, deltas, [b1, b2]));
            }
            selection.active = operation
                .selection
                .active
                .filter(|r| selection.selected.contains(r));
            let document =
                transform_document_plan(&materialized, &selection, Affine::identity(), &plan)?;
            let mut achieved = (0., 0.);
            for (index, (refs, controls, deltas, b)) in requests.into_iter().enumerate() {
                let mut displacements = [(0., 0.); 2];
                for (i, r) in refs.into_iter().enumerate() {
                    let Ref::Handle(id, a, side) = r else {
                        unreachable!()
                    };
                    let object = document.object(id)?;
                    let path = object.path.as_ref().unwrap();
                    let actual = checked_document_point(
                        object.local_to_document,
                        handles::handle(path, a, side).unwrap(),
                    )?;
                    let moved = (actual.x - controls[i].x, actual.y - controls[i].y);
                    let anchor = checked_document_point(
                        object.local_to_document,
                        path.anchor(a).unwrap().point,
                    )?;
                    let scale = (controls[i].x - anchor.x)
                        .hypot(controls[i].y - anchor.y)
                        .max(deltas[i].0.hypot(deltas[i].1));
                    if !close_delta(moved, deltas[i], scale) {
                        return Err(Error(
                            "Handle pair constraints or coordinate precision prevent this reshape"
                                .into(),
                        ));
                    }
                    displacements[i] = moved;
                }
                let delta = (
                    b[0] * displacements[0].0 + b[1] * displacements[1].0,
                    b[0] * displacements[0].1 + b[1] * displacements[1].1,
                );
                if !close_delta(delta, (x, y), x.hypot(y)) {
                    return Err(Error(
                        "Reshape cannot represent the requested displacement".into(),
                    ));
                }
                if index == 0 {
                    achieved = delta;
                }
            }
            Ok((Arc::new(document), achieved))
        })();
        match result {
            Ok((document, delta)) => {
                let op = self.operation.as_mut().unwrap();
                op.preview = document;
                op.validation_error = None;
                Ok(delta)
            }
            Err(error) => {
                self.invalidate_preview(error.clone());
                Err(error)
            }
        }
    }
}
