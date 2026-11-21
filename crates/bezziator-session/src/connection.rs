// SPDX-License-Identifier: GPL-3.0-or-later
//! Instant connections/mean merge on the existing Session transaction owner.
use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionAction {
    ConnectEndpoints,
    MeanMerge,
    DissolveNodes,
}
impl Session {
    fn connection_nodes(&self) -> Result<Vec<(ObjectId, AnchorId)>> {
        if self.operation.is_some() {
            return Err(Error("Finish or cancel the active operation first".into()));
        }
        if !self.current.edit_mode {
            return Err(Error("Select nodes in Edit Mode".into()));
        }
        validate_selection(&self.current.document, &self.current.selection)?;
        let selected = &self.current.selection.selected;
        let mut nodes = vec![];
        for o in self.current.document.objects() {
            if let Some(path) = &o.path {
                for sub in &path.subpaths {
                    for a in &sub.anchors {
                        if selected.contains(&Ref::Anchor(o.id, a.id)) {
                            nodes.push((o.id, a.id));
                        }
                    }
                }
            }
        }
        if nodes.is_empty() {
            return Err(Error(
                "Select node anchors; covered handles add no targets".into(),
            ));
        }
        for r in selected {
            if !self.is_ref_visible(*r) || !self.current.selection.edit_scope.contains(&r.object())
            {
                return Err(Error(
                    "Connection target is hidden or outside Edit scope".into(),
                ));
            }
            self.current.document.check_editable(r.object(), true)?;
            self.current
                .document
                .object(r.object())?
                .local_to_document
                .inverse()?;
            match *r {
                Ref::Anchor(..) => (),
                Ref::Handle(id, a, side)
                    if selected.contains(&Ref::Anchor(id, a))
                        && self
                            .current
                            .document
                            .object(id)?
                            .path
                            .as_ref()
                            .and_then(|p| handles::handle(p, a, side))
                            .is_some() => {}
                _ => {
                    return Err(Error(
                        "Select nodes only (their covered cubic handles are allowed)".into(),
                    ));
                }
            }
        }
        Ok(nodes)
    }
    pub fn check_connection(&self, action: ConnectionAction) -> Result<()> {
        let nodes = self.connection_nodes()?;
        match action {
            ConnectionAction::ConnectEndpoints => {
                if nodes.len() != 2 {
                    return Err(Error(
                        "Connect / Join needs exactly two open endpoint nodes".into(),
                    ));
                }
                for (id, a) in nodes {
                    let path = self.current.document.object(id)?.path.as_ref().unwrap();
                    let sub = path
                        .subpaths
                        .iter()
                        .find(|s| s.anchors.iter().any(|n| n.id == a))
                        .unwrap();
                    if sub.closed
                        || ![sub.anchors[0].id, sub.anchors.last().unwrap().id].contains(&a)
                    {
                        return Err(Error("Connect / Join needs open endpoints".into()));
                    }
                }
            }
            ConnectionAction::MeanMerge => {
                let selected = nodes.iter().copied().collect::<BTreeSet<_>>();
                let enough = self.current.document.objects().iter().any(|o| {
                    o.path.as_ref().is_some_and(|p| {
                        p.subpaths.iter().any(|s| {
                            s.anchors
                                .iter()
                                .filter(|a| selected.contains(&(o.id, a.id)))
                                .count()
                                >= 2
                        })
                    })
                });
                if !enough {
                    return Err(Error(
                        "Mean merge needs at least two selected nodes in a subpath".into(),
                    ));
                }
            }
            ConnectionAction::DissolveNodes => self.check_path_edit(PathEdit::DeleteNodes)?,
        }
        Ok(())
    }
    pub fn apply_connection(&mut self, action: ConnectionAction, tolerance: f64) -> Result<bool> {
        self.check_connection(action)?;
        if action == ConnectionAction::DissolveNodes {
            return self
                .apply_path_edit(PathEdit::DeleteNodes, tolerance)
                .map(|r| r.changed);
        }
        let mut nodes = self.connection_nodes()?;
        let mut selection = self.current.selection.clone();
        let mut remap = BTreeMap::new();
        let candidate = if action == ConnectionAction::ConnectEndpoints {
            if let Some(Ref::Anchor(id, a)) = selection.active
                && nodes[1] == (id, a)
            {
                nodes.swap(0, 1)
            }
            let (next, join) = self
                .current
                .document
                .connect_endpoints(nodes[0], nodes[1])?;
            for o in self.current.document.objects() {
                if let Some(path) = &o.path {
                    for sub in &path.subpaths {
                        for a in &sub.anchors {
                            let owner = if o.id == join.donor && join.moved.contains(&a.id) {
                                join.object
                            } else {
                                o.id
                            };
                            if owner != o.id {
                                remap.insert(Ref::Anchor(o.id, a.id), Ref::Anchor(owner, a.id));
                            }
                            for side in [Side::Incoming, Side::Outgoing] {
                                if handles::handle(path, a.id, side).is_some() {
                                    let new_side = if join.reversed.contains(&a.id) {
                                        if side == Side::Incoming {
                                            Side::Outgoing
                                        } else {
                                            Side::Incoming
                                        }
                                    } else {
                                        side
                                    };
                                    if owner != o.id || side != new_side {
                                        remap.insert(
                                            Ref::Handle(o.id, a.id, side),
                                            Ref::Handle(owner, a.id, new_side),
                                        );
                                    }
                                }
                            }
                        }
                        for e in &sub.segments {
                            if o.id == join.donor && join.moved_segments.contains(&e.id) {
                                remap.insert(
                                    Ref::Segment(o.id, e.id),
                                    Ref::Segment(join.object, e.id),
                                );
                            }
                        }
                    }
                }
            }
            selection.selected = [Ref::Segment(join.object, join.connection)]
                .into_iter()
                .collect();
            selection.active = Some(Ref::Segment(join.object, join.connection));
            selection.edit_scope.insert(join.object);
            selection.edit_scope.retain(|id| next.object(*id).is_ok());
            next
        } else {
            let mut next = (*self.current.document).clone();
            let mut merged = BTreeMap::new();
            for o in self.current.document.objects() {
                let selected = nodes
                    .iter()
                    .filter(|(id, _)| *id == o.id)
                    .map(|(_, a)| *a)
                    .collect::<BTreeSet<_>>();
                if selected.is_empty() {
                    continue;
                }
                let active = match selection.active {
                    Some(Ref::Anchor(id, a)) if id == o.id => Some(a),
                    _ => None,
                };
                let (updated, result) = next.merge_nodes_at_mean(o.id, &selected, active)?;
                next = updated;
                for g in result.groups {
                    for old in g.members {
                        merged.insert(Ref::Anchor(o.id, old), Ref::Anchor(o.id, g.survivor));
                    }
                }
            }
            selection.selected = nodes
                .iter()
                .map(|(id, a)| {
                    let r = Ref::Anchor(*id, *a);
                    merged.get(&r).copied().unwrap_or(r)
                })
                .collect();
            selection.active = selection
                .active
                .and_then(|r| {
                    merged
                        .get(&r)
                        .copied()
                        .or_else(|| selection.selected.contains(&r).then_some(r))
                })
                .or_else(|| selection.selected.first().copied());
            next
        };
        if candidate.source() == self.current.document.source() {
            return Ok(false);
        }
        self.operation = Some(Operation {
            reference_transform: false,
            captured: self.current.clone(),
            seed: self.current.document.clone(),
            selection,
            preview: Arc::new(candidate),
            validation_error: None,
            drawing: None,
            reshape: None,
            refinement: None,
            snap: None,
            construction_move: false,
            reversed_handles: BTreeSet::new(),
            relocated_refs: remap,
            focus_adoption: None,
            visibility_copies: BTreeMap::new(),
        });
        self.confirm()
    }
}
