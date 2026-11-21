// SPDX-License-Identifier: GPL-3.0-or-later
//! Live captured-start refinement shares the sole Session operation/history owner.
use super::*;
use bezziator_core::refinement::{SimplifyBudget, SubdivisionSlots, grow_slots};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefinementKind {
    Subdivide,
    Simplify,
    Offset,
    Utility,
}
#[derive(Clone, Debug)]
pub struct RefinementFeedback {
    pub kind: RefinementKind,
    pub count: usize,
    pub tolerance: f64,
    pub changed_nodes: usize,
    pub sampled_deviation: f64,
    pub valid: bool,
    pub offset: f64,
    pub cleanup: bool,
    pub removed_loops: usize,
    pub bevels: usize,
}
#[derive(Clone, Debug)]
pub(super) struct RefinementState {
    pub(super) utility: Option<crate::utilities::UtilityState>,
    pub(super) offset: Option<crate::offset::OffsetState>,
    pub(super) kind: RefinementKind,
    pub(super) edges: BTreeMap<ObjectId, BTreeSet<SegmentId>>,
    pub(super) subpaths: BTreeMap<ObjectId, BTreeSet<SubpathId>>,
    pub(super) slots: SubdivisionSlots,
    pub(super) ids: IdAllocator,
    pub(super) feedback: RefinementFeedback,
}
impl Session {
    pub fn refinement_feedback(&self) -> Option<RefinementFeedback> {
        self.operation
            .as_ref()
            .and_then(|o| o.refinement.as_ref())
            .map(|r| {
                let mut f = r.feedback.clone();
                f.valid = self.operation.as_ref().unwrap().validation_error.is_none();
                f
            })
    }
    pub fn check_refinement(&self, kind: RefinementKind) -> Result<()> {
        self.refinement_targets(kind).map(|_| ())
    }
    fn refinement_targets(&self, kind: RefinementKind) -> Result<RefinementState> {
        if matches!(kind, RefinementKind::Offset | RefinementKind::Utility) {
            return Err(Error("Use the offset drawing API".into()));
        }
        if self.operation.is_some() {
            return Err(Error("Apply or cancel the active operation first".into()));
        }
        if self.current.selection.selected.is_empty() {
            return Err(Error("Select curves, nodes or paths to refine".into()));
        }
        validate_selection(&self.current.document, &self.current.selection)?;
        let selected = &self.current.selection.selected;
        for r in selected {
            self.topology_ref(*r)?;
        }
        let mut edges = BTreeMap::new();
        let mut subpaths = BTreeMap::new();
        for o in self.current.document.objects() {
            if !selected.iter().any(|r| r.object() == o.id) {
                continue;
            }
            let path = o.path.as_ref().unwrap();
            for sub in &path.subpaths {
                let whole = selected.contains(&Ref::Object(o.id))
                    || selected.contains(&Ref::Subpath(o.id, sub.id));
                let owned = whole
                    || selected.iter().any(|r| match *r {
                        Ref::Anchor(id, a) | Ref::Handle(id, a, _) => {
                            id == o.id && sub.anchors.iter().any(|n| n.id == a)
                        }
                        Ref::Segment(id, e) => id == o.id && sub.segments.iter().any(|s| s.id == e),
                        _ => false,
                    });
                if kind == RefinementKind::Simplify && owned {
                    subpaths
                        .entry(o.id)
                        .or_insert_with(BTreeSet::new)
                        .insert(sub.id);
                }
                for e in &sub.segments {
                    if whole
                        || selected.contains(&Ref::Segment(o.id, e.id))
                        || selected.contains(&Ref::Anchor(o.id, e.start))
                            && selected.contains(&Ref::Anchor(o.id, e.end))
                    {
                        edges.entry(o.id).or_insert_with(BTreeSet::new).insert(e.id);
                    }
                }
            }
            if kind == RefinementKind::Subdivide {
                for r in selected.iter().filter(|r| r.object() == o.id) {
                    let Ref::Handle(_, a, side) = *r else {
                        continue;
                    };
                    if handles::handle(path, a, side).is_none()
                        || !(selected.contains(&Ref::Anchor(o.id, a))
                            || selected.contains(&Ref::Object(o.id))
                            || path.subpaths.iter().any(|s| {
                                selected.contains(&Ref::Subpath(o.id, s.id))
                                    && s.anchors.iter().any(|n| n.id == a)
                            })
                            || path.subpaths.iter().flat_map(|s| &s.segments).any(|e| {
                                selected.contains(&Ref::Segment(o.id, e.id))
                                    && if side == Side::Incoming {
                                        e.end == a
                                    } else {
                                        e.start == a
                                    }
                            }))
                    {
                        return Err(Error(
                            "Subdivision handles need selected owning nodes or curves".into(),
                        ));
                    }
                }
            }
        }
        if kind == RefinementKind::Subdivide && edges.values().all(BTreeSet::is_empty) {
            return Err(Error("Select segments or both endpoint nodes".into()));
        }
        if kind == RefinementKind::Simplify && subpaths.is_empty() {
            return Err(Error("Select subpaths to simplify".into()));
        }
        Ok(RefinementState {
            offset: None,
            utility: None,
            kind,
            edges,
            subpaths,
            slots: SubdivisionSlots::new(),
            ids: self.current.document.allocator().clone(),
            feedback: RefinementFeedback {
                kind,
                count: 1,
                tolerance: 1.,
                changed_nodes: 0,
                sampled_deviation: 0.,
                valid: true,
                offset: 0.,
                cleanup: false,
                removed_loops: 0,
                bevels: 0,
            },
        })
    }
    pub fn begin_refinement(
        &mut self,
        kind: RefinementKind,
        count: usize,
        tolerance: f64,
    ) -> Result<()> {
        let state = self.refinement_targets(kind)?;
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
        if let Err(e) = self.preview_refinement(count, tolerance) {
            self.operation = None;
            return Err(e);
        }
        Ok(())
    }
    pub fn preview_refinement(&mut self, count: usize, tolerance: f64) -> Result<()> {
        let excluded = self.visibility_exclusions();
        let op = self
            .operation
            .as_mut()
            .ok_or_else(|| Error("No live refinement".into()))?;
        let state = op
            .refinement
            .as_mut()
            .ok_or_else(|| Error("No live refinement".into()))?;
        if matches!(state.kind, RefinementKind::Offset | RefinementKind::Utility) {
            return Err(Error("Use preview_offset for this operation".into()));
        }
        let result = (|| {
            finite(&[tolerance])?;
            if tolerance < 0. {
                return Err(Error("Simplify tolerance must be nonnegative".into()));
            }
            let mut candidate = (*op.seed).clone();
            let mut selection = op.captured.selection.clone();
            let mut changed = 0;
            let mut deviation: f64 = 0.;
            let mut adoption = BTreeSet::new();
            if state.kind == RefinementKind::Subdivide {
                let edge_order = op
                    .seed
                    .objects()
                    .iter()
                    .flat_map(|o| {
                        o.path
                            .iter()
                            .flat_map(|p| &p.subpaths)
                            .flat_map(|s| &s.segments)
                            .filter(|e| state.edges.get(&o.id).is_some_and(|v| v.contains(&e.id)))
                            .map(|e| e.id)
                    })
                    .collect::<Vec<_>>();
                grow_slots(&edge_order, count, &mut state.slots, &mut state.ids)?;
                // Retain unrelated and original endpoint refs; add every child.
                for o in op.seed.objects() {
                    let Some(edges) = state.edges.get(&o.id) else {
                        continue;
                    };
                    candidate = candidate.subdivide_path(o.id, edges, count, &state.slots)?;
                    let path = candidate.object(o.id)?.path.as_ref().unwrap();
                    for sub in &path.subpaths {
                        for edge in &sub.segments {
                            if edges.contains(&edge.id)
                                || edges
                                    .iter()
                                    .any(|id| state.slots[id].children[..count].contains(&edge.id))
                            {
                                selection.selected.insert(Ref::Segment(o.id, edge.id));
                                if edges.iter().any(|id| {
                                    state.slots[id].children[..count].contains(&edge.id)
                                        && !excluded.contains(&Ref::Segment(o.id, *id))
                                }) {
                                    adoption.insert(Ref::Segment(o.id, edge.id));
                                }
                            }
                        }
                    }
                    for edge in edges {
                        for a in &state.slots[edge].nodes[..count] {
                            let r = Ref::Anchor(o.id, *a);
                            selection.selected.insert(r);
                            if !excluded.contains(&Ref::Segment(o.id, *edge)) {
                                adoption.insert(r);
                            }
                            for side in [Side::Incoming, Side::Outgoing] {
                                if handles::handle(path, *a, side).is_some()
                                    && !excluded.contains(&Ref::Segment(o.id, *edge))
                                {
                                    adoption.insert(Ref::Handle(o.id, *a, side));
                                }
                            }
                        }
                    }
                    changed += edges.len() * count;
                }
            } else {
                let mut budget = SimplifyBudget::default();
                for o in op.seed.objects() {
                    let Some(subs) = state.subpaths.get(&o.id) else {
                        continue;
                    };
                    let (next, report) =
                        candidate.simplify_path(o.id, subs, tolerance, &mut budget)?;
                    candidate = next;
                    changed += report.removed;
                    deviation = deviation.max(report.sampled_deviation);
                    if report.removed > 0 {
                        selection.selected.retain(|r| {
                            r.object() != o.id
                                || !ref_in_subpaths(
                                    op.seed.object(o.id).unwrap().path.as_ref().unwrap(),
                                    *r,
                                    subs,
                                )
                        });
                        if op.captured.edit_mode {
                            selection
                                .selected
                                .extend(subs.iter().map(|id| Ref::Subpath(o.id, *id)));
                        } else {
                            selection.selected.insert(Ref::Object(o.id));
                        }
                    }
                }
            }
            if changed == 0 {
                candidate = (*op.seed).clone();
                selection = op.captured.selection.clone();
            }
            if !op.captured.edit_mode {
                selection = op.captured.selection.clone();
            }
            if !selection
                .active
                .is_some_and(|r| selection.selected.contains(&r))
            {
                selection.active = selection::items(&candidate)
                    .into_iter()
                    .map(|i| i.reference)
                    .find(|r| selection.selected.contains(r));
            }
            validate_selection(&candidate, &selection)?;
            Ok((candidate, selection, changed, deviation, adoption))
        })();
        match result {
            Ok((doc, selection, changed, deviation, adoption)) => {
                op.preview = Arc::new(doc);
                op.selection = selection;
                op.validation_error = None;
                op.focus_adoption = Some(adoption);
                // Normalize captured Segment/Subpath focus roots to their original
                // physical leaves before topology changes their descendant expansion.
                if op.captured.edit_mode && changed > 0 {
                    op.relocated_refs = selection::items(&op.seed)
                        .into_iter()
                        .filter(|i| !matches!(i.reference, Ref::Object(_) | Ref::Subpath(..)))
                        .map(|i| (i.reference, i.reference))
                        .collect();
                } else {
                    op.relocated_refs.clear();
                }
                state.feedback = RefinementFeedback {
                    kind: state.kind,
                    count,
                    tolerance,
                    changed_nodes: changed,
                    sampled_deviation: deviation,
                    valid: true,
                    offset: 0.,
                    cleanup: false,
                    removed_loops: 0,
                    bevels: 0,
                };
                Ok(())
            }
            Err(e) => {
                op.validation_error = Some(e.clone());
                Err(e)
            }
        }
    }
}
fn ref_in_subpaths(path: &Path, r: Ref, subs: &BTreeSet<SubpathId>) -> bool {
    path.subpaths
        .iter()
        .filter(|s| subs.contains(&s.id))
        .any(|s| match r {
            Ref::Object(_) => true,
            Ref::Subpath(_, id) => s.id == id,
            Ref::Anchor(_, id) | Ref::Handle(_, id, _) => s.anchors.iter().any(|a| a.id == id),
            Ref::Segment(_, id) => s.segments.iter().any(|e| e.id == id),
        })
}
