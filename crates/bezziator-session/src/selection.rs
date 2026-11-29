// SPDX-License-Identifier: GPL-3.0-or-later
//! Scope/host eligibility around pure source-order selection rules. No history operation.
use super::*;
pub use bezziator_core::selection::{PatternTarget, RefKind, SelectionCommand};
use bezziator_core::selection::{pattern_matches, shortest_route};
pub(super) struct Item {
    pub(super) reference: Ref,
    pub(super) subpath: Option<SubpathId>,
    ordinal: Option<usize>,
}
pub(super) fn items(doc: &SvgDocument) -> Vec<Item> {
    let mut result = Vec::new();
    for o in doc.objects() {
        result.push(Item {
            reference: Ref::Object(o.id),
            subpath: None,
            ordinal: None,
        });
        let Some(path) = &o.path else { continue };
        for sub in &path.subpaths {
            result.push(Item {
                reference: Ref::Subpath(o.id, sub.id),
                subpath: Some(sub.id),
                ordinal: None,
            });
            let incoming = sub
                .segments
                .iter()
                .filter(|s| matches!(s.kind, SegmentKind::Cubic { .. }))
                .map(|s| s.end)
                .collect::<BTreeSet<_>>();
            let outgoing = sub
                .segments
                .iter()
                .filter(|s| matches!(s.kind, SegmentKind::Cubic { .. }))
                .map(|s| s.start)
                .collect::<BTreeSet<_>>();
            for (i, a) in sub.anchors.iter().enumerate() {
                result.push(Item {
                    reference: Ref::Anchor(o.id, a.id),
                    subpath: Some(sub.id),
                    ordinal: Some(i),
                });
                for (side, actual) in [(Side::Incoming, &incoming), (Side::Outgoing, &outgoing)] {
                    if actual.contains(&a.id) {
                        result.push(Item {
                            reference: Ref::Handle(o.id, a.id, side),
                            subpath: Some(sub.id),
                            ordinal: Some(i),
                        });
                    }
                }
            }
            for seg in &sub.segments {
                result.push(Item {
                    reference: Ref::Segment(o.id, seg.id),
                    subpath: Some(sub.id),
                    ordinal: None,
                });
            }
        }
    }
    result
}
fn eligible_reference(
    doc: &SvgDocument,
    current: &Selection,
    edit: bool,
    allowed: &BTreeSet<ObjectId>,
    r: Ref,
) -> bool {
    let Ok(o) = doc.object(r.object()) else {
        return false;
    };
    if !allowed.contains(&o.id)
        || !o.visible
        || o.locked
        || edit && !current.edit_scope.contains(&o.id)
    {
        return false;
    }
    if !edit {
        return matches!(r, Ref::Object(_));
    }
    let Some(path) = &o.path else { return false };
    match r {
        Ref::Object(_) => false,
        Ref::Subpath(_, s) => path.subpaths.iter().any(|x| x.id == s),
        Ref::Segment(_, s) => path.segment(s).is_some(),
        Ref::Anchor(_, a) => path.anchor(a).is_some(),
        Ref::Handle(_, a, side) => handles::handle(path, a, side).is_some(),
    }
}
impl Session {
    /// Source-order single-target navigation for keyboard and assistive technology.
    pub fn cycle_path_or_node(&mut self, backwards: bool) -> Result<()> {
        if self.operation.is_some() {
            return Err(Error(
                "Finish or cancel the current operation before navigating".into(),
            ));
        }
        let edit = self.current.edit_mode;
        let eligible = items(&self.current.document)
            .into_iter()
            .map(|i| i.reference)
            .filter(|r| {
                matches!(r, Ref::Anchor(..)) == edit
                    && (edit || matches!(r, Ref::Object(_)))
                    && self.is_ref_visible(*r)
                    && self
                        .current
                        .document
                        .object(r.object())
                        .is_ok_and(|o| o.visible && !o.locked)
                    && (!edit || self.current.selection.edit_scope.contains(&r.object()))
            })
            .collect::<Vec<_>>();
        if eligible.is_empty() {
            return Err(Error(
                "No visible unlocked paths or nodes in this editing scope".into(),
            ));
        }
        let index = self
            .current
            .selection
            .active
            .and_then(|r| eligible.iter().position(|v| *v == r));
        let index = match index {
            Some(i) if backwards => (i + eligible.len() - 1) % eligible.len(),
            Some(i) => (i + 1) % eligible.len(),
            None if backwards => eligible.len() - 1,
            None => 0,
        };
        let r = eligible[index];
        let mut selection = self.current.selection.clone();
        selection.selected = BTreeSet::from([r]);
        selection.active = Some(r);
        self.set_selection(selection)
    }
    fn selection_candidate(
        &self,
        command: &SelectionCommand,
        allowed: &BTreeSet<ObjectId>,
    ) -> Result<Selection> {
        let doc = &self.current.document;
        let current = &self.current.selection;
        let all = items(doc);
        let eligible_objects = doc
            .objects()
            .iter()
            .filter(|o| {
                allowed.contains(&o.id)
                    && o.visible
                    && !o.locked
                    && (!self.current.edit_mode || current.edit_scope.contains(&o.id))
            })
            .map(|o| o.id)
            .collect::<BTreeSet<_>>();
        let object_family = matches!(command,SelectionCommand::Invert{universe} if universe.iter().any(|r|matches!(r,Ref::Object(_))));
        let eligible = all
            .iter()
            .filter(|i| {
                self.is_ref_visible(i.reference)
                    && eligible_objects.contains(&i.reference.object())
                    && (if self.current.edit_mode {
                        object_family || !matches!(i.reference, Ref::Object(_))
                    } else {
                        matches!(i.reference, Ref::Object(_))
                    })
            })
            .collect::<Vec<_>>();
        let lookup = eligible
            .iter()
            .map(|i| (i.reference, *i))
            .collect::<BTreeMap<_, _>>();
        let mut result = current.clone();
        let first = |selected: &BTreeSet<Ref>| {
            eligible
                .iter()
                .find(|i| selected.contains(&i.reference))
                .map(|i| i.reference)
        };
        let route = |from: Ref, to: Ref| -> Option<Vec<Ref>> {
            let (Ref::Anchor(id, a), Ref::Anchor(other, b)) = (from, to) else {
                return None;
            };
            if id != other || !lookup.contains_key(&from) || !lookup.contains_key(&to) {
                return None;
            }
            let path = doc.object(id).ok()?.path.as_ref()?;
            let sub = path.subpaths.iter().find(|s| {
                s.anchors.iter().any(|p| p.id == a) && s.anchors.iter().any(|p| p.id == b)
            })?;
            Some(
                shortest_route(sub, a, b)?
                    .into_iter()
                    .map(|a| Ref::Anchor(id, a))
                    .collect(),
            )
        };
        match command {
            SelectionCommand::Invert { universe } => {
                for r in universe {
                    if !lookup.contains_key(r) {
                        return Err(Error(
                            "Invert universe contains an ineligible or stale reference".into(),
                        ));
                    }
                }
                for r in universe.iter().copied().collect::<BTreeSet<_>>() {
                    if !result.selected.remove(&r) {
                        result.selected.insert(r);
                    }
                }
                if result.active.is_none()
                    || result
                        .active
                        .is_some_and(|a| universe.contains(&a) && !result.selected.contains(&a))
                {
                    result.active = first(&result.selected);
                }
            }
            SelectionCommand::AllKinds { kinds } => {
                if kinds.is_empty()
                    || kinds
                        .iter()
                        .any(|k| self.current.edit_mode == (*k == RefKind::Object))
                {
                    return Err(Error(
                        "Choose a selection kind in the matching Object/Edit mode".into(),
                    ));
                }
                result.selected = eligible
                    .iter()
                    .filter(|i| kinds.contains(&RefKind::of(i.reference)))
                    .map(|i| i.reference)
                    .collect();
                if !result.active.is_some_and(|a| result.selected.contains(&a)) {
                    result.active = first(&result.selected);
                }
            }
            SelectionCommand::SameKind => {
                let active = current
                    .active
                    .filter(|r| lookup.contains_key(r))
                    .ok_or_else(|| {
                        Error("Choose an eligible active element for Select Same Kind".into())
                    })?;
                let kind = RefKind::of(active);
                result.selected = eligible
                    .iter()
                    .filter(|i| RefKind::of(i.reference) == kind)
                    .map(|i| i.reference)
                    .collect();
                result.active = Some(active);
            }
            SelectionCommand::Linked { pointed, subtract } => {
                let item = lookup.get(pointed).ok_or_else(|| {
                    Error("Point to an eligible element for linked selection".into())
                })?;
                let kind = RefKind::of(*pointed);
                let linked = eligible
                    .iter()
                    .filter(|i| {
                        if matches!(kind, RefKind::Object | RefKind::Subpath) {
                            i.reference == *pointed
                        } else {
                            i.reference.object() == pointed.object()
                                && i.subpath == item.subpath
                                && RefKind::of(i.reference) == kind
                        }
                    })
                    .map(|i| i.reference);
                for r in linked {
                    if *subtract {
                        result.selected.remove(&r);
                    } else {
                        result.selected.insert(r);
                    }
                }
                if !subtract {
                    result.active = Some(*pointed)
                } else if !result.active.is_some_and(|a| result.selected.contains(&a)) {
                    result.active = first(&result.selected);
                }
            }
            SelectionCommand::RouteTo { target } => {
                if !matches!(target, Ref::Anchor(..)) || !lookup.contains_key(target) {
                    return Err(Error(
                        "Shortest route needs an eligible anchor target".into(),
                    ));
                }
                if let Some(route) = current
                    .active
                    .filter(|r| current.selected.contains(r))
                    .and_then(|r| route(r, *target))
                {
                    result.selected.extend(route)
                } else {
                    result.selected.insert(*target);
                }
                result.active = Some(*target);
            }
            SelectionCommand::ShortestRoute => {
                let endpoints = current
                    .selected
                    .iter()
                    .copied()
                    .filter(|r| matches!(r, Ref::Anchor(..)) && lookup.contains_key(r))
                    .collect::<Vec<_>>();
                if endpoints.len() != 2 {
                    return Err(Error(
                        "Select exactly two eligible anchors with an active endpoint".into(),
                    ));
                }
                let from = current
                    .active
                    .filter(|a| endpoints.contains(a))
                    .ok_or_else(|| {
                        Error("The active element must be one selected route endpoint".into())
                    })?;
                let to = *endpoints.iter().find(|r| **r != from).unwrap();
                let refs = route(from, to).ok_or_else(|| {
                    Error("Route endpoints must belong to one connected subpath".into())
                })?;
                result.selected.extend(refs);
                result.active = Some(to);
            }
            SelectionCommand::Pattern {
                target,
                every,
                starting_at,
            } => {
                if !self.current.edit_mode {
                    return Err(Error("Selection patterns require Edit Mode".into()));
                }
                pattern_matches(0, *every, *starting_at)?;
                let kind = match target {
                    PatternTarget::Nodes => RefKind::Anchor,
                    PatternTarget::Incoming => RefKind::Incoming,
                    PatternTarget::Outgoing => RefKind::Outgoing,
                };
                result.selected = eligible
                    .iter()
                    .filter(|i| {
                        RefKind::of(i.reference) == kind
                            && i.ordinal.is_some_and(|index| {
                                pattern_matches(index, *every, *starting_at).unwrap()
                            })
                    })
                    .map(|i| i.reference)
                    .collect();
                if !result.active.is_some_and(|a| result.selected.contains(&a)) {
                    result.active = first(&result.selected);
                }
            }
        }
        Ok(result)
    }
    /// Availability uses committed selection so GTK may cancel a preview before invoking.
    pub fn check_selection_command(
        &self,
        command: &SelectionCommand,
        allowed: &BTreeSet<ObjectId>,
    ) -> Result<()> {
        let doc = &self.current.document;
        let selection = &self.current.selection;
        let eligible = |r| {
            self.is_ref_visible(r)
                && eligible_reference(doc, selection, self.current.edit_mode, allowed, r)
        };
        let valid = match command {
            SelectionCommand::Pattern {
                every, starting_at, ..
            } => {
                pattern_matches(0, *every, *starting_at)?;
                if !self.current.edit_mode {
                    return Err(Error("Selection patterns require Edit Mode".into()));
                }
                true
            }
            SelectionCommand::Invert { universe } => universe.iter().all(|r| {
                if let Ref::Object(id) = r
                    && self.current.edit_mode
                {
                    self.is_ref_visible(*r)
                        && selection.edit_scope.contains(id)
                        && allowed.contains(id)
                        && doc.object(*id).is_ok_and(|o| o.visible && !o.locked)
                } else {
                    eligible(*r)
                }
            }),
            SelectionCommand::AllKinds { kinds } => {
                !kinds.is_empty()
                    && kinds
                        .iter()
                        .all(|k| self.current.edit_mode != (*k == RefKind::Object))
            }
            SelectionCommand::SameKind => selection.active.is_some_and(eligible),
            SelectionCommand::Linked { pointed, .. } => eligible(*pointed),
            SelectionCommand::RouteTo { target } => {
                matches!(target, Ref::Anchor(..)) && eligible(*target)
            }
            SelectionCommand::ShortestRoute => {
                let mut anchors = selection
                    .selected
                    .iter()
                    .copied()
                    .filter(|r| matches!(r, Ref::Anchor(..)) && eligible(*r));
                let a = anchors.next();
                let b = anchors.next();
                if let (Some(Ref::Anchor(id, from)), Some(Ref::Anchor(other, to)), None) =
                    (a, b, anchors.next())
                {
                    id == other
                        && selection
                            .active
                            .is_some_and(|active| Some(active) == a || Some(active) == b)
                        && doc
                            .object(id)?
                            .path
                            .as_ref()
                            .unwrap()
                            .subpaths
                            .iter()
                            .any(|s| {
                                s.anchors.iter().any(|a| a.id == from)
                                    && s.anchors.iter().any(|a| a.id == to)
                            })
                } else {
                    false
                }
            }
        };
        if valid {
            Ok(())
        } else {
            Err(Error(match command{SelectionCommand::SameKind=>"Choose an eligible active element",SelectionCommand::ShortestRoute=>"Select exactly two eligible anchors in one subpath, with an active endpoint",_=>"Selection target is ineligible or stale"}.into()))
        }
    }
    pub fn apply_selection_command(
        &mut self,
        command: SelectionCommand,
        allowed: &BTreeSet<ObjectId>,
    ) -> Result<bool> {
        if self.operation.is_some() {
            return Err(Error(
                "Finish or cancel the active operation before selecting".into(),
            ));
        }
        let result = self.selection_candidate(&command, allowed)?;
        if result == self.current.selection {
            return Ok(false);
        }
        self.set_selection(result)?;
        Ok(true)
    }
}
