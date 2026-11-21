// SPDX-License-Identifier: GPL-3.0-or-later
//! Consuming immutable worker requests/plans; one Session history remains authoritative.
use crate::*;
use bezziator_svg::{ConversionCancel, ConversionControl, QuadraticProposal};
use std::time::Instant;
#[derive(Clone, Debug)]
pub struct QuadraticDetails(Arc<QuadraticProposal>);
impl std::ops::Deref for QuadraticDetails {
    type Target = QuadraticProposal;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
pub struct QuadraticRequest {
    session: u64,
    nonce: u64,
    captured: Snapshot,
    epsilon: f64,
}
pub struct QuadraticPlan {
    session: u64,
    nonce: u64,
    captured: Snapshot,
    candidate: Option<Arc<SvgDocument>>,
    selection: Selection,
    cancel: ConversionCancel,
    proposal: Arc<QuadraticProposal>,
}
impl QuadraticPlan {
    pub fn changed(&self) -> bool {
        self.candidate.is_some()
    }
    pub fn proposal(&self) -> &QuadraticProposal {
        &self.proposal
    }
    pub fn details(&self) -> QuadraticDetails {
        QuadraticDetails(self.proposal.clone())
    }
}
#[derive(Clone, Debug)]
pub struct QuadraticReceipt {
    session: u64,
    before_revision: Revision,
    revision: Revision,
    proposal: Arc<QuadraticProposal>,
    document: Arc<SvgDocument>,
}
impl QuadraticReceipt {
    pub fn session(&self) -> u64 {
        self.session
    }
    pub fn before_revision(&self) -> Revision {
        self.before_revision
    }
    pub fn revision(&self) -> Revision {
        self.revision
    }
    pub fn proposal(&self) -> &QuadraticProposal {
        &self.proposal
    }
    pub fn details(&self) -> QuadraticDetails {
        QuadraticDetails(self.proposal.clone())
    }
}
impl QuadraticRequest {
    pub fn compute(self, cancel: ConversionCancel, deadline: Instant) -> Result<QuadraticPlan> {
        let control = ConversionControl {
            cancel: cancel.clone(),
            deadline,
        };
        control.check()?;
        let captured_refs = self
            .captured
            .selection
            .selected
            .len()
            .checked_add(self.captured.selection.edit_scope.len())
            .and_then(|n| n.checked_add(usize::from(self.captured.selection.active.is_some())))
            .ok_or_else(|| Error("capture accounting overflow".into()))?;
        bezziator_svg::QuadraticResources::admit_capture(captured_refs)?;
        let mut targets = BTreeSet::new();
        for r in &self.captured.selection.selected {
            control.check()?;
            if self.captured.edit_mode {
                if !self.captured.selection.edit_scope.contains(&r.object()) {
                    return Err(Error(
                        "quadratic conversion requires selected Edit scope".into(),
                    ));
                }
            } else if !matches!(r, Ref::Object(_)) {
                return Err(Error("select paths in Object Mode".into()));
            }
            targets.insert(r.object());
        }
        let result = self.captured.document.convert_quadratics(
            &targets,
            self.epsilon,
            &control,
            captured_refs,
        )?;
        control.check()?;
        let selection = self.captured.selection.clone();
        Ok(QuadraticPlan {
            session: self.session,
            nonce: self.nonce,
            captured: self.captured,
            candidate: result.document.map(Arc::new),
            selection,
            cancel,
            proposal: Arc::new(result.proposal),
        })
    }
}
impl Session {
    /// O(1) capture. Traversal, hashes, cloned selection and source preparation stay on the worker.
    pub fn capture_quadratic_conversion(&self, epsilon: f64) -> Result<QuadraticRequest> {
        finite(&[epsilon])?;
        if epsilon <= 0. || epsilon / 8. == 0. {
            return Err(Error("positive conversion epsilon required".into()));
        }
        if self.operation.is_some() {
            return Err(Error("cancel active operation before conversion".into()));
        }
        if self.current.selection.selected.is_empty() {
            return Err(Error("select paths or Edit elements for conversion".into()));
        }
        Ok(QuadraticRequest {
            session: self.id,
            nonce: self.state_nonce,
            captured: self.current.clone(),
            epsilon,
        })
    }
    pub fn validate_quadratic_plan(&self, plan: &QuadraticPlan) -> Result<()> {
        if self.id != plan.session
            || self.state_nonce != plan.nonce
            || self.operation.is_some()
            || !Arc::ptr_eq(&self.current, &plan.captured)
            || !Arc::ptr_eq(&self.current.document, &plan.captured.document)
            || plan.cancel.is_cancelled()
        {
            return Err(Error(
                "quadratic plan stale or canceled; prepare again".into(),
            ));
        }
        Ok(())
    }
    pub fn commit_quadratic_conversion(&mut self, plan: QuadraticPlan) -> Result<bool> {
        self.validate_quadratic_plan(&plan)?;
        let Some(candidate) = plan.candidate else {
            return Ok(false);
        };
        self.next_revision
            .checked_add(1)
            .ok_or_else(|| Error("revision space exhausted".into()))?;
        let before_revision = self.current.revision;
        let document = candidate.clone();
        self.operation = Some(Operation {
            reference_transform: false,
            captured: self.current.clone(),
            seed: self.current.document.clone(),
            preview: candidate,
            selection: plan.selection,
            validation_error: None,
            drawing: None,
            snap: None,
            construction_move: false,
            reversed_handles: BTreeSet::new(),
            relocated_refs: BTreeMap::new(),
            focus_adoption: None,
            visibility_copies: BTreeMap::new(),
            reshape: None,
            refinement: None,
        });
        self.publish_operation()?;
        self.last_quadratic = Some(QuadraticReceipt {
            session: self.id,
            before_revision,
            revision: self.current.revision,
            proposal: plan.proposal,
            document,
        });
        Ok(true)
    }
    /// Authenticated current-source linkage without hashing/deep source equality on GTK.
    pub fn current_quadratic_receipt(&self) -> Option<&QuadraticReceipt> {
        self.last_quadratic.as_ref().filter(|r| {
            r.session == self.id
                && r.revision == self.current.revision
                && Arc::ptr_eq(&r.document, &self.current.document)
        })
    }
}
