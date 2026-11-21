// SPDX-License-Identifier: GPL-3.0-or-later
//! Instant batch topology operations on the existing single transaction owner.
use super::*;
#[derive(Clone, Debug, Default)]
pub struct PathEditReport {
    pub changed: bool,
    pub paths: usize,
    pub sampled_deviation: f64,
    pub fitted_spans: usize,
}
impl Session {
    pub fn check_path_edit(&self, action: PathEdit) -> Result<()> {
        if self.operation.is_some() {
            return Err(Error("Finish or cancel the current operation first".into()));
        }
        if self.current.selection.selected.is_empty() {
            return Err(Error("Select paths or editable elements first".into()));
        }
        validate_selection(&self.current.document, &self.current.selection)?;
        if !self.current.edit_mode
            && !matches!(
                action,
                PathEdit::DeleteSelection
                    | PathEdit::DeletePaths
                    | PathEdit::Open
                    | PathEdit::Close
                    | PathEdit::Reverse
            )
        {
            return Err(Error("This command needs Edit Mode".into()));
        }
        let mut relevant = false;
        for r in &self.current.selection.selected {
            let whole = action == PathEdit::DeletePaths
                || action == PathEdit::DeleteSelection
                    && self
                        .current
                        .selection
                        .selected
                        .contains(&Ref::Object(r.object()));
            if !self.is_ref_visible(if whole { Ref::Object(r.object()) } else { *r }) {
                return Err(Error("Topology target is hidden or outside focus".into()));
            }
            if self.current.edit_mode && !self.current.selection.edit_scope.contains(&r.object()) {
                return Err(Error("Topology target is outside Edit scope".into()));
            }
            self.current.document.check_editable(r.object(), !whole)?;
            if whole {
                relevant = true;
                continue;
            }
            let object = self.current.document.object(r.object())?;
            object.local_to_document.inverse()?;
            let path = object
                .path
                .as_ref()
                .ok_or_else(|| Error("Topology needs a parsed path".into()))?;
            if let Ref::Handle(_, a, side) = *r
                && handles::handle(path, a, side).is_none()
            {
                return Err(Error(
                    "Select actual cubic handles; absent handles are not topology targets".into(),
                ));
            }
            relevant |= match action {
                PathEdit::DeleteNodes => matches!(r, Ref::Anchor(..)),
                PathEdit::DeleteSegments => matches!(r, Ref::Segment(..)),
                PathEdit::CollapseHandles => match *r {
                    Ref::Handle(_, a, side) => handles::handle(path, a, side).is_some(),
                    Ref::Anchor(_, a) => [Side::Incoming, Side::Outgoing]
                        .iter()
                        .any(|s| handles::handle(path, a, *s).is_some()),
                    Ref::Segment(_, s) => path
                        .segment(s)
                        .is_some_and(|s| matches!(s.kind, SegmentKind::Cubic { .. })),
                    _ => path.subpaths.iter().any(|s| {
                        s.segments
                            .iter()
                            .any(|e| matches!(e.kind, SegmentKind::Cubic { .. }))
                    }),
                },
                _ => true,
            };
        }
        if !relevant {
            return Err(Error("No selected targets for this operation".into()));
        }
        Ok(())
    }
    /// Zero tolerance uses max(0.01 document units, 10% of each affected span length).
    pub fn apply_path_edit(&mut self, action: PathEdit, tolerance: f64) -> Result<PathEditReport> {
        self.check_path_edit(action)?;
        finite(&[tolerance])?;
        if tolerance < 0. {
            return Err(Error("Fit tolerance must be nonnegative".into()));
        }
        let selected = &self.current.selection.selected;
        let objects = selected.iter().map(|r| r.object()).collect::<BTreeSet<_>>();
        let remove = objects
            .iter()
            .filter(|id| {
                action == PathEdit::DeletePaths
                    || action == PathEdit::DeleteSelection && selected.contains(&Ref::Object(**id))
            })
            .copied()
            .collect::<BTreeSet<_>>();
        let mut candidate = self.current.document.remove_paths(&remove)?;
        let mut report = PathEditReport::default();
        let mut reversed = BTreeSet::new();
        let mut redirects = BTreeMap::new();
        for o in self
            .current
            .document
            .objects()
            .iter()
            .filter(|o| objects.contains(&o.id) && !remove.contains(&o.id))
        {
            let (next, result) = candidate.edit_path_topology(
                o.id,
                selected,
                self.current.selection.active,
                action,
                tolerance,
            )?;
            if next.source() != candidate.source() {
                report.paths += 1;
            }
            if matches!(action, PathEdit::Open | PathEdit::Close) {
                for old in &o.path.as_ref().unwrap().subpaths {
                    let Some(new) = result.path.subpaths.iter().find(|s| s.id == old.id) else {
                        continue;
                    };
                    let first = old.anchors[0].id;
                    if old.closed && !new.closed && new.anchors.len() == old.anchors.len() + 1 {
                        let last = new.anchors.last().unwrap().id;
                        redirects.insert(
                            Ref::Handle(o.id, first, Side::Incoming),
                            Ref::Handle(o.id, last, Side::Incoming),
                        );
                    } else if !old.closed
                        && new.closed
                        && new.anchors.len() + 1 == old.anchors.len()
                    {
                        let last = old.anchors.last().unwrap().id;
                        redirects.insert(Ref::Anchor(o.id, last), Ref::Anchor(o.id, first));
                        redirects.insert(
                            Ref::Handle(o.id, last, Side::Incoming),
                            Ref::Handle(o.id, first, Side::Incoming),
                        );
                    }
                }
            }
            candidate = next;
            report.fitted_spans += result.fitted_spans;
            report.sampled_deviation = report.sampled_deviation.max(result.sampled_deviation);
            reversed.extend(result.reversed.iter().map(|a| (o.id, *a)));
        }
        report.paths += remove.len();
        if candidate.source() == self.current.document.source() {
            return Ok(report);
        }
        let swap = |r| match r {
            Ref::Handle(o, a, s) if reversed.contains(&(o, a)) => Ref::Handle(
                o,
                a,
                if s == Side::Incoming {
                    Side::Outgoing
                } else {
                    Side::Incoming
                },
            ),
            _ => r,
        };
        let known = crate::selection::items(&candidate)
            .iter()
            .map(|i| i.reference)
            .collect::<BTreeSet<_>>();
        let mut selection = self.current.selection.clone();
        selection.selected = selection
            .selected
            .into_iter()
            .map(swap)
            .map(|r| redirects.get(&r).copied().unwrap_or(r))
            .filter(|r| known.contains(r))
            .collect();
        selection.active = selection
            .active
            .map(swap)
            .map(|r| redirects.get(&r).copied().unwrap_or(r))
            .filter(|r| known.contains(r));
        selection
            .edit_scope
            .retain(|id| candidate.object(*id).is_ok());
        let candidate = Arc::new(candidate);
        self.operation = Some(Operation {
            reference_transform: false,
            captured: self.current.clone(),
            seed: self.current.document.clone(),
            selection,
            preview: candidate,
            validation_error: None,
            drawing: None,
            reshape: None,
            refinement: None,
            snap: None,
            construction_move: false,
            reversed_handles: reversed,
            relocated_refs: BTreeMap::new(),
            focus_adoption: None,
            visibility_copies: BTreeMap::new(),
        });
        report.changed = self.confirm()?;
        Ok(report)
    }
}
