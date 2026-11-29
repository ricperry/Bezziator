// SPDX-License-Identifier: GPL-3.0-or-later
//! One authoritative SVG/geometry aggregate, captured-start operations and document history.
//! The API is independent of GTK; a host translates focused input to these requests.
mod anchor_motion;
mod arc_conversion;
pub use arc_conversion::ArcConversionPlan;
mod import;
mod reference;
pub use reference::{ReferenceImage, ReferencePose};
mod connection;
mod drawing;
pub use connection::ConnectionAction;
pub mod editing;
mod offset;
mod utilities;
pub use utilities::{UtilityAxis, UtilityFeedback, UtilityKind, UtilityReference, UtilitySettings};
mod partition;
mod refinement;
pub use refinement::{RefinementFeedback, RefinementKind};
mod path_edit;
pub use partition::PartitionAction;
mod topology;
pub use bezziator_core::path_edit::PathEdit;
use drawing::DrawBuilder;
pub use drawing::{ContinuationEnd, DrawingFeedback, DrawingMethod, DrawingPhase};
pub use path_edit::PathEditReport;
pub use topology::ExtrusionKind;
mod visibility;
pub use visibility::VisibilityCommand;
mod selection;
pub use selection::{PatternTarget, RefKind, SelectionCommand};
mod handle_utilities;
mod host_adoption;
mod segment_reshape;
pub use handle_utilities::HandleUtility;
mod node_modes;
mod quadratics;
use bezziator_core::*;
use bezziator_svg::SvgDocument;
pub use host_adoption::*;
pub use node_modes::*;
pub use quadratics::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Revision(pub u64);
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Transform {
    Move {
        x: f64,
        y: f64,
    },
    Rotate {
        degrees: f64,
        pivot: Point<Document>,
    },
    Scale {
        x: f64,
        y: f64,
        pivot: Point<Document>,
    },
}
impl Transform {
    fn affine(self) -> Result<Affine<Document, Document>> {
        match self {
            Self::Move { x, y } => translation(x, y),
            Self::Rotate { degrees, pivot } => rotation(degrees, pivot),
            Self::Scale { x, y, pivot } => scaling(x, y, pivot),
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
struct SnapshotData {
    document: Arc<SvgDocument>,
    selection: Selection,
    revision: Revision,
    edit_mode: bool,
}
type Snapshot = Arc<SnapshotData>;
#[derive(Clone, Debug)]
struct Entry {
    before: Snapshot,
    after: Snapshot,
    reversed_handles: BTreeSet<(ObjectId, AnchorId)>,
    relocated_refs: BTreeMap<Ref, Ref>,
    focus_adoption: Option<BTreeSet<Ref>>,
    visibility_copies: BTreeMap<Ref, Ref>,
}
#[derive(Clone, Debug)]
struct Operation {
    reference_transform: bool,
    refinement: Option<refinement::RefinementState>,
    captured: Snapshot,
    seed: Arc<SvgDocument>,
    selection: Selection,
    preview: Arc<SvgDocument>,
    validation_error: Option<Error>,
    drawing: Option<DrawBuilder>,
    reshape: Option<Vec<segment_reshape::ReshapeTarget>>,
    snap: Option<editing::SnapFeedback>,
    construction_move: bool,
    reversed_handles: BTreeSet<(ObjectId, AnchorId)>,
    relocated_refs: BTreeMap<Ref, Ref>,
    focus_adoption: Option<BTreeSet<Ref>>,
    visibility_copies: BTreeMap<Ref, Ref>,
}
#[derive(Clone, Debug)]
pub struct SaveSnapshot {
    session: u64,
    revision: Revision,
    document: Arc<SvgDocument>,
}
impl SaveSnapshot {
    pub fn revision(&self) -> Revision {
        self.revision
    }
    pub fn source(&self) -> &str {
        self.document.source()
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UndoEffect {
    CancelledPreview,
    Undone,
    Redone,
    DrawingUndone,
    DrawingRedone,
    NoChange,
}
static SESSION_ID: AtomicU64 = AtomicU64::new(1);
#[derive(Debug)]
pub struct Session {
    id: u64,
    current: Snapshot,
    operation: Option<Operation>,
    history: Vec<Entry>,
    cursor: usize,
    next_revision: u64,
    saved: Revision,
    state_nonce: u64,
    last_quadratic: Option<QuadraticReceipt>,
    visibility: visibility::Visibility,
}
impl Session {
    pub fn new(document: SvgDocument) -> Self {
        Self {
            id: SESSION_ID.fetch_add(1, Ordering::Relaxed),
            current: Arc::new(SnapshotData {
                document: Arc::new(document),
                selection: Selection::default(),
                revision: Revision(0),
                edit_mode: false,
            }),
            operation: None,
            history: vec![],
            cursor: 0,
            next_revision: 1,
            saved: Revision(0),
            state_nonce: 0,
            last_quadratic: None,
            visibility: visibility::Visibility::default(),
        }
    }
    /// Current immutable preview (or committed aggregate). No widget/renderer may mutate it.
    pub fn document(&self) -> &SvgDocument {
        self.operation
            .as_ref()
            .map(|o| &o.preview)
            .unwrap_or(&self.current.document)
    }
    /// Cheap immutable snapshot for preview workers; never grants mutation/history ownership.
    pub fn document_snapshot(&self) -> Arc<SvgDocument> {
        self.operation
            .as_ref()
            .map(|o| o.preview.clone())
            .unwrap_or_else(|| self.current.document.clone())
    }
    pub fn committed_document(&self) -> &SvgDocument {
        &self.current.document
    }
    pub fn selection(&self) -> &Selection {
        self.operation
            .as_ref()
            .map(|o| &o.selection)
            .unwrap_or(&self.current.selection)
    }
    pub fn edit_mode(&self) -> bool {
        // Object-mode extrusion temporarily exposes its moving rail/tips; the
        // captured mode is restored when publishing or canceling the operation.
        if self.construction_move_active() {
            return true;
        }
        self.operation
            .as_ref()
            .and_then(|o| o.drawing.as_ref())
            .map(|d| d.in_edit_mode)
            .unwrap_or(self.current.edit_mode)
    }
    pub fn set_edit_mode(&mut self, edit: bool) -> Result<()> {
        if self.operation.is_some() {
            return Err(Error(
                "finish or cancel operation before changing mode".into(),
            ));
        }
        self.state_nonce = self.state_nonce.wrapping_add(1);
        Arc::make_mut(&mut self.current).edit_mode = edit;
        self.visibility.clear_focus();
        self.reconcile_visibility(false);
        Ok(())
    }
    pub fn revision(&self) -> Revision {
        self.current.revision
    }
    pub fn is_dirty(&self) -> bool {
        self.current.revision != self.saved
    }
    pub fn can_undo(&self) -> bool {
        self.operation
            .as_ref()
            .map(|o| o.drawing.as_ref().is_none_or(|b| b.can_undo()))
            .unwrap_or(self.cursor > 0)
    }
    pub fn can_redo(&self) -> bool {
        self.operation
            .as_ref()
            .map(|o| o.drawing.as_ref().is_none_or(|b| b.can_redo()))
            .unwrap_or(self.cursor < self.history.len())
    }
    pub fn history_len(&self) -> usize {
        self.history.len()
    }
    pub fn operation_active(&self) -> bool {
        self.operation.is_some()
    }
    pub fn set_selection(&mut self, selection: Selection) -> Result<()> {
        if self.operation.is_some() {
            return Err(Error(
                "selection cannot be replaced during a modal operation".into(),
            ));
        }
        validate_selection(&self.current.document, &selection)?;
        self.state_nonce = self.state_nonce.wrapping_add(1);
        Arc::make_mut(&mut self.current).selection = selection;
        self.reconcile_visibility(false);
        Ok(())
    }
    pub fn begin_transform(&mut self) -> Result<()> {
        if self.operation.is_some() {
            return Err(Error("operation already active".into()));
        }
        if self.current.selection.selected.is_empty() {
            return Err(Error("transform requires selected targets".into()));
        }
        validate_selection(&self.current.document, &self.current.selection)?;
        // Resolve all preconditions before even an identity preview can be offered.
        transform_document(
            &self.current.document,
            &self.current.selection,
            Affine::identity(),
        )?;
        self.operation = Some(Operation {
            reference_transform: false,
            captured: self.current.clone(),
            seed: self.current.document.clone(),
            selection: self.current.selection.clone(),
            preview: self.current.document.clone(),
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
        Ok(())
    }
    /// All updates recompute from the seed captured at start, never the previous preview.
    /// A failed update retains the last complete valid preview.
    pub fn preview_transform(&mut self, request: Transform) -> Result<()> {
        let operation = self
            .operation
            .as_ref()
            .ok_or_else(|| Error("no active operation".into()))?;
        if operation.captured.revision != self.current.revision {
            return Err(Error("stale operation revision".into()));
        }
        let result = if operation.reference_transform {
            Err(Error("Use the reference transform operation".into()))
        } else if operation.construction_move && !matches!(request, Transform::Move { .. }) {
            Err(Error("Construction supports plain Move only".into()))
        } else if operation.refinement.is_some() {
            Err(Error("Apply or cancel refinement first".into()))
        } else if operation.drawing.is_some() {
            Err(Error("Finish or cancel drawing before transforming".into()))
        } else if operation.reshape.is_some() {
            Err(Error(
                "Finish or cancel segment reshape before transforming".into(),
            ))
        } else {
            request.affine().and_then(|affine| {
                let preview = transform_document(&operation.seed, &operation.selection, affine)?;
                if operation.construction_move {
                    topology::validate_fixed(&operation.seed, &preview, &operation.selection)?;
                }
                Ok(preview)
            })
        };
        let operation = self.operation.as_mut().unwrap();
        match result {
            Ok(preview) => {
                operation.preview = Arc::new(preview);
                operation.validation_error = None;
                Ok(())
            }
            Err(error) => {
                operation.validation_error = Some(error.clone());
                Err(error)
            }
        }
    }
    pub fn set_handle_mode(&mut self, mode: HandleMode, symmetrical: bool) -> Result<bool> {
        if self.operation.is_some() {
            return Err(Error("finish or cancel current operation".into()));
        }
        let mut edits: BTreeMap<ObjectId, BTreeMap<AnchorId, BTreeSet<Side>>> = BTreeMap::new();
        for reference in &self.current.selection.selected {
            let id = reference.object();
            if !self.current.selection.edit_scope.contains(&id) {
                return Err(Error("handle modes require Edit scope".into()));
            }
            let object = self.current.document.object(id)?;
            let p = object
                .path
                .as_ref()
                .ok_or_else(|| Error("opaque path".into()))?;
            let mut add = |anchor, side: Option<Side>| {
                let set = edits.entry(id).or_default().entry(anchor).or_default();
                if let Some(side) = side {
                    set.insert(side);
                } else {
                    set.extend([Side::Incoming, Side::Outgoing]);
                }
            };
            match *reference {
                Ref::Anchor(_, a) => add(a, None),
                Ref::Handle(_, a, s) => add(a, Some(s)),
                Ref::Segment(_, s) => {
                    let s = p.segment(s).ok_or_else(|| Error("stale segment".into()))?;
                    add(s.start, None);
                    add(s.end, None);
                }
                Ref::Subpath(_, s) => {
                    for a in &p
                        .subpaths
                        .iter()
                        .find(|sub| sub.id == s)
                        .ok_or_else(|| Error("stale subpath".into()))?
                        .anchors
                    {
                        add(a.id, None);
                    }
                }
                Ref::Object(_) => {
                    return Err(Error("select anchors or handles in Edit Mode".into()));
                }
            }
        }
        if edits.is_empty() {
            return Err(Error("select anchors or handles".into()));
        }
        let mut document = (*self.current.document).clone();
        for (id, mut edits) in edits {
            if symmetrical {
                for sides in edits.values_mut() {
                    sides.extend([Side::Incoming, Side::Outgoing]);
                }
            }
            document.check_editable(id, true)?;
            let mut path = document.object(id)?.path.clone().unwrap();
            handles::materialize_lines(&mut path, &edits)?;
            let mut drivers = BTreeMap::new();
            for sub in &mut path.subpaths {
                let len = sub.anchors.len();
                for (i, a) in sub.anchors.iter_mut().enumerate() {
                    if let Some(sides) = edits.get(&a.id) {
                        if symmetrical && (!sub.closed && (i == 0 || i + 1 == len)) {
                            return Err(Error(
                                "Symmetrical requires two actual cubic sides".into(),
                            ));
                        }
                        a.symmetrical = symmetrical;
                        if symmetrical {
                            a.incoming = HandleMode::Aligned;
                            a.outgoing = HandleMode::Aligned;
                        } else {
                            if sides.contains(&Side::Incoming) {
                                a.incoming = mode;
                            }
                            if sides.contains(&Side::Outgoing) {
                                a.outgoing = mode;
                            }
                        }
                        let driver = match self.current.selection.active {
                            Some(Ref::Handle(_, active, side))
                                if active == a.id && sides.contains(&side) =>
                            {
                                side
                            }
                            _ if sides.len() == 1 => *sides.first().unwrap(),
                            _ => Side::Incoming,
                        };
                        drivers.insert(a.id, driver);
                    }
                }
            }
            let original = document.object(id)?.path.as_ref().unwrap();
            let mut frontier = handles::constraint_frontier(original, &path);
            frontier.extend(edits.keys().copied());
            handles::regenerate_affected(&mut path, &drivers, &frontier)?;
            document = document.author_geometry(id, &path)?;
        }
        self.operation = Some(Operation {
            reference_transform: false,
            captured: self.current.clone(),
            seed: self.current.document.clone(),
            preview: Arc::new(document),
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
    pub fn cancel(&mut self) -> bool {
        self.operation.take().is_some()
    }
    /// Confirm one changed aggregate; selection/viewport/no-op changes create no document entry.
    pub fn confirm(&mut self) -> Result<bool> {
        let operation = self
            .operation
            .as_ref()
            .ok_or_else(|| Error("no active operation".into()))?;
        if operation.captured.revision != self.current.revision {
            return Err(Error("stale operation revision".into()));
        }
        if operation
            .drawing
            .as_ref()
            .is_some_and(|d| d.point_count() < 2)
        {
            return Err(Error("place at least two points before finishing".into()));
        }
        if let Some(error) = &operation.validation_error {
            return Err(error.clone());
        }
        if operation.preview.source() == operation.captured.document.source() {
            self.operation = None;
            return Ok(false);
        }
        self.publish_operation()
    }
    /// Private one-history finalizer; conversion plans already establish changed/no-op on workers.
    fn publish_operation(&mut self) -> Result<bool> {
        let next = self
            .next_revision
            .checked_add(1)
            .ok_or_else(|| Error("revision space exhausted".into()))?;
        let operation = self.operation.take().unwrap();
        let mut selection = operation.selection;
        if operation.construction_move && !operation.captured.edit_mode {
            selection.selected = selection
                .selected
                .iter()
                .map(|r| Ref::Object(r.object()))
                .collect();
            selection.active = selection.active.map(|r| Ref::Object(r.object()));
            selection.edit_scope = operation.captured.selection.edit_scope.clone();
        }
        let after = Arc::new(SnapshotData {
            document: operation.preview,
            selection,
            revision: Revision(self.next_revision),
            edit_mode: operation
                .drawing
                .as_ref()
                .map(|d| d.in_edit_mode)
                .unwrap_or(operation.captured.edit_mode),
        });
        self.next_revision = next;
        self.history.truncate(self.cursor);
        self.visibility.reverse_handles(&operation.reversed_handles);
        self.visibility
            .relocate(&operation.relocated_refs, &operation.captured.document);
        self.visibility.inherit_hidden(
            &operation.visibility_copies,
            &operation.relocated_refs,
            false,
        );
        self.history.push(Entry {
            before: operation.captured,
            after: after.clone(),
            reversed_handles: operation.reversed_handles,
            relocated_refs: operation.relocated_refs,
            focus_adoption: operation.focus_adoption.clone(),
            visibility_copies: operation.visibility_copies,
        });
        self.cursor = self.history.len();
        self.state_nonce = self.state_nonce.wrapping_add(1);
        self.current = after;
        self.reconcile_visibility_with(true, operation.focus_adoption.as_ref());
        Ok(true)
    }
    pub fn undo(&mut self) -> UndoEffect {
        if self.operation.as_ref().is_some_and(|o| o.drawing.is_some()) {
            return if self.undo_drawing().unwrap_or(false) {
                UndoEffect::DrawingUndone
            } else {
                UndoEffect::NoChange
            };
        }
        if self.cancel() {
            return UndoEffect::CancelledPreview;
        }
        if self.cursor == 0 {
            return UndoEffect::NoChange;
        }
        self.cursor -= 1;
        self.state_nonce = self.state_nonce.wrapping_add(1);
        self.visibility
            .reverse_handles(&self.history[self.cursor].reversed_handles);
        self.visibility.inherit_hidden(
            &self.history[self.cursor].visibility_copies,
            &self.history[self.cursor].relocated_refs,
            true,
        );
        let inverse = self.history[self.cursor]
            .relocated_refs
            .iter()
            .map(|(a, b)| (*b, *a))
            .collect();
        self.visibility.relocate(&inverse, &self.current.document);
        self.current = self.history[self.cursor].before.clone();
        self.reconcile_visibility(false);
        UndoEffect::Undone
    }
    pub fn redo(&mut self) -> UndoEffect {
        if self.operation.as_ref().is_some_and(|o| o.drawing.is_some()) {
            return if self.redo_drawing().unwrap_or(false) {
                UndoEffect::DrawingRedone
            } else {
                UndoEffect::NoChange
            };
        }
        if self.cancel() {
            return UndoEffect::CancelledPreview;
        }
        if self.cursor == self.history.len() {
            return UndoEffect::NoChange;
        }
        self.state_nonce = self.state_nonce.wrapping_add(1);
        self.visibility
            .reverse_handles(&self.history[self.cursor].reversed_handles);
        self.visibility.relocate(
            &self.history[self.cursor].relocated_refs,
            &self.current.document,
        );
        self.visibility.inherit_hidden(
            &self.history[self.cursor].visibility_copies,
            &self.history[self.cursor].relocated_refs,
            false,
        );
        self.current = self.history[self.cursor].after.clone();
        let adoption = self.history[self.cursor].focus_adoption.clone();
        self.reconcile_visibility_with(adoption.is_some(), adoption.as_ref());
        self.cursor += 1;
        UndoEffect::Redone
    }
    /// Serialization ticket for the committed revision only; host IO must complete/cancel a modal edit first.
    pub fn save_snapshot(&self) -> Result<SaveSnapshot> {
        if self.operation.is_some() {
            return Err(Error("finish or cancel modal edit before Save".into()));
        }
        Ok(SaveSnapshot {
            session: self.id,
            revision: self.current.revision,
            document: self.current.document.clone(),
        })
    }
    /// Call only after successful host write. Later edits remain dirty; failures never call this method.
    pub fn mark_saved(&mut self, ticket: &SaveSnapshot) -> Result<()> {
        if ticket.session != self.id {
            return Err(Error("save ticket belongs to another session".into()));
        }
        self.saved = ticket.revision;
        Ok(())
    }
}
fn validate_selection(document: &SvgDocument, selection: &Selection) -> Result<()> {
    for reference in selection.selected.iter().chain(selection.active.iter()) {
        let object = document.object(reference.object())?;
        let valid = match *reference {
            Ref::Object(_) => true,
            Ref::Subpath(_, id) => object
                .path
                .as_ref()
                .is_some_and(|p| p.subpaths.iter().any(|s| s.id == id)),
            Ref::Segment(_, id) => object
                .path
                .as_ref()
                .is_some_and(|p| p.segment(id).is_some()),
            Ref::Anchor(_, id) | Ref::Handle(_, id, _) => {
                object.path.as_ref().is_some_and(|p| p.anchor(id).is_some())
            }
        };
        if !valid {
            return Err(Error("stale selection reference".into()));
        }
    }
    for id in &selection.edit_scope {
        document.check_editable(*id, false)?;
    }
    Ok(())
}
#[derive(Default)]
struct Targets {
    anchors: BTreeSet<AnchorId>,
    handles: BTreeSet<(AnchorId, Side)>,
}
fn transform_document(
    document: &SvgDocument,
    selection: &Selection,
    delta: Affine<Document, Document>,
) -> Result<SvgDocument> {
    transform_document_plan(document, selection, delta, &BTreeMap::new())
}
fn transform_document_plan(
    document: &SvgDocument,
    selection: &Selection,
    delta: Affine<Document, Document>,
    plan: &BTreeMap<Ref, Affine<Document, Document>>,
) -> Result<SvgDocument> {
    transform_document_plan_inner(document, selection, delta, plan, false)
}
fn transform_document_plan_inner(
    document: &SvgDocument,
    selection: &Selection,
    delta: Affine<Document, Document>,
    plan: &BTreeMap<Ref, Affine<Document, Document>>,
    author: bool,
) -> Result<SvgDocument> {
    finite(&delta.values())?;
    let mut whole = BTreeSet::new();
    let mut targets: BTreeMap<ObjectId, Targets> = BTreeMap::new();
    for reference in &selection.selected {
        if let Ref::Object(id) = reference {
            whole.insert(*id);
        }
    }
    for reference in &selection.selected {
        let id = reference.object();
        if whole.contains(&id) {
            continue;
        }
        if !selection.edit_scope.contains(&id) {
            return Err(Error("partial target is outside edit scope".into()));
        }
        document.check_editable(id, true)?;
        let object = document.object(id)?;
        let path = object.path.as_ref().unwrap();
        let t = targets.entry(id).or_default();
        match *reference {
            Ref::Subpath(_, sid) => {
                let s = path
                    .subpaths
                    .iter()
                    .find(|s| s.id == sid)
                    .ok_or_else(|| Error("unknown subpath".into()))?;
                t.anchors.extend(s.anchors.iter().map(|a| a.id));
            }
            Ref::Segment(_, sid) => {
                let s = path
                    .segment(sid)
                    .ok_or_else(|| Error("unknown segment".into()))?;
                t.anchors.extend([s.start, s.end]);
            }
            Ref::Anchor(_, aid) => {
                t.anchors.insert(aid);
            }
            Ref::Handle(_, aid, side) => {
                t.handles.insert((aid, side));
            }
            Ref::Object(_) => unreachable!(),
        }
    }
    let mut result = document.clone();
    for id in &whole {
        result = result.transform_objects(
            &BTreeSet::from([*id]),
            plan.get(&Ref::Object(*id)).copied().unwrap_or(delta),
        )?;
    }
    for (id, t) in targets {
        let object = document.object(id)?;
        let path = object.path.as_ref().unwrap();
        path.validate()?;
        // Native arc/quadratic endpoints are deliberately fixed for partial transforms.
        // Equal endpoint deltas alone do not prove retained defining geometry unchanged.
        if let Some(segment) = path.subpaths.iter().flat_map(|s| &s.segments).find(|s| {
            matches!(
                s.kind,
                SegmentKind::Arc { .. } | SegmentKind::Quadratic { .. }
            ) && (t.anchors.contains(&s.start) || t.anchors.contains(&s.end))
        }) {
            let kind = if matches!(segment.kind, SegmentKind::Arc { .. }) {
                "arc"
            } else {
                "quadratic"
            };
            return Err(Error(format!(
                "Native SVG {kind} endpoints stay fixed in node transforms. Select an independent line/cubic node or an actual cubic handle; disable proportional influence that reaches a native arc/quadratic endpoint. No curve has been changed."
            )));
        }
        let mut desired = path.clone();
        let map = object.local_to_document;
        let inverse = map.inverse()?;
        let move_point =
            |p: Point<Local>, delta: Affine<Document, Document>| -> Result<Point<Local>> {
                if delta.values() == Affine::<Document, Document>::identity().values() {
                    return Ok(p);
                }
                let root = checked_document_point(map, p)?;
                let transformed = apply_document_transform(delta, root)?;
                let local = inverse.point(transformed)?;
                // Verify the new point can still be represented under the same source transform.
                let roundtrip = checked_document_point(map, local)?;
                let envelope =
                    128. * f64::EPSILON * transformed.x.abs().max(transformed.y.abs()).max(1.);
                if (roundtrip.x - transformed.x)
                    .abs()
                    .max((roundtrip.y - transformed.y).abs())
                    > envelope
                {
                    return Err(Error("transformed point exceeds numeric envelope".into()));
                }
                Ok(local)
            };
        for (anchor, side) in &t.handles {
            if !path.subpaths.iter().flat_map(|s| &s.segments).any(|seg| {
                matches!(seg.kind, SegmentKind::Cubic { .. })
                    && match side {
                        Side::Incoming => seg.end == *anchor,
                        Side::Outgoing => seg.start == *anchor,
                    }
            }) {
                return Err(Error("selected absent/implicit handle has no cubic control; materialization is not yet supported".into()));
            }
        }
        if delta.values() == Affine::<Document, Document>::identity().values()
            && plan.values().all(|m| m.values() == delta.values())
        {
            continue;
        }
        let mut changed_handles = BTreeSet::new();
        for subpath in &mut desired.subpaths {
            for a in &mut subpath.anchors {
                if t.anchors.contains(&a.id) {
                    a.point = move_point(
                        a.point,
                        plan.get(&Ref::Anchor(id, a.id)).copied().unwrap_or(delta),
                    )?;
                }
            }
            for segment in &mut subpath.segments {
                if let SegmentKind::Cubic { first, second } = &mut segment.kind {
                    if t.anchors.contains(&segment.start)
                        || t.handles.contains(&(segment.start, Side::Outgoing))
                    {
                        let target =
                            if plan.contains_key(&Ref::Handle(id, segment.start, Side::Outgoing)) {
                                Ref::Handle(id, segment.start, Side::Outgoing)
                            } else if t.anchors.contains(&segment.start) {
                                Ref::Anchor(id, segment.start)
                            } else {
                                Ref::Handle(id, segment.start, Side::Outgoing)
                            };
                        let moved =
                            move_point(*first, plan.get(&target).copied().unwrap_or(delta))?;
                        if moved != *first {
                            changed_handles.insert((segment.start, Side::Outgoing));
                        }
                        *first = moved;
                    }
                    if t.anchors.contains(&segment.end)
                        || t.handles.contains(&(segment.end, Side::Incoming))
                    {
                        let target =
                            if plan.contains_key(&Ref::Handle(id, segment.end, Side::Incoming)) {
                                Ref::Handle(id, segment.end, Side::Incoming)
                            } else if t.anchors.contains(&segment.end) {
                                Ref::Anchor(id, segment.end)
                            } else {
                                Ref::Handle(id, segment.end, Side::Incoming)
                            };
                        let moved =
                            move_point(*second, plan.get(&target).copied().unwrap_or(delta))?;
                        if moved != *second {
                            changed_handles.insert((segment.end, Side::Incoming));
                        }
                        *second = moved;
                    }
                }
            }
        }
        let mut drivers = BTreeMap::new();
        for subpath in &mut desired.subpaths {
            for anchor in &mut subpath.anchors {
                let incoming = t.handles.contains(&(anchor.id, Side::Incoming))
                    && changed_handles.contains(&(anchor.id, Side::Incoming))
                    && (!t.anchors.contains(&anchor.id)
                        || plan.contains_key(&Ref::Handle(id, anchor.id, Side::Incoming)));
                let outgoing = t.handles.contains(&(anchor.id, Side::Outgoing))
                    && changed_handles.contains(&(anchor.id, Side::Outgoing))
                    && (!t.anchors.contains(&anchor.id)
                        || plan.contains_key(&Ref::Handle(id, anchor.id, Side::Outgoing)));
                if incoming || outgoing {
                    if anchor.incoming == HandleMode::Automatic {
                        anchor.incoming = HandleMode::Aligned;
                    }
                    if anchor.outgoing == HandleMode::Automatic {
                        anchor.outgoing = HandleMode::Aligned;
                    }
                    if incoming && anchor.incoming == HandleMode::Vector {
                        anchor.incoming = HandleMode::Free;
                    }
                    if outgoing && anchor.outgoing == HandleMode::Vector {
                        anchor.outgoing = HandleMode::Free;
                    }
                    drivers.insert(
                        anchor.id,
                        match selection.active {
                            Some(Ref::Handle(o, a, side))
                                if o == id && a == anchor.id && t.handles.contains(&(a, side)) =>
                            {
                                side
                            }
                            _ => {
                                if incoming {
                                    Side::Incoming
                                } else {
                                    Side::Outgoing
                                }
                            }
                        },
                    );
                }
            }
        }
        let frontier = handles::constraint_frontier(path, &desired);
        handles::regenerate_affected(&mut desired, &drivers, &frontier)?;
        desired.validate()?;
        preserve_native_curves(path, &desired)?;
        result = if author {
            result.author_geometry(id, &desired)?
        } else {
            result.replace_geometry(id, &desired)?
        };
    }
    Ok(result)
}

/// Partial transforms cannot change native arc/quadratic definitions or endpoints.
/// Both paths have validated ordered adjacency. Aligned arrays make this one linear pass,
/// without repeated whole-path anchor/segment scans during every pointer preview.
fn preserve_native_curves(original: &Path, desired: &Path) -> Result<()> {
    let mismatch = || {
        Error("Node transform would change a retained native SVG arc/quadratic; no geometry was committed".into())
    };
    if original.subpaths.len() != desired.subpaths.len() {
        return Err(mismatch());
    }
    for (old, new) in original.subpaths.iter().zip(&desired.subpaths) {
        if old.id != new.id
            || old.closed != new.closed
            || old.anchors.len() != new.anchors.len()
            || old.segments.len() != new.segments.len()
        {
            return Err(mismatch());
        }
        for (i, (a, b)) in old.segments.iter().zip(&new.segments).enumerate() {
            if matches!(
                a.kind,
                SegmentKind::Arc { .. } | SegmentKind::Quadratic { .. }
            ) {
                let end = (i + 1) % old.anchors.len();
                if a != b
                    || old.anchors[i].id != new.anchors[i].id
                    || old.anchors[i].point != new.anchors[i].point
                    || old.anchors[end].id != new.anchors[end].id
                    || old.anchors[end].point != new.anchors[end].point
                {
                    return Err(mismatch());
                }
            }
        }
    }
    Ok(())
}
