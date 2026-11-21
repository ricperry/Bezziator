// SPDX-License-Identifier: GPL-3.0-or-later
//! Live duplicated offsets reuse the refinement capture and sole Session history.
use super::*;
use crate::refinement::RefinementState;
use bezziator_core::offset::{OffsetBudget, OffsetSlots};
#[derive(Clone, Debug, Default)]
pub(super) struct OffsetState {
    slots: BTreeMap<ObjectId, OffsetSlots>,
    last_request: Option<((f64, f64, bool), Result<()>)>,
}
impl Session {
    pub fn check_offset(&self) -> Result<()> {
        if self.operation.is_some() {
            return Err(Error("Apply or cancel the active operation first".into()));
        }
        if self.current.selection.selected.is_empty() {
            return Err(Error("Select closed contours or open curve runs".into()));
        }
        validate_selection(&self.current.document, &self.current.selection)?;
        for r in &self.current.selection.selected {
            self.topology_ref(*r)?;
            if !self.current.edit_mode && !matches!(r, Ref::Object(_)) {
                return Err(Error("Object Mode offsets selected paths".into()));
            }
            if let Ref::Handle(id, a, side) = *r
                && handles::handle(
                    self.current.document.object(id)?.path.as_ref().unwrap(),
                    a,
                    side,
                )
                .is_none()
            {
                return Err(Error("Select an actual cubic handle".into()));
            }
        }
        Ok(())
    }
    pub fn begin_offset(&mut self, amount: f64, tolerance: f64, cleanup: bool) -> Result<()> {
        self.check_offset()?;
        let state = RefinementState {
            kind: RefinementKind::Offset,
            offset: Some(OffsetState::default()),
            utility: None,
            edges: BTreeMap::new(),
            subpaths: BTreeMap::new(),
            slots: Default::default(),
            ids: self.current.document.allocator().clone(),
            feedback: RefinementFeedback {
                kind: RefinementKind::Offset,
                count: 0,
                tolerance,
                changed_nodes: 0,
                sampled_deviation: 0.,
                valid: true,
                offset: amount,
                cleanup,
                removed_loops: 0,
                bevels: 0,
            },
        };
        self.operation = Some(Operation {
            reference_transform: false,
            captured: self.current.clone(),
            seed: self.current.document.clone(),
            selection: self.current.selection.clone(),
            preview: self.current.document.clone(),
            validation_error: None,
            drawing: None,
            reshape: None,
            refinement: Some(state),
            snap: None,
            construction_move: false,
            reversed_handles: BTreeSet::new(),
            relocated_refs: BTreeMap::new(),
            focus_adoption: None,
            visibility_copies: BTreeMap::new(),
        });
        if let Err(e) = self.preview_offset(amount, tolerance, cleanup) {
            self.operation = None;
            return Err(e);
        }
        Ok(())
    }
    pub fn preview_offset(&mut self, amount: f64, tolerance: f64, cleanup: bool) -> Result<()> {
        let op = self
            .operation
            .as_mut()
            .ok_or_else(|| Error("No live offset".into()))?;
        let state = op
            .refinement
            .as_mut()
            .filter(|r| r.kind == RefinementKind::Offset)
            .ok_or_else(|| Error("No live offset".into()))?;
        let request = (amount, tolerance, cleanup);
        if let Some((previous, result)) = &state.offset.as_ref().unwrap().last_request
            && *previous == request
        {
            // Incomplete native/canvas input can invalidate the retained preview
            // without changing its scalar request. Restoring that request must
            // also restore its validation state before Enter/Apply.
            op.validation_error = result.as_ref().err().cloned();
            return result.clone();
        }
        let result: Result<_> = (|| {
            let mut budget = OffsetBudget::default();
            let mut candidate = (*op.seed).clone();
            let mut selection = op.captured.selection.clone();
            selection.selected.clear();
            selection.active = None;
            let mut adoption = BTreeSet::new();
            let mut changed = 0;
            let mut deviation: f64 = 0.;
            let mut removed = 0;
            let mut bevels = 0;
            for o in op.seed.objects() {
                if !op
                    .captured
                    .selection
                    .selected
                    .iter()
                    .any(|r| r.object() == o.id)
                {
                    continue;
                }
                let (next, report) = candidate.duplicate_offset_path(
                    o.id,
                    &op.captured.selection.selected,
                    amount,
                    tolerance,
                    cleanup,
                    state
                        .offset
                        .as_mut()
                        .unwrap()
                        .slots
                        .entry(o.id)
                        .or_default(),
                    &mut state.ids,
                    &mut budget,
                )?;
                candidate = next;
                let copy = &report.copy;
                changed += copy
                    .path
                    .subpaths
                    .iter()
                    .map(|s| s.anchors.len())
                    .sum::<usize>();
                deviation = deviation.max(report.sampled_deviation);
                removed += report.removed_loops;
                bevels += report.bevels;
                if op.captured.edit_mode {
                    selection.edit_scope.insert(copy.object);
                    selection.selected.extend(
                        copy.path
                            .subpaths
                            .iter()
                            .map(|s| Ref::Subpath(copy.object, s.id)),
                    );
                } else {
                    selection.selected.insert(Ref::Object(copy.object));
                }
                if let Some(r) = op
                    .captured
                    .selection
                    .active
                    .and_then(|r| topology::copy_reference(r, copy))
                {
                    selection.active = Some(if op.captured.edit_mode {
                        r
                    } else {
                        Ref::Object(copy.object)
                    });
                }
                adoption.extend(
                    selection::items(&candidate)
                        .into_iter()
                        .map(|i| i.reference)
                        .filter(|r| r.object() == copy.object),
                );
            }
            if selection.active.is_none() {
                selection.active = selection::items(&candidate)
                    .into_iter()
                    .map(|i| i.reference)
                    .find(|r| selection.selected.contains(r));
            }
            validate_selection(&candidate, &selection)?;
            Ok((
                candidate, selection, adoption, changed, deviation, removed, bevels,
            ))
        })();
        let result = match result {
            Ok((doc, selection, adoption, changed, deviation, removed, bevels)) => {
                op.preview = Arc::new(doc);
                op.selection = selection;
                op.validation_error = None;
                op.focus_adoption = Some(adoption);
                state.feedback = RefinementFeedback {
                    kind: RefinementKind::Offset,
                    count: 0,
                    tolerance,
                    changed_nodes: changed,
                    sampled_deviation: deviation,
                    valid: true,
                    offset: amount,
                    cleanup,
                    removed_loops: removed,
                    bevels,
                };
                Ok(())
            }
            Err(e) => {
                op.validation_error = Some(e.clone());
                Err(e)
            }
        };
        state.offset.as_mut().unwrap().last_request = Some((request, result.clone()));
        result
    }
}
