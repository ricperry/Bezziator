// SPDX-License-Identifier: GPL-3.0-or-later
//! Immutable review plan, stale rejection and one shared history transaction.
use super::*;
pub struct ArcConversionPlan {
    captured: Snapshot,
    candidate: Arc<SvgDocument>,
    session: u64,
    nonce: u64,
    pub report: bezziator_svg::ArcConversionReport,
}
impl Session {
    pub fn prepare_arc_conversion(&self, tolerance: f64) -> Result<ArcConversionPlan> {
        if self.operation.is_some() || self.current.selection.selected.is_empty() {
            return Err(Error(
                "Select owning paths and finish the current operation before arc conversion".into(),
            ));
        }
        let targets = self
            .current
            .selection
            .selected
            .iter()
            .map(|r| r.object())
            .collect::<BTreeSet<_>>();
        let mut candidate = (*self.current.document).clone();
        let mut report = bezziator_svg::ArcConversionReport::default();
        for id in targets {
            if !self.is_ref_visible(Ref::Object(id))
                || self.current.edit_mode && !self.current.selection.edit_scope.contains(&id)
            {
                return Err(Error("Arc target is hidden or outside Edit scope".into()));
            }
            let (next, change) = candidate.convert_path_arcs(id, tolerance)?;
            report.arcs += change.arcs;
            report.cubics += change.cubics;
            report.paths += change.paths;
            report.document_bound = report.document_bound.max(change.document_bound);
            if report.cubics > 32768 {
                return Err(Error(
                    "Arc conversion transaction exceeds 32768 cubics".into(),
                ));
            }
            candidate = next;
        }
        Ok(ArcConversionPlan {
            captured: self.current.clone(),
            candidate: Arc::new(candidate),
            session: self.id,
            nonce: self.state_nonce,
            report,
        })
    }
    pub fn commit_arc_conversion(&mut self, plan: ArcConversionPlan) -> Result<bool> {
        if self.operation.is_some()
            || self.id != plan.session
            || self.state_nonce != plan.nonce
            || !Arc::ptr_eq(&self.current, &plan.captured)
        {
            return Err(Error("Arc conversion plan is stale; prepare again".into()));
        }
        if plan.report.arcs == 0 {
            return Ok(false);
        }
        self.operation = Some(Operation {
            reference_transform: false,
            captured: self.current.clone(),
            seed: self.current.document.clone(),
            selection: self.current.selection.clone(),
            preview: plan.candidate,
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
