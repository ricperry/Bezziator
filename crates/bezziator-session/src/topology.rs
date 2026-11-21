// SPDX-License-Identifier: GPL-3.0-or-later
//! One provisional topology seed, followed by the existing captured-start Move.
use super::*;
pub use bezziator_core::extrusion::ExtrusionKind;
use bezziator_core::topology::{PathCopy, extrude_endpoints, selected_pieces};
struct ExtrudeTargets {
    endpoints: BTreeSet<Ref>,
    chains: BTreeSet<Ref>,
}
impl Session {
    pub(super) fn topology_ref(&self, r: Ref) -> Result<()> {
        if !self.is_ref_visible(r) {
            return Err(Error("Topology target is hidden or outside focus".into()));
        }
        if self.current.edit_mode && !self.current.selection.edit_scope.contains(&r.object()) {
            return Err(Error("Topology target is outside Edit scope".into()));
        }
        self.current.document.check_editable(r.object(), true)?;
        let o = self.current.document.object(r.object())?;
        o.local_to_document.inverse()?;
        if o.path.is_none() {
            return Err(Error("Topology needs an editable path".into()));
        }
        Ok(())
    }
    pub fn check_duplicate(&self) -> Result<()> {
        if self.operation.is_some() {
            return Err(Error("Finish or cancel the active operation first".into()));
        }
        if self.current.selection.selected.is_empty() {
            return Err(Error(
                "Select objects, subpaths, segments or nodes to duplicate".into(),
            ));
        }
        validate_selection(&self.current.document, &self.current.selection)?;
        for r in &self.current.selection.selected {
            self.topology_ref(*r)?;
            if !self.current.edit_mode && !matches!(r, Ref::Object(_)) {
                return Err(Error("Object Mode duplicates selected paths".into()));
            }
        }
        if self
            .current
            .selection
            .selected
            .iter()
            .all(|r| matches!(r, Ref::Handle(..)))
        {
            return Err(Error(
                "Handles alone have no duplicate topology; select their nodes or curves".into(),
            ));
        }
        Ok(())
    }
    pub fn begin_duplicate(&mut self) -> Result<()> {
        self.check_duplicate()?;
        let mut seed = (*self.current.document).clone();
        let mut selection = self.current.selection.clone();
        selection.selected.clear();
        selection.active = None;
        for o in self.current.document.objects() {
            if !self
                .current
                .selection
                .selected
                .iter()
                .any(|r| r.object() == o.id)
            {
                continue;
            }
            let (next, copy) =
                seed.duplicate_selected_path(o.id, &self.current.selection.selected)?;
            seed = next;
            if self.current.edit_mode {
                selection.edit_scope.insert(copy.object);
                selection.selected.extend(
                    copy.path
                        .subpaths
                        .iter()
                        .flat_map(|s| s.anchors.iter().map(|a| Ref::Anchor(copy.object, a.id))),
                );
            } else {
                selection.selected.insert(Ref::Object(copy.object));
            }
            if let Some(active) = self
                .current
                .selection
                .active
                .and_then(|r| copy_reference(r, &copy))
            {
                selection.active = Some(active);
            }
            if selection.active.is_none() {
                selection.active = if self.current.edit_mode {
                    copy.path
                        .subpaths
                        .first()
                        .and_then(|s| s.anchors.first())
                        .map(|a| Ref::Anchor(copy.object, a.id))
                } else {
                    Some(Ref::Object(copy.object))
                };
            }
        }
        self.install_topology_seed(seed, selection, false)
    }
    fn endpoint_ref(&self, r: Ref) -> Result<(ObjectId, SubpathId, AnchorId)> {
        self.topology_ref(r)?;
        let Ref::Anchor(id, a) = r else {
            return Err(Error(
                "Open-endpoint extrusion needs selected open endpoint nodes".into(),
            ));
        };
        if !self.current.selection.edit_scope.contains(&id) {
            return Err(Error("Endpoint is outside Edit scope".into()));
        }
        let path = self.current.document.object(id)?.path.as_ref().unwrap();
        let sub = path
            .subpaths
            .iter()
            .find(|s| s.anchors.iter().any(|n| n.id == a))
            .ok_or_else(|| Error("stale endpoint".into()))?;
        if sub.closed
            || sub.anchors.first().unwrap().id != a && sub.anchors.last().unwrap().id != a
            || sub
                .segments
                .iter()
                .any(|s| !matches!(s.kind, SegmentKind::Line | SegmentKind::Cubic { .. }))
        {
            return Err(Error(
                "Open-endpoint extrusion supports open line/cubic endpoints; select endpoints only"
                    .into(),
            ));
        }
        Ok((id, sub.id, a))
    }
    pub fn check_extrude_selected(&self) -> Result<()> {
        if self.operation.is_some() {
            return Err(Error("Finish or cancel the active operation first".into()));
        }
        if !self.current.edit_mode || self.current.selection.selected.is_empty() {
            return Err(Error("Select open endpoint nodes in Edit Mode".into()));
        }
        validate_selection(&self.current.document, &self.current.selection)?;
        for r in &self.current.selection.selected {
            if let Ref::Handle(id, a, side) = *r {
                self.topology_ref(*r)?;
                if !self
                    .current
                    .selection
                    .selected
                    .contains(&Ref::Anchor(id, a))
                    || !self
                        .current
                        .document
                        .object(id)?
                        .path
                        .as_ref()
                        .is_some_and(|p| handles::handle(p, a, side).is_some())
                {
                    return Err(Error(
                        "Open-endpoint extrusion accepts handles only with their explicitly selected endpoint node"
                            .into(),
                    ));
                }
            } else {
                self.endpoint_ref(*r)?;
            }
        }
        Ok(())
    }
    pub fn begin_extrude_selected(&mut self) -> Result<()> {
        self.check_extrude_selected()?;
        let refs = self.current.selection.selected.clone();
        self.extrude_refs(&refs)
    }
    pub fn begin_extrude(&mut self, object: ObjectId, anchor: AnchorId) -> Result<()> {
        if self.operation.is_some() {
            return Err(Error("Operation already active".into()));
        }
        let r = Ref::Anchor(object, anchor);
        self.endpoint_ref(r)?;
        self.extrude_refs(&BTreeSet::from([r]))
    }
    fn extrude_refs(&mut self, refs: &BTreeSet<Ref>) -> Result<()> {
        let mut targets = vec![];
        for o in self.current.document.objects() {
            let Some(path) = &o.path else { continue };
            for sub in &path.subpaths {
                for a in &sub.anchors {
                    let r = Ref::Anchor(o.id, a.id);
                    if refs.contains(&r) {
                        targets.push(self.endpoint_ref(r)?);
                    }
                }
            }
        }
        let mut seed = (*self.current.document).clone();
        let mut selection = self.current.selection.clone();
        selection.selected.clear();
        selection.active = None;
        for (id, sid, a) in targets {
            let mut ids = seed.allocator().clone();
            let (path, added) = extrude_endpoints(
                seed.object(id)?.path.as_ref().unwrap(),
                &BTreeSet::from([a]),
                &mut ids,
            )?;
            seed = seed.author_endpoint_extrusion(id, sid, &path)?;
            let r = Ref::Anchor(id, added[0]);
            selection.selected.insert(r);
            if self.current.selection.active == Some(Ref::Anchor(id, a))
                || selection.active.is_none()
            {
                selection.active = Some(r);
            }
        }
        self.install_topology_seed(seed, selection, false)
    }
    pub fn construction_move_active(&self) -> bool {
        self.operation.as_ref().is_some_and(|o| o.construction_move)
    }
    /// Contextual extrusion: owners/runs become strips; uncovered open endpoints
    /// extend their path; other isolated nodes (including handle owners) grow lines.
    fn contextual_extrude_targets(&self) -> Result<ExtrudeTargets> {
        if self.operation.is_some() {
            return Err(Error("Finish or cancel the active operation first".into()));
        }
        if self.current.selection.selected.is_empty() {
            return Err(Error(
                "Select paths, curves, nodes or handles to extrude".into(),
            ));
        }
        validate_selection(&self.current.document, &self.current.selection)?;
        let mut normalized = BTreeSet::new();
        for r in &self.current.selection.selected {
            self.topology_ref(*r)?;
            match *r {
                Ref::Object(id) => {
                    normalized.extend(
                        self.current
                            .document
                            .object(id)?
                            .path
                            .as_ref()
                            .unwrap()
                            .subpaths
                            .iter()
                            .map(|s| Ref::Subpath(id, s.id)),
                    );
                }
                Ref::Handle(id, a, _) => {
                    normalized.insert(Ref::Anchor(id, a));
                }
                _ => {
                    normalized.insert(*r);
                }
            }
        }
        let mut targets = ExtrudeTargets {
            endpoints: BTreeSet::new(),
            chains: BTreeSet::new(),
        };
        for o in self.current.document.objects() {
            if !normalized.iter().any(|r| r.object() == o.id) {
                continue;
            }
            let path = o.path.as_ref().unwrap();
            for (sid, piece) in selected_pieces(o.id, path, &normalized)? {
                if piece.segments.iter().any(|s| {
                    !matches!(
                        s.kind,
                        SegmentKind::Line | SegmentKind::Close | SegmentKind::Cubic { .. }
                    )
                }) {
                    return Err(Error("Extrude supports line/cubic curves; convert quadratic/arc geometry explicitly".into()));
                }
                if piece.segments.is_empty() {
                    let a = piece.anchors[0].id;
                    let sub = path.subpaths.iter().find(|s| s.id == sid).unwrap();
                    let endpoint = !normalized.contains(&Ref::Subpath(o.id, sid))
                        && !sub.closed
                        && (sub.anchors.first().unwrap().id == a
                            || sub.anchors.last().unwrap().id == a);
                    if endpoint {
                        let r = Ref::Anchor(o.id, a);
                        self.endpoint_ref(r)?;
                        targets.endpoints.insert(r);
                    } else {
                        targets.chains.insert(Ref::Anchor(o.id, a));
                    }
                } else {
                    // Explicit edges preserve all chosen runs without inducing extra
                    // connecting edges between separate selected components.
                    targets
                        .chains
                        .extend(piece.segments.iter().map(|s| Ref::Segment(o.id, s.id)));
                }
            }
        }
        if targets.chains.is_empty() && targets.endpoints.is_empty() {
            return Err(Error(
                "Select nonempty paths, curves, nodes or handles to extrude".into(),
            ));
        }
        Ok(targets)
    }
    pub fn check_extrude_context(&self) -> Result<()> {
        self.contextual_extrude_targets().map(|_| ())
    }
    pub fn begin_extrude_context(&mut self) -> Result<()> {
        let targets = self.contextual_extrude_targets()?;
        let (mut seed, mut selection) =
            self.construction_seed(&targets.chains, ExtrusionKind::Chains)?;
        // All work remains local until the complete mixed seed validates.
        for o in self.current.document.objects() {
            let Some(path) = &o.path else { continue };
            for sub in &path.subpaths {
                for a in &sub.anchors {
                    let r = Ref::Anchor(o.id, a.id);
                    if !targets.endpoints.contains(&r) {
                        continue;
                    }
                    let mut ids = seed.allocator().clone();
                    let (path, added) = extrude_endpoints(
                        seed.object(o.id)?.path.as_ref().unwrap(),
                        &BTreeSet::from([a.id]),
                        &mut ids,
                    )?;
                    seed = seed.author_endpoint_extrusion(o.id, sub.id, &path)?;
                    let moving = Ref::Anchor(o.id, added[0]);
                    selection.edit_scope.insert(o.id);
                    selection.selected.insert(moving);
                    let source_active = self.current.selection.active.map(|r| match r {
                        Ref::Handle(id, a, _) => Ref::Anchor(id, a),
                        _ => r,
                    });
                    if source_active == Some(r) || selection.active.is_none() {
                        selection.active = Some(moving);
                    }
                }
            }
        }
        self.install_topology_seed(seed, selection, true)
    }
    pub fn check_construction(&self, _kind: ExtrusionKind) -> Result<()> {
        if self.operation.is_some() {
            return Err(Error("Finish or cancel the active operation first".into()));
        }
        if !self.current.edit_mode || self.current.selection.selected.is_empty() {
            return Err(Error(
                "Select nodes, curves or subpaths in Edit Mode".into(),
            ));
        }
        validate_selection(&self.current.document, &self.current.selection)?;
        for r in &self.current.selection.selected {
            if matches!(r, Ref::Object(_)) {
                return Err(Error(
                    "Select Edit nodes, curves or subpaths for construction".into(),
                ));
            }
            self.topology_ref(*r)?;
        }
        if self
            .current
            .selection
            .selected
            .iter()
            .all(|r| matches!(r, Ref::Handle(..)))
        {
            return Err(Error("Handles need a selected owning node or curve".into()));
        }
        Ok(())
    }
    pub fn begin_construction(&mut self, kind: ExtrusionKind) -> Result<()> {
        self.check_construction(kind)?;
        let (seed, selection) = self.construction_seed(&self.current.selection.selected, kind)?;
        self.install_topology_seed(seed, selection, true)
    }
    fn construction_seed(
        &self,
        selected: &BTreeSet<Ref>,
        kind: ExtrusionKind,
    ) -> Result<(SvgDocument, Selection)> {
        let mut seed = (*self.current.document).clone();
        let mut selection = self.current.selection.clone();
        selection.selected.clear();
        selection.active = None;
        for o in self.current.document.objects() {
            if !selected.iter().any(|r| r.object() == o.id) {
                continue;
            }
            let (next, built) = seed.extrude_selected_path(o.id, selected, kind)?;
            seed = next;
            selection.edit_scope.insert(built.copy.object);
            selection.selected.extend(
                built
                    .moving
                    .iter()
                    .map(|a| Ref::Anchor(built.copy.object, *a)),
            );
            let active = self
                .current
                .selection
                .active
                .filter(|r| r.object() == o.id)
                .and_then(|r| match r {
                    Ref::Anchor(_, a) | Ref::Handle(_, a, _) => Some(a),
                    Ref::Segment(_, id) => o.path.as_ref()?.segment(id).map(|s| s.start),
                    Ref::Subpath(_, id) => o
                        .path
                        .as_ref()?
                        .subpaths
                        .iter()
                        .find(|s| s.id == id)?
                        .anchors
                        .first()
                        .map(|a| a.id),
                    Ref::Object(_) => o
                        .path
                        .as_ref()?
                        .subpaths
                        .first()?
                        .anchors
                        .first()
                        .map(|a| a.id),
                });
            if let Some(a) = active.and_then(|a| {
                built
                    .moving
                    .iter()
                    .find(|id| built.copy.origins.get(&id.0) == Some(&a.0))
            }) {
                selection.active = Some(Ref::Anchor(built.copy.object, *a));
            }
            if selection.active.is_none() {
                selection.active = built
                    .moving
                    .first()
                    .map(|a| Ref::Anchor(built.copy.object, *a));
            }
        }
        Ok((seed, selection))
    }
    pub(super) fn install_topology_seed(
        &mut self,
        seed: SvgDocument,
        selection: Selection,
        construction_move: bool,
    ) -> Result<()> {
        validate_selection(&seed, &selection)?;
        transform_document(&seed, &selection, Affine::identity())?;
        let seed = Arc::new(seed);
        self.operation = Some(Operation {
            reference_transform: false,
            captured: self.current.clone(),
            seed: seed.clone(),
            preview: seed,
            selection,
            validation_error: None,
            drawing: None,
            reshape: None,
            refinement: None,
            snap: None,
            construction_move,
            reversed_handles: BTreeSet::new(),
            relocated_refs: BTreeMap::new(),
            focus_adoption: None,
            visibility_copies: BTreeMap::new(),
        });
        Ok(())
    }
}
pub(super) fn copy_reference(r: Ref, copy: &PathCopy) -> Option<Ref> {
    if copy.origins.get(&copy.object.0) != Some(&r.object().0) {
        return None;
    }
    let new = |old: u128| {
        copy.origins
            .iter()
            .find_map(|(new, value)| (*value == old).then_some(*new))
    };
    Some(match r {
        Ref::Object(_) => Ref::Object(copy.object),
        Ref::Subpath(_, id) => Ref::Subpath(copy.object, SubpathId(new(id.0)?)),
        Ref::Segment(_, id) => Ref::Segment(copy.object, SegmentId(new(id.0)?)),
        Ref::Anchor(_, id) => Ref::Anchor(copy.object, AnchorId(new(id.0)?)),
        Ref::Handle(_, id, side) => {
            let a = AnchorId(new(id.0)?);
            handles::handle(&copy.path, a, side)?;
            Ref::Handle(copy.object, a, side)
        }
    })
}

/// Base anchors and rail edges are fixed; Vector connector controls may follow their moving tip.
pub(super) fn validate_fixed(
    seed: &SvgDocument,
    after: &SvgDocument,
    selection: &Selection,
) -> Result<()> {
    let mut moving = BTreeMap::<ObjectId, BTreeSet<AnchorId>>::new();
    for r in &selection.selected {
        if let Ref::Anchor(o, a) = *r {
            moving.entry(o).or_default().insert(a);
        }
    }
    for (id, targets) in moving {
        let before = seed.object(id)?.path.as_ref().unwrap();
        let actual = after.object(id)?.path.as_ref().unwrap();
        for sub in &before.subpaths {
            for a in &sub.anchors {
                if !targets.contains(&a.id) && actual.anchor(a.id) != Some(a) {
                    return Err(Error(
                        "Construction constraints would change the stationary rail".into(),
                    ));
                }
            }
            for edge in &sub.segments {
                if !targets.contains(&edge.start)
                    && !targets.contains(&edge.end)
                    && actual.segment(edge.id) != Some(edge)
                {
                    return Err(Error(
                        "Construction constraints would change the stationary rail".into(),
                    ));
                }
            }
        }
    }
    Ok(())
}
