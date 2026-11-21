// SPDX-License-Identifier: GPL-3.0-or-later
//! Split, Rip and Separate use the existing topology seed and sole undo owner.
use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartitionAction {
    SplitNodes,
    RipNodes,
    SeparateSelected,
}
impl Session {
    pub fn check_partition(&self, action: PartitionAction) -> Result<()> {
        if self.operation.is_some() {
            return Err(Error("Finish or cancel the active operation first".into()));
        }
        if !self.current.edit_mode || self.current.selection.selected.is_empty() {
            return Err(Error("Select editable nodes or pieces in Edit Mode".into()));
        }
        validate_selection(&self.current.document, &self.current.selection)?;
        let selected = &self.current.selection.selected;
        let mut actual_cut = false;
        let mut anchor = false;
        for r in selected {
            self.topology_ref(*r)?;
            let path = self
                .current
                .document
                .object(r.object())?
                .path
                .as_ref()
                .unwrap();
            match *r {
                Ref::Anchor(_, a) => {
                    anchor = true;
                    let sub = path
                        .subpaths
                        .iter()
                        .find(|s| s.anchors.iter().any(|n| n.id == a))
                        .unwrap();
                    let cut = sub.closed
                        || sub.anchors.first().unwrap().id != a
                            && sub.anchors.last().unwrap().id != a;
                    actual_cut |= cut;
                    if action == PartitionAction::RipNodes && cut {
                        let edge = sub.segments.iter().find(|e| e.start == a).unwrap();
                        if !matches!(
                            edge.kind,
                            SegmentKind::Line | SegmentKind::Close | SegmentKind::Cubic { .. }
                        ) {
                            return Err(Error("Rip Move needs a line/cubic outgoing side; Split preserves typed curves without moving".into()));
                        }
                    }
                }
                Ref::Handle(id, a, side) => {
                    if handles::handle(path, a, side).is_none() {
                        return Err(Error(
                            "Select actual cubic handles with an owning node/curve".into(),
                        ));
                    }
                    let covered = selected.contains(&Ref::Anchor(id, a))
                        || action == PartitionAction::SeparateSelected
                            && (selected.contains(&Ref::Object(id))
                                || path.subpaths.iter().any(|s| {
                                    selected.contains(&Ref::Subpath(id, s.id))
                                        && s.anchors.iter().any(|n| n.id == a)
                                })
                                || path.subpaths.iter().flat_map(|s| &s.segments).any(|e| {
                                    selected.contains(&Ref::Segment(id, e.id))
                                        && if side == Side::Incoming {
                                            e.end == a
                                        } else {
                                            e.start == a
                                        }
                                }));
                    if !covered {
                        return Err(Error("Handles need a selected owning node or curve".into()));
                    }
                }
                _ if action == PartitionAction::SeparateSelected => (),
                _ => {
                    return Err(Error(
                        "Split/Rip targets node anchors, not whole curves/objects".into(),
                    ));
                }
            }
        }
        if action != PartitionAction::SeparateSelected && !anchor {
            return Err(Error("Select node anchors to split".into()));
        }
        if action == PartitionAction::RipNodes && !actual_cut {
            return Err(Error(
                "Rip needs an interior node or a closed seam; endpoints alone are unchanged".into(),
            ));
        }
        Ok(())
    }
    pub fn apply_partition(&mut self, action: PartitionAction) -> Result<bool> {
        self.check_partition(action)?;
        let before = self.current.document.clone();
        let old_selection = self.current.selection.clone();
        let mut seed = (*before).clone();
        let mut selection = old_selection.clone();
        let mut physical = BTreeMap::new();
        let mut adoption = BTreeSet::new();
        let mut visibility_copies = BTreeMap::new();
        if action == PartitionAction::SeparateSelected {
            for o in before.objects() {
                if !old_selection.selected.iter().any(|r| r.object() == o.id) {
                    continue;
                }
                let (next, result) = seed.separate_selected_path(o.id, &old_selection.selected)?;
                let Some(result) = result else { continue };
                seed = next;
                selection.selected.retain(|r| r.object() != o.id);
                selection.edit_scope.insert(result.copy.object);
                selection
                    .selected
                    .extend(result.copy.path.subpaths.iter().flat_map(|s| {
                        s.anchors
                            .iter()
                            .map(|a| Ref::Anchor(result.copy.object, a.id))
                    }));
                let old = o.path.as_ref().unwrap();
                for sub in &old.subpaths {
                    for a in &sub.anchors {
                        let marker = if let Some(twin) = result.source_twins.get(&a.id) {
                            Ref::Anchor(o.id, *twin)
                        } else if result.copy.path.anchor(a.id).is_some() {
                            Ref::Anchor(result.copy.object, a.id)
                        } else {
                            Ref::Anchor(o.id, a.id)
                        };
                        if marker != Ref::Anchor(o.id, a.id) {
                            physical.insert(Ref::Anchor(o.id, a.id), marker);
                        }
                        if result.source_twins.contains_key(&a.id) {
                            visibility_copies.insert(
                                Ref::Anchor(result.copy.object, a.id),
                                Ref::Anchor(o.id, a.id),
                            );
                        }
                        if result.source_twins.contains_key(&a.id)
                            && self.is_ref_visible(Ref::Anchor(o.id, a.id))
                        {
                            adoption.insert(Ref::Anchor(result.copy.object, a.id));
                        }
                        for side in [Side::Incoming, Side::Outgoing] {
                            if handles::handle(old, a.id, side).is_some() {
                                let edge = sub
                                    .segments
                                    .iter()
                                    .find(|e| {
                                        if side == Side::Incoming {
                                            e.end == a.id
                                        } else {
                                            e.start == a.id
                                        }
                                    })
                                    .unwrap();
                                let target = if result.copy.path.segment(edge.id).is_some() {
                                    Ref::Handle(result.copy.object, a.id, side)
                                } else {
                                    Ref::Handle(
                                        o.id,
                                        result.source_twins.get(&a.id).copied().unwrap_or(a.id),
                                        side,
                                    )
                                };
                                if target != Ref::Handle(o.id, a.id, side) {
                                    physical.insert(Ref::Handle(o.id, a.id, side), target);
                                }
                            }
                        }
                    }
                    for edge in &sub.segments {
                        if result.copy.path.segment(edge.id).is_some() {
                            physical.insert(
                                Ref::Segment(o.id, edge.id),
                                Ref::Segment(result.copy.object, edge.id),
                            );
                        }
                    }
                }
                let new_active = old_selection
                    .active
                    .filter(|r| r.object() == o.id)
                    .and_then(|r| match r {
                        Ref::Anchor(_, a) => result
                            .copy
                            .path
                            .anchor(a)
                            .map(|_| Ref::Anchor(result.copy.object, a)),
                        Ref::Handle(_, a, side) => handles::handle(&result.copy.path, a, side)
                            .map(|_| Ref::Handle(result.copy.object, a, side))
                            .or_else(|| {
                                result
                                    .copy
                                    .path
                                    .anchor(a)
                                    .map(|_| Ref::Anchor(result.copy.object, a))
                            }),
                        Ref::Segment(_, e) => result
                            .copy
                            .path
                            .segment(e)
                            .map(|_| Ref::Segment(result.copy.object, e)),
                        _ => None,
                    });
                if new_active.is_some() {
                    selection.active = new_active;
                } else if selection.active.is_none_or(|r| r.object() == o.id) {
                    selection.active = result
                        .copy
                        .path
                        .subpaths
                        .first()
                        .and_then(|s| s.anchors.first())
                        .map(|a| Ref::Anchor(result.copy.object, a.id));
                }
            }
        } else {
            if action == PartitionAction::RipNodes {
                selection.selected.clear();
                selection.active = None;
            }
            for o in before.objects() {
                let targets = old_selection
                    .selected
                    .iter()
                    .filter_map(|r| match r {
                        Ref::Anchor(id, a) if *id == o.id => Some(*a),
                        _ => None,
                    })
                    .collect::<BTreeSet<_>>();
                if targets.is_empty() {
                    continue;
                }
                let (next, result) = seed.split_path_nodes(o.id, &targets)?;
                seed = next;
                for (old, new) in result.copies {
                    let original = Ref::Anchor(o.id, old);
                    let fresh = Ref::Anchor(o.id, new);
                    selection.selected.insert(fresh);
                    adoption.insert(fresh);
                    physical.insert(original, original); // Explicit fixed-side leaf lineage also normalizes all-Line focus roots.
                    if handles::handle(o.path.as_ref().unwrap(), old, Side::Outgoing).is_some() {
                        let a = Ref::Handle(o.id, old, Side::Outgoing);
                        let b = Ref::Handle(o.id, new, Side::Outgoing);
                        physical.insert(a, b);
                    }
                    if action == PartitionAction::RipNodes
                        && (old_selection.active == Some(original) || selection.active.is_none())
                    {
                        selection.active = Some(fresh);
                    }
                }
            }
            if action == PartitionAction::SplitNodes {
                selection.selected = selection
                    .selected
                    .into_iter()
                    .map(|r| physical.get(&r).copied().unwrap_or(r))
                    .collect();
                selection.active = selection
                    .active
                    .map(|r| physical.get(&r).copied().unwrap_or(r));
            }
        }
        if seed.source() == before.source() {
            return Ok(false);
        }
        if action == PartitionAction::RipNodes {
            self.install_topology_seed(seed, selection, true)?;
        } else {
            validate_selection(&seed, &selection)?;
            let seed = Arc::new(seed);
            self.operation = Some(Operation {
                reference_transform: false,
                captured: self.current.clone(),
                seed: seed.clone(),
                selection,
                preview: seed,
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
        }
        let op = self.operation.as_mut().unwrap();
        op.focus_adoption = Some(adoption);
        op.visibility_copies = visibility_copies;
        op.relocated_refs = physical;
        if action == PartitionAction::RipNodes {
            // New physical side -> captured visibility origin, queried without changing
            // manual/focus state during preview. The pairs form an involution.
            let aliases = op
                .relocated_refs
                .iter()
                .map(|(old, new)| (*new, *old))
                .collect::<Vec<_>>();
            op.relocated_refs.extend(aliases);
            return Ok(true);
        }
        self.confirm()
    }
}
