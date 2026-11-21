// SPDX-License-Identifier: GPL-3.0-or-later
//! Source-ordered rigid utility items and captured randomness on the existing live owner.
use super::*;
use crate::refinement::RefinementState;
pub use bezziator_core::utilities::{UtilityAxis, UtilityKind, UtilityReference, UtilitySettings};
use bezziator_core::{
    curves::{Bounds, Curve},
    utilities::{random_samples, translations},
};
#[derive(Clone, Debug)]
struct Item {
    point: Point<Document>,
    targets: BTreeSet<Ref>,
    members: BTreeSet<Ref>,
}
#[derive(Clone, Debug)]
pub struct UtilityFeedback {
    pub settings: UtilitySettings,
    pub items: usize,
    pub moved: usize,
}
#[derive(Clone, Debug)]
pub(super) struct UtilityState {
    items: Vec<Item>,
    random: Vec<[f64; 2]>,
    active: Option<(Point<Document>, Option<usize>)>,
    feedback: UtilityFeedback,
}
fn point(doc: &SvgDocument, r: Ref) -> Result<Point<Document>> {
    let o = doc.object(r.object())?;
    let p = o
        .path
        .as_ref()
        .ok_or_else(|| Error("Utility item has no parsed geometry/bounds".into()))?;
    match r {
        Ref::Anchor(_, a) => o.local_to_document.point(
            p.anchor(a)
                .ok_or_else(|| Error("Stale utility node".into()))?
                .point,
        ),
        Ref::Handle(_, a, side) => o.local_to_document.point(
            handles::handle(p, a, side)
                .ok_or_else(|| Error("Select an actual cubic handle".into()))?,
        ),
        Ref::Segment(_, id) => {
            let e = p
                .segment(id)
                .ok_or_else(|| Error("Stale utility edge".into()))?;
            let a = o
                .local_to_document
                .point(p.anchor(e.start).unwrap().point)?;
            let b = o.local_to_document.point(p.anchor(e.end).unwrap().point)?;
            Point::new(a.x / 2. + b.x / 2., a.y / 2. + b.y / 2.)
        }
        Ref::Object(_) | Ref::Subpath(..) => bounds(doc, r)?.center(),
    }
}
fn bounds(doc: &SvgDocument, r: Ref) -> Result<Bounds> {
    let o = doc.object(r.object())?;
    let p = o
        .path
        .as_ref()
        .ok_or_else(|| Error("Utility item has no parsed geometry/bounds".into()))?;
    let mut result = None;
    for s in &p.subpaths {
        if matches!(r,Ref::Subpath(_,id) if id!=s.id) {
            continue;
        }
        for a in &s.anchors {
            let q = o.local_to_document.point(a.point)?;
            if let Some(b) = &mut result {
                Bounds::include(b, q);
            } else {
                result = Some(Bounds::point(q));
            }
        }
        for e in &s.segments {
            let b = Curve::from_segment(p, e, o.local_to_document)?.bounds()?;
            if let Some(old) = &mut result {
                Bounds::union(old, b);
            } else {
                result = Some(b);
            }
        }
    }
    result.ok_or_else(|| Error("Utility path has no bounds".into()))
}
fn nodes_members(id: ObjectId, path: &Path, nodes: &BTreeSet<AnchorId>) -> BTreeSet<Ref> {
    let mut refs = BTreeSet::new();
    for a in nodes {
        refs.insert(Ref::Anchor(id, *a));
        for side in [Side::Incoming, Side::Outgoing] {
            if handles::handle(path, *a, side).is_some() {
                refs.insert(Ref::Handle(id, *a, side));
            }
        }
    }
    refs
}
fn items(doc: &SvgDocument, selection: &Selection) -> Result<Vec<Item>> {
    let mut result = vec![];
    let selected = &selection.selected;
    let ordered = selection::items(doc);
    for o in doc.objects() {
        if !selected.iter().any(|r| r.object() == o.id) {
            continue;
        }
        let p = o
            .path
            .as_ref()
            .ok_or_else(|| Error("Utility item has no parsed geometry/bounds".into()))?;
        if selected.contains(&Ref::Object(o.id)) {
            result.push(Item {
                point: point(doc, Ref::Object(o.id))?,
                targets: [Ref::Object(o.id)].into_iter().collect(),
                members: ordered
                    .iter()
                    .map(|i| i.reference)
                    .filter(|r| r.object() == o.id)
                    .collect(),
            });
            continue;
        }
        for sub in &p.subpaths {
            if selected.contains(&Ref::Subpath(o.id, sub.id)) {
                let nodes = sub.anchors.iter().map(|a| a.id).collect();
                result.push(Item {
                    point: point(doc, Ref::Subpath(o.id, sub.id))?,
                    targets: sub
                        .anchors
                        .iter()
                        .map(|a| Ref::Anchor(o.id, a.id))
                        .collect(),
                    members: ordered
                        .iter()
                        .filter(|i| i.reference.object() == o.id && i.subpath == Some(sub.id))
                        .map(|i| i.reference)
                        .chain(nodes_members(o.id, p, &nodes))
                        .collect(),
                });
                continue;
            }
            let chosen = sub
                .segments
                .iter()
                .map(|e| selected.contains(&Ref::Segment(o.id, e.id)))
                .collect::<Vec<_>>();
            let mut visited = BTreeSet::new();
            let mut owned = BTreeSet::new();
            let mut records = Vec::<(usize, u8, Item)>::new();
            for first in 0..sub.segments.len() {
                if !chosen[first] || visited.contains(&first) {
                    continue;
                }
                let mut stack = vec![first];
                let mut indices = BTreeSet::new();
                let mut nodes = BTreeSet::new();
                while let Some(i) = stack.pop() {
                    if !visited.insert(i) {
                        continue;
                    }
                    indices.insert(i);
                    let e = &sub.segments[i];
                    nodes.extend([e.start, e.end]);
                    for (j, e) in sub.segments.iter().enumerate() {
                        if chosen[j]
                            && !visited.contains(&j)
                            && (nodes.contains(&e.start) || nodes.contains(&e.end))
                        {
                            stack.push(j);
                        }
                    }
                }
                let mut b = None;
                for i in &indices {
                    let q =
                        Curve::from_segment(p, &sub.segments[*i], o.local_to_document)?.bounds()?;
                    if let Some(old) = &mut b {
                        Bounds::union(old, q);
                    } else {
                        b = Some(q);
                    }
                }
                let first = *indices.first().unwrap();
                let representative = if indices.len() == 1 {
                    point(doc, Ref::Segment(o.id, sub.segments[first].id))?
                } else {
                    b.unwrap().center()?
                };
                let mut members = nodes_members(o.id, p, &nodes);
                members.extend(
                    indices
                        .iter()
                        .map(|i| Ref::Segment(o.id, sub.segments[*i].id)),
                );
                let mut targets = nodes
                    .iter()
                    .map(|a| Ref::Anchor(o.id, *a))
                    .collect::<BTreeSet<_>>();
                // A selected run is rigid: explicitly carry its facing actual controls,
                // invoking existing manual Auto/Vector transitions before regeneration.
                for index in &indices {
                    let edge = &sub.segments[*index];
                    if matches!(edge.kind, SegmentKind::Cubic { .. }) {
                        targets.extend([
                            Ref::Handle(o.id, edge.start, Side::Outgoing),
                            Ref::Handle(o.id, edge.end, Side::Incoming),
                        ]);
                    }
                }

                owned.extend(nodes);
                records.push((
                    first,
                    0,
                    Item {
                        point: representative,
                        targets,
                        members,
                    },
                ));
            }
            for (index, a) in sub.anchors.iter().enumerate() {
                let r = Ref::Anchor(o.id, a.id);
                if selected.contains(&r) && !owned.contains(&a.id) {
                    let nodes = [a.id].into_iter().collect();
                    records.push((
                        index,
                        1,
                        Item {
                            point: point(doc, r)?,
                            targets: [r].into_iter().collect(),
                            members: nodes_members(o.id, p, &nodes),
                        },
                    ));
                    owned.insert(a.id);
                }
            }
            for (index, a) in sub.anchors.iter().enumerate() {
                if owned.contains(&a.id) {
                    continue;
                }
                for (rank, side) in [(2, Side::Incoming), (3, Side::Outgoing)] {
                    let r = Ref::Handle(o.id, a.id, side);
                    if selected.contains(&r) {
                        records.push((
                            index,
                            rank,
                            Item {
                                point: point(doc, r)?,
                                targets: [r].into_iter().collect(),
                                members: [r].into_iter().collect(),
                            },
                        ));
                    }
                }
            }
            records.sort_by_key(|r| (r.0, r.1));
            result.extend(records.into_iter().map(|r| r.2));
        }
    }
    if result.is_empty() {
        return Err(Error("Select utility items".into()));
    }
    Ok(result)
}
fn target_scale(doc: &SvgDocument, r: Ref) -> Result<f64> {
    let o = doc.object(r.object())?;
    let p = o.path.as_ref().unwrap();
    let aid = match r {
        Ref::Anchor(_, id) | Ref::Handle(_, id, _) => id,
        _ => return Ok(1.),
    };
    let a = p.anchor(aid).unwrap().point;
    let mut scale: f64 = 1.;
    for side in [Side::Incoming, Side::Outgoing] {
        if let Some(h) = handles::handle(p, aid, side) {
            let v = o
                .local_to_document
                .vector(Vector::new(h.x - a.x, h.y - a.y)?)?;
            scale = scale.max(v.x.hypot(v.y));
        }
    }
    if matches!(r, Ref::Anchor(..)) {
        for e in p
            .subpaths
            .iter()
            .flat_map(|s| &s.segments)
            .filter(|e| e.start == aid || e.end == aid)
        {
            let other = p
                .anchor(if e.start == aid { e.end } else { e.start })
                .unwrap()
                .point;
            let v = o
                .local_to_document
                .vector(Vector::new(other.x - a.x, other.y - a.y)?)?;
            scale = scale.max(v.x.hypot(v.y));
        }
    }
    finite(&[scale])?;
    Ok(scale)
}
impl Session {
    pub fn check_utility(&self, kind: UtilityKind, reference: UtilityReference) -> Result<()> {
        if self.operation.is_some() {
            return Err(Error("Apply or cancel the active operation first".into()));
        }
        if self.current.selection.selected.is_empty() {
            return Err(Error(
                "Select objects, subpaths, curves, nodes or handles".into(),
            ));
        }
        validate_selection(&self.current.document, &self.current.selection)?;
        for r in &self.current.selection.selected {
            self.utility_ref(*r)?;
        }
        if kind == UtilityKind::Align && reference == UtilityReference::Active {
            let active =
                self.current.selection.active.ok_or_else(|| {
                    Error("Choose an active reference or Selection bounds".into())
                })?;
            self.utility_ref(active)?;
        }
        Ok(())
    }
    fn utility_ref(&self, r: Ref) -> Result<()> {
        if !self.is_ref_visible(r) {
            return Err(Error("Utility reference is hidden or outside focus".into()));
        }
        if !self.current.edit_mode && !matches!(r, Ref::Object(_)) {
            return Err(Error(
                "Object Mode utilities need selected path objects".into(),
            ));
        }
        if !matches!(r, Ref::Object(_)) && !self.current.selection.edit_scope.contains(&r.object())
        {
            return Err(Error("Utility reference is outside Edit scope".into()));
        }
        self.current
            .document
            .check_editable(r.object(), !matches!(r, Ref::Object(_)))?;
        point(&self.current.document, r)?;
        Ok(())
    }
    pub fn utility_feedback(&self) -> Option<UtilityFeedback> {
        self.operation
            .as_ref()?
            .refinement
            .as_ref()?
            .utility
            .as_ref()
            .map(|u| u.feedback.clone())
    }
    pub fn begin_utility(&mut self, settings: UtilitySettings, seed: u64) -> Result<()> {
        self.check_utility(settings.kind, settings.reference)?;
        let groups = items(&self.current.document, &self.current.selection)?;
        let active = if settings.kind == UtilityKind::Align
            && settings.reference == UtilityReference::Active
        {
            let r = self.current.selection.active.unwrap();
            let index = groups.iter().position(|g| g.members.contains(&r));
            Some((
                if let Some(i) = index {
                    groups[i].point
                } else {
                    point(&self.current.document, r)?
                },
                index,
            ))
        } else {
            None
        };
        let expanded = Selection {
            selected: groups.iter().flat_map(|g| &g.targets).copied().collect(),
            ..self.current.selection.clone()
        };
        transform_document_plan(
            &self.current.document,
            &expanded,
            Affine::identity(),
            &BTreeMap::new(),
        )?;
        let utility = UtilityState {
            random: random_samples(seed, groups.len()),
            feedback: UtilityFeedback {
                settings,
                items: groups.len(),
                moved: 0,
            },
            items: groups,
            active,
        };
        let state = RefinementState {
            utility: Some(utility),
            offset: None,
            kind: RefinementKind::Utility,
            edges: BTreeMap::new(),
            subpaths: BTreeMap::new(),
            slots: Default::default(),
            ids: self.current.document.allocator().clone(),
            feedback: RefinementFeedback {
                kind: RefinementKind::Utility,
                count: 0,
                tolerance: 0.,
                changed_nodes: 0,
                sampled_deviation: 0.,
                valid: true,
                offset: 0.,
                cleanup: false,
                removed_loops: 0,
                bevels: 0,
            },
        };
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
        if let Err(e) = self.preview_utility(settings) {
            self.operation = None;
            return Err(e);
        }
        Ok(())
    }
    pub fn preview_utility(&mut self, settings: UtilitySettings) -> Result<()> {
        // Active reference is resolved from the immutable capture, even after bounds previews.
        let eligibility: Result<()> = (|| {
            if settings.kind == UtilityKind::Align && settings.reference == UtilityReference::Active
            {
                let r = self
                    .operation
                    .as_ref()
                    .and_then(|o| o.captured.selection.active)
                    .ok_or_else(|| {
                        Error("Choose an active reference or Selection bounds".into())
                    })?;
                self.utility_ref(r)?;
            }
            Ok(())
        })();
        if let Err(e) = eligibility {
            self.invalidate_preview(e.clone());
            return Err(e);
        }
        let op = self
            .operation
            .as_mut()
            .ok_or_else(|| Error("No live utility".into()))?;
        let state = op
            .refinement
            .as_mut()
            .and_then(|r| r.utility.as_mut())
            .ok_or_else(|| Error("No live utility".into()))?;
        let result: Result<_> = (|| {
            if settings.kind != state.feedback.settings.kind
                || settings.axis != state.feedback.settings.axis
            {
                return Err(Error("Start a new utility to change operation/axis".into()));
            }
            let active = if settings.kind == UtilityKind::Align
                && settings.reference == UtilityReference::Active
            {
                let r = op.captured.selection.active.ok_or_else(|| {
                    Error("Choose an active reference or Selection bounds".into())
                })?;
                if let Some(i) = state.items.iter().position(|g| g.members.contains(&r)) {
                    Some((state.items[i].point, Some(i)))
                } else {
                    Some((point(&op.seed, r)?, None))
                }
            } else {
                state.active
            };
            let deltas = translations(
                &state.items.iter().map(|g| g.point).collect::<Vec<_>>(),
                settings,
                active,
                &state.random,
            )?;
            let mut expanded = op.captured.selection.clone();
            expanded.selected.clear();
            let mut plan = BTreeMap::new();
            let mut moved = 0;
            for (item, d) in state.items.iter().zip(&deltas) {
                if d.x == 0. && d.y == 0. {
                    continue;
                }
                moved += 1;
                for r in &item.targets {
                    expanded.selected.insert(*r);
                    plan.insert(*r, translation(d.x, d.y)?);
                }
            }
            if moved == 0 {
                return Ok(((*op.seed).clone(), 0));
            }
            let document = transform_document_plan_inner(
                &op.seed,
                &expanded,
                Affine::identity(),
                &plan,
                true,
            )?;
            for (item, d) in state.items.iter().zip(&deltas) {
                for r in &item.targets {
                    match r {
                        Ref::Object(_) => {}
                        _ => {
                            let before = point(&op.seed, *r)?;
                            let actual = point(&document, *r)?;
                            let expected = Point::<Document>::new(before.x + d.x, before.y + d.y)?;
                            let scale =
                                d.x.abs()
                                    .max(d.y.abs())
                                    .max(target_scale(&op.seed, *r)?)
                                    .max(1.);
                            if (actual.x - expected.x)
                                .abs()
                                .max((actual.y - expected.y).abs())
                                > 256. * f64::EPSILON * scale
                            {
                                return Err(Error("Handle/geometry constraints prevent the requested utility placement".into()));
                            }
                        }
                    }
                }
            }
            Ok((document, moved))
        })();
        let op = self.operation.as_mut().unwrap();
        match result {
            Ok((doc, moved)) => {
                op.preview = Arc::new(doc);
                op.validation_error = None;
                let r = op.refinement.as_mut().unwrap();
                r.feedback.changed_nodes = moved;
                r.utility.as_mut().unwrap().feedback = UtilityFeedback {
                    settings,
                    items: r.utility.as_ref().unwrap().items.len(),
                    moved,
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

impl Session {
    /// Whole owning paths only: no silent arbitrary owner or coordinate-frame merging.
    pub fn copy_path_owner(&self) -> Result<ObjectId> {
        if self.operation.is_some() {
            return Err(Error(
                "Apply or cancel the preview before copying a path".into(),
            ));
        }
        let known = selection::items(&self.current.document)
            .into_iter()
            .map(|i| i.reference)
            .collect::<BTreeSet<_>>();
        let mut owners = BTreeSet::new();
        for r in &self.current.selection.selected {
            if !known.contains(r) || !self.is_ref_visible(*r) {
                return Err(Error("Select an existing visible path reference".into()));
            }
            if self.current.edit_mode
                && !matches!(r, Ref::Object(_))
                && !self.current.selection.edit_scope.contains(&r.object())
            {
                return Err(Error("Copy target is outside Edit scope".into()));
            }
            owners.insert(r.object());
        }
        if owners.len() == 1 {
            return Ok(*owners.first().unwrap());
        }
        if owners.is_empty() {
            return Err(Error(
                "Select a path or one of its nodes/curves/handles".into(),
            ));
        }
        let active = self
            .current
            .selection
            .active
            .filter(|r| {
                known.contains(r) && self.is_ref_visible(*r) && owners.contains(&r.object())
            })
            .ok_or_else(|| {
                Error("Multiple owning paths: make one selected owner active to copy it".into())
            })?;
        Ok(active.object())
    }
    pub fn copy_selected_path(&self, kind: bezziator_svg::PathText) -> Result<String> {
        self.current
            .document
            .path_text(self.copy_path_owner()?, kind)
    }
}
