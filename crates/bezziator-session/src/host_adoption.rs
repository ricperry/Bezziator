// SPDX-License-Identifier: GPL-3.0-or-later
//! Path-level retirement of stale private semantics; no renderer or host state owns the candidate.
use crate::*;
#[derive(Clone, Debug, Default)]
pub struct HostAdoptionReport {
    pub paths: usize,
    pub nodes: usize,
    pub archived_bytes: usize,
    pub retained_archives: usize,
    pub authoritative_paths: usize,
    pub remaining_foreign: usize,
    pub details: Vec<bezziator_svg::HostAdoption>,
}
#[derive(Clone, Debug)]
pub struct HostAdoptionPlan {
    session: u64,
    nonce: u64,
    captured: Snapshot,
    candidate: Arc<SvgDocument>,
    pub report: HostAdoptionReport,
}
impl HostAdoptionPlan {
    pub fn changed(&self) -> bool {
        self.candidate.source() != self.captured.document.source()
    }
}
impl Session {
    pub fn prepare_adopt_host_state(&self) -> Result<HostAdoptionPlan> {
        if self.operation.is_some() {
            return Err(Error("cancel current operation before adoption".into()));
        }
        let mut targets = BTreeSet::new();
        for r in &self.current.selection.selected {
            if self.current.edit_mode {
                if !self.current.selection.edit_scope.contains(&r.object()) {
                    return Err(Error(
                        "adoption requires selected paths in Edit scope".into(),
                    ));
                }
            } else if !matches!(r, Ref::Object(_)) {
                return Err(Error("select paths in Object Mode".into()));
            }
            targets.insert(r.object());
        }
        if targets.is_empty() {
            return Err(Error("select paths with stale private state".into()));
        }
        let (candidate, details) = self.current.document.adopt_host_state(&targets)?;
        let objects = self
            .current
            .document
            .objects()
            .iter()
            .map(|o| (o.id, o))
            .collect::<BTreeMap<_, _>>();
        let report = HostAdoptionReport {
            paths: details.len(),
            nodes: details
                .iter()
                .map(|d| {
                    objects[&d.object]
                        .path
                        .as_ref()
                        .unwrap()
                        .subpaths
                        .iter()
                        .map(|s| s.anchors.len())
                        .sum::<usize>()
                })
                .sum(),
            archived_bytes: details.iter().map(|d| d.retired_raw_bytes).sum(),
            retained_archives: details.iter().map(|d| d.retained_archives).sum(),
            authoritative_paths: details.iter().filter(|d| d.authored).count(),
            remaining_foreign: details.iter().map(|d| d.remaining_foreign).sum(),
            details,
        };
        Ok(HostAdoptionPlan {
            session: self.id,
            nonce: self.state_nonce,
            captured: self.current.clone(),
            candidate: Arc::new(candidate),
            report,
        })
    }
    pub fn commit_adopt_host_state(&mut self, plan: HostAdoptionPlan) -> Result<bool> {
        if self.id != plan.session
            || self.state_nonce != plan.nonce
            || self.current != plan.captured
            || self.operation.is_some()
        {
            return Err(Error("adoption plan is stale; prepare again".into()));
        }
        if !plan.changed() {
            return Ok(false);
        }
        self.operation = Some(Operation {
            reference_transform: false,
            captured: self.current.clone(),
            seed: self.current.document.clone(),
            preview: plan.candidate,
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
