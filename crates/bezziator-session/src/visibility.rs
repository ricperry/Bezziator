// SPDX-License-Identifier: GPL-3.0-or-later
//! Editor visibility only: never serialized, snapshotted or added to document history.
use super::*;
use crate::selection::{Item, items};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VisibilityCommand {
    HideSelected,
    HideUnselected,
    Reveal,
    ToggleFocus,
}
#[derive(Clone, Debug)]
struct Focus {
    edit: bool,
    roots: BTreeSet<Ref>,
    adopted: BTreeSet<Ref>,
    keep: BTreeSet<Ref>,
}
#[derive(Clone, Debug, Default)]
pub(super) struct Visibility {
    hidden: BTreeSet<Ref>,
    focus: Option<Focus>,
    excluded: BTreeSet<Ref>,
    known: BTreeSet<Ref>,
}
fn expanded(doc: &SvgDocument, refs: &BTreeSet<Ref>) -> BTreeSet<Ref> {
    let mut keep = refs.clone();
    for r in refs {
        let Ok(o) = doc.object(r.object()) else {
            continue;
        };
        let Some(path) = &o.path else { continue };
        match *r {
            Ref::Anchor(id, a) => {
                for side in [Side::Incoming, Side::Outgoing] {
                    if handles::handle(path, a, side).is_some() {
                        keep.insert(Ref::Handle(id, a, side));
                    }
                }
            }
            Ref::Segment(id, s) => {
                if let Some(s) = path.segment(s) {
                    keep.extend([Ref::Anchor(id, s.start), Ref::Anchor(id, s.end)]);
                    for (a, side) in [(s.start, Side::Outgoing), (s.end, Side::Incoming)] {
                        if handles::handle(path, a, side).is_some() {
                            keep.insert(Ref::Handle(id, a, side));
                        }
                    }
                }
            }
            _ => (),
        }
    }
    keep
}
fn covered(set: &BTreeSet<Ref>, item: &Item, anchor_children: bool) -> bool {
    set.contains(&item.reference)
        || set.contains(&Ref::Object(item.reference.object()))
        || item
            .subpath
            .is_some_and(|s| set.contains(&Ref::Subpath(item.reference.object(), s)))
        || anchor_children
            && matches!(item.reference,Ref::Handle(id,a,_)if set.contains(&Ref::Anchor(id,a)))
}
impl Visibility {
    pub(super) fn inherit_hidden(
        &mut self,
        copies: &BTreeMap<Ref, Ref>,
        physical: &BTreeMap<Ref, Ref>,
        undo: bool,
    ) {
        for (copy, original) in copies {
            let original = physical.get(original).unwrap_or(original);
            let (source, target) = if undo {
                (copy, original)
            } else {
                (original, copy)
            };
            if self.hidden.contains(source) {
                self.hidden.insert(*target);
            }
        }
    }
    pub(super) fn relocate(&mut self, refs: &BTreeMap<Ref, Ref>, doc: &SvgDocument) {
        if refs.is_empty() {
            return;
        }
        let hidden_controls = items(doc)
            .into_iter()
            .filter(|i| matches!(i.reference, Ref::Handle(..)) && covered(&self.hidden, i, true))
            .map(|i| i.reference)
            .collect::<Vec<_>>();
        self.hidden.extend(hidden_controls);
        let remap = |set: &mut BTreeSet<Ref>| {
            *set = set
                .iter()
                .map(|r| refs.get(r).copied().unwrap_or(*r))
                .collect();
        };
        // Joined subpath/object roots no longer describe the same component. Keep
        // their exact physical leaf set, without revealing the rest of its new owner.
        if let Some(f) = &mut self.focus {
            let leaves = items(doc)
                .into_iter()
                .filter(|i| {
                    !matches!(i.reference, Ref::Object(_) | Ref::Subpath(..))
                        && covered(&f.keep, i, false)
                })
                .map(|i| i.reference)
                .collect();
            f.roots.clear();
            f.adopted = leaves;
            remap(&mut f.adopted);
            f.keep = f.adopted.clone();
        }
        remap(&mut self.hidden);
        remap(&mut self.known);
        remap(&mut self.excluded);
    }

    pub(super) fn reverse_handles(&mut self, reversed: &BTreeSet<(ObjectId, AnchorId)>) {
        let swap = |r| match r {
            Ref::Handle(o, a, side) if reversed.contains(&(o, a)) => Ref::Handle(
                o,
                a,
                if side == Side::Incoming {
                    Side::Outgoing
                } else {
                    Side::Incoming
                },
            ),
            _ => r,
        };
        let remap = |set: &mut BTreeSet<Ref>| {
            *set = set.iter().copied().map(swap).collect();
        };
        remap(&mut self.hidden);
        remap(&mut self.known);
        remap(&mut self.excluded);
        if let Some(f) = &mut self.focus {
            remap(&mut f.roots);
            remap(&mut f.adopted);
            remap(&mut f.keep);
        }
    }

    pub(super) fn clear_focus(&mut self) {
        self.focus = None;
    }
    fn sync(
        &mut self,
        doc: &SvgDocument,
        _selection: &Selection,
        adopt_new: bool,
        allowed: Option<&BTreeSet<Ref>>,
    ) {
        let ordered = items(doc);
        let known = ordered.iter().map(|i| i.reference).collect::<BTreeSet<_>>();
        self.hidden.retain(|r| known.contains(r));
        if let Some(focus) = &mut self.focus {
            if adopt_new {
                focus.adopted.extend(
                    known
                        .difference(&self.known)
                        .filter(|r| allowed.is_none_or(|set| set.contains(r)))
                        .copied(),
                );
            }
            focus.roots.retain(|r| known.contains(r));
            focus.adopted.retain(|r| known.contains(r));
            focus.keep = expanded(doc, &focus.roots);
            focus.keep.extend(&focus.adopted);
            if focus.roots.is_empty() && focus.adopted.is_empty() {
                self.focus = None;
            }
        }
        self.excluded = ordered
            .iter()
            .filter(|i| {
                covered(&self.hidden, i, true)
                    || self.focus.as_ref().is_some_and(|f| {
                        if f.edit {
                            !matches!(i.reference, Ref::Object(_)) && !covered(&f.keep, i, false)
                        } else {
                            !f.keep.contains(&Ref::Object(i.reference.object()))
                        }
                    })
            })
            .map(|i| i.reference)
            .collect();
        self.known = known;
    }
}
impl Session {
    pub fn is_ref_visible(&self, r: Ref) -> bool {
        !self.visibility.excluded.contains(&r)
            && !self
                .operation
                .as_ref()
                .and_then(|op| op.relocated_refs.get(&r))
                .is_some_and(|origin| self.visibility.excluded.contains(origin))
    }
    pub fn hidden_refs(&self) -> &BTreeSet<Ref> {
        &self.visibility.hidden
    }
    pub fn focus_refs(&self) -> Option<&BTreeSet<Ref>> {
        self.visibility.focus.as_ref().map(|f| &f.keep)
    }
    pub fn visibility_exclusions(&self) -> BTreeSet<Ref> {
        let mut result = self.visibility.excluded.clone();
        if let Some(op) = &self.operation {
            result.extend(
                op.relocated_refs
                    .iter()
                    .filter(|(old, _)| self.visibility.excluded.contains(old))
                    .map(|(_, new)| *new),
            );
        }
        result
    }
    pub fn preview_hidden_objects(&self) -> BTreeSet<ObjectId> {
        self.visibility
            .excluded
            .iter()
            .filter_map(|r| {
                if let Ref::Object(id) = r {
                    Some(*id)
                } else {
                    None
                }
            })
            .collect()
    }
    pub(super) fn reconcile_visibility(&mut self, adopt_new: bool) {
        self.reconcile_visibility_with(adopt_new, None)
    }
    pub(super) fn reconcile_visibility_with(
        &mut self,
        adopt_new: bool,
        allowed: Option<&BTreeSet<Ref>>,
    ) {
        self.visibility.sync(
            &self.current.document,
            &self.current.selection,
            adopt_new,
            allowed,
        );
        let selection = &self.current.selection;
        let mut visible = selection.clone();
        visible
            .selected
            .retain(|r| !self.visibility.excluded.contains(r));
        if visible
            .active
            .is_some_and(|r| self.visibility.excluded.contains(&r))
        {
            visible.active = items(&self.current.document)
                .iter()
                .find(|i| {
                    visible.selected.contains(&i.reference)
                        && self
                            .current
                            .document
                            .object(i.reference.object())
                            .is_ok_and(|o| o.visible && !o.locked)
                })
                .map(|i| i.reference);
        }
        if &visible != selection {
            Arc::make_mut(&mut self.current).selection = visible;
        }
    }
    pub fn apply_visibility(
        &mut self,
        command: VisibilityCommand,
        allowed: &BTreeSet<ObjectId>,
    ) -> Result<bool> {
        if self.operation.is_some() {
            return Err(Error(
                "Finish or cancel the active operation before visibility changes".into(),
            ));
        }
        let before = (self.visibility.hidden.clone(), self.focus_refs().cloned());
        let doc = &self.current.document;
        let ordered = items(doc);
        let domain = ordered
            .iter()
            .filter(|i| {
                allowed.contains(&i.reference.object())
                    && doc
                        .object(i.reference.object())
                        .is_ok_and(|o| o.visible && !o.locked)
                    && if self.current.edit_mode {
                        self.current
                            .selection
                            .edit_scope
                            .contains(&i.reference.object())
                            && !matches!(i.reference, Ref::Object(_))
                    } else {
                        matches!(i.reference, Ref::Object(_))
                    }
            })
            .collect::<Vec<_>>();
        let domain_refs = domain.iter().map(|i| i.reference).collect::<BTreeSet<_>>();
        let selected = self
            .current
            .selection
            .selected
            .iter()
            .filter(|r| domain_refs.contains(r) && !self.visibility.excluded.contains(r))
            .copied()
            .collect::<BTreeSet<_>>();
        match command {
            VisibilityCommand::Reveal => self.visibility.hidden.clear(),
            VisibilityCommand::ToggleFocus if self.visibility.focus.is_some() => {
                self.visibility.focus = None
            }
            VisibilityCommand::HideSelected | VisibilityCommand::ToggleFocus => {
                if selected.is_empty() {
                    return Err(Error("Select visible elements first".into()));
                }
                if command == VisibilityCommand::HideSelected {
                    self.visibility.hidden.extend(selected);
                } else {
                    self.visibility.focus = Some(Focus {
                        edit: self.current.edit_mode,
                        roots: selected.clone(),
                        adopted: BTreeSet::new(),
                        keep: expanded(doc, &selected),
                    });
                }
            }
            VisibilityCommand::HideUnselected => {
                if selected.is_empty() {
                    return Err(Error("Select visible elements to keep first".into()));
                }
                let keep = expanded(doc, &selected);
                for i in &domain {
                    if covered(&keep, i, false) {
                        continue;
                    }
                    let ancestor_contains_keep = match i.reference {
                        Ref::Object(id) => keep.iter().any(|r| r.object() == id),
                        Ref::Subpath(id, s) => ordered.iter().any(|child| {
                            child.reference.object() == id
                                && child.subpath == Some(s)
                                && keep.contains(&child.reference)
                        }),
                        _ => false,
                    };
                    if !ancestor_contains_keep {
                        self.visibility.hidden.insert(i.reference);
                    }
                }
            }
        }
        self.reconcile_visibility(false);
        let changed = before != (self.visibility.hidden.clone(), self.focus_refs().cloned());
        if changed {
            self.state_nonce = self.state_nonce.wrapping_add(1);
        }
        Ok(changed)
    }
}
