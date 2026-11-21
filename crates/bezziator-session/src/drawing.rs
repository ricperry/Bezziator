// SPDX-License-Identifier: GPL-3.0-or-later
//! Confirmed drawing phases and hover previews live inside the sole Session operation.
use super::*;
use bezziator_core::primitives::{Primitive, primitive};
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DrawingMethod {
    #[default]
    Pen,
    Straight,
    Curve,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawingPhase {
    Start,
    Endpoint,
    StartControl,
    EndControl,
    Closed,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContinuationEnd {
    Start,
    End,
}
#[derive(Clone, Debug)]
pub struct DrawingFeedback {
    pub method: DrawingMethod,
    pub phase: DrawingPhase,
    pub points: usize,
    pub confirmed_steps: usize,
    pub redo_steps: usize,
    pub hover: bool,
    pub continuation: Option<ContinuationEnd>,
}
#[derive(Clone, Debug)]
struct DrawNode {
    anchor: Anchor,
    incoming: Point<Local>,
    outgoing: Point<Local>,
}
impl DrawNode {
    fn new(id: AnchorId, point: Point<Local>) -> Self {
        Self {
            anchor: Anchor {
                id,
                point,
                incoming: HandleMode::Free,
                outgoing: HandleMode::Free,
                symmetrical: false,
            },
            incoming: point,
            outgoing: point,
        }
    }
}
#[derive(Clone, Debug)]
struct DrawState {
    ids: IdAllocator,
    nodes: Vec<DrawNode>,
    segments: Vec<SegmentId>,
    cubics: BTreeSet<SegmentId>,
    closed: bool,
    phase: DrawingPhase,
    edge: Option<SegmentId>,
    drivers: BTreeMap<AnchorId, Side>,
    requests: BTreeMap<(AnchorId, Side), Point<Local>>,
}
#[derive(Clone, Debug)]
struct Continuation {
    path: Path,
    end: ContinuationEnd,
    original_segments: usize,
}
#[derive(Clone, Debug)]
pub(super) struct DrawBuilder {
    object: ObjectId,
    subpath: SubpathId,
    map: Affine<Local, Document>,
    method: DrawingMethod,
    pub(super) in_edit_mode: bool,
    continuation: Option<Continuation>,
    confirmed: Arc<DrawState>,
    preview: Option<DrawState>,
    past: Vec<Arc<DrawState>>,
    future: Vec<Arc<DrawState>>,
}
impl DrawBuilder {
    pub(super) fn point_count(&self) -> usize {
        self.confirmed.nodes.len()
    }
    pub(super) fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }
    pub(super) fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }
    fn prepend(&self) -> bool {
        self.continuation
            .as_ref()
            .is_some_and(|c| c.end == ContinuationEnd::Start)
    }
    fn visible(&self) -> &DrawState {
        self.preview.as_ref().unwrap_or(&self.confirmed)
    }
    fn active_index(&self, state: &DrawState) -> Option<usize> {
        if state.nodes.is_empty() {
            None
        } else {
            Some(if self.prepend() {
                0
            } else {
                state.nodes.len() - 1
            })
        }
    }
    fn local(&self, point: Point<Document>) -> Result<Point<Local>> {
        let p = self.map.inverse()?.point(point)?;
        let roundtrip = checked_document_point(self.map, p)?;
        let tolerance = 128. * f64::EPSILON * point.x.abs().max(point.y.abs()).max(1.);
        if (roundtrip.x - point.x)
            .abs()
            .max((roundtrip.y - point.y).abs())
            > tolerance
        {
            return Err(Error(
                "Drawing point cannot be represented in this object transform".into(),
            ));
        }
        Ok(p)
    }
    fn path(&self, state: &DrawState) -> Result<Path> {
        let segments = state
            .segments
            .iter()
            .enumerate()
            .map(|(i, id)| {
                let a = &state.nodes[i];
                let b = &state.nodes[(i + 1) % state.nodes.len()];
                Segment {
                    id: *id,
                    start: a.anchor.id,
                    end: b.anchor.id,
                    kind: if state.cubics.contains(id)
                        || a.outgoing != a.anchor.point
                        || b.incoming != b.anchor.point
                    {
                        SegmentKind::Cubic {
                            first: a.outgoing,
                            second: b.incoming,
                        }
                    } else {
                        SegmentKind::Line
                    },
                }
            })
            .collect();
        let sub = Subpath {
            id: self.subpath,
            anchors: state.nodes.iter().map(|n| n.anchor.clone()).collect(),
            segments,
            closed: state.closed,
        };
        let mut path = if let Some(c) = &self.continuation {
            c.path.clone()
        } else {
            Path::default()
        };
        if let Some(s) = path.subpaths.iter_mut().find(|s| s.id == self.subpath) {
            *s = sub
        } else {
            path.subpaths.push(sub)
        }
        path.validate()?;
        Ok(path)
    }
    fn curve_control(&self, state: &DrawState, start: bool) -> Result<(usize, Side)> {
        let edge = state
            .edge
            .ok_or_else(|| Error("No current curve edge".into()))?;
        let i = state.segments.iter().position(|id| *id == edge).unwrap();
        let forward = start != self.prepend();
        Ok(if forward {
            (i, Side::Outgoing)
        } else {
            ((i + 1) % state.nodes.len(), Side::Incoming)
        })
    }
    fn touch(state: &mut DrawState, index: usize, side: Side, point: Point<Local>) {
        let node = &mut state.nodes[index];
        let prior = if side == Side::Incoming {
            node.incoming
        } else {
            node.outgoing
        };
        if prior == point {
            return;
        }
        if node.anchor.incoming == HandleMode::Automatic {
            node.anchor.incoming = HandleMode::Aligned;
        }
        if node.anchor.outgoing == HandleMode::Automatic {
            node.anchor.outgoing = HandleMode::Aligned;
        }
        let mode = if side == Side::Incoming {
            &mut node.anchor.incoming
        } else {
            &mut node.anchor.outgoing
        };
        if *mode == HandleMode::Vector {
            *mode = HandleMode::Free;
        }
        if side == Side::Incoming {
            node.incoming = point
        } else {
            node.outgoing = point
        }
        state.drivers.insert(node.anchor.id, side);
        state.requests.insert((node.anchor.id, side), point);
    }
    fn add_point(&self, state: &mut DrawState, point: Point<Local>) -> Result<()> {
        if state.closed {
            return Err(Error("Stroke is already closed".into()));
        }
        let node = DrawNode::new(AnchorId(state.ids.allocate()?), point);
        if state.nodes.is_empty() {
            state.nodes.push(node);
            state.phase = DrawingPhase::Endpoint;
            return Ok(());
        }
        let edge = SegmentId(state.ids.allocate()?);
        if self.prepend() {
            state.nodes.insert(0, node);
            state.segments.insert(0, edge)
        } else {
            state.nodes.push(node);
            state.segments.push(edge)
        }
        state.edge = Some(edge);
        if self.method == DrawingMethod::Curve {
            state.cubics.insert(edge);
            state.phase = DrawingPhase::StartControl;
        } else {
            state.phase = DrawingPhase::Endpoint;
        }
        Ok(())
    }
    fn close(&self, state: &mut DrawState) -> Result<()> {
        if state.nodes.len() < 2 {
            return Err(Error("Place at least two points before closing".into()));
        }
        if state.closed {
            return Ok(());
        }
        if state.phase != DrawingPhase::Endpoint {
            return Err(Error(
                "Place the current curve controls before closing; Enter finishes confirmed input"
                    .into(),
            ));
        }
        let edge = SegmentId(state.ids.allocate()?);
        state.segments.push(edge);
        state.edge = Some(edge);
        state.closed = true;
        if self.method == DrawingMethod::Curve {
            state.cubics.insert(edge);
            state.phase = DrawingPhase::StartControl
        } else {
            state.phase = DrawingPhase::Closed
        }
        Ok(())
    }
    fn reference(&self, state: &DrawState) -> Option<Ref> {
        if !self.in_edit_mode {
            return Some(Ref::Object(self.object));
        }
        if matches!(
            state.phase,
            DrawingPhase::StartControl | DrawingPhase::EndControl
        ) {
            let (i, side) = self
                .curve_control(state, state.phase == DrawingPhase::StartControl)
                .ok()?;
            Some(Ref::Handle(self.object, state.nodes[i].anchor.id, side))
        } else {
            self.active_index(state)
                .map(|i| Ref::Anchor(self.object, state.nodes[i].anchor.id))
        }
    }
}
impl Session {
    pub fn drawing_points(&self) -> Option<usize> {
        self.operation
            .as_ref()
            .and_then(|o| o.drawing.as_ref().map(DrawBuilder::point_count))
    }
    pub fn drawing_feedback(&self) -> Option<DrawingFeedback> {
        let b = self.operation.as_ref()?.drawing.as_ref()?;
        Some(DrawingFeedback {
            method: b.method,
            phase: b.confirmed.phase,
            points: b.point_count(),
            confirmed_steps: b.past.len(),
            redo_steps: b.future.len(),
            hover: b.preview.is_some(),
            continuation: b.continuation.as_ref().map(|c| c.end),
        })
    }
    pub fn check_continue_drawing(
        &self,
    ) -> Result<(ObjectId, SubpathId, AnchorId, ContinuationEnd)> {
        if !self.current.edit_mode || self.current.selection.selected.len() != 1 {
            return Err(Error(
                "Select exactly one open endpoint in Edit Mode".into(),
            ));
        }
        let Some(Ref::Anchor(id, a)) = self.current.selection.selected.first().copied() else {
            return Err(Error("Continue needs one selected endpoint node".into()));
        };
        if !self.current.selection.edit_scope.contains(&id)
            || !self.is_ref_visible(Ref::Anchor(id, a))
        {
            return Err(Error(
                "Continuation endpoint is outside visible Edit scope".into(),
            ));
        }
        self.current.document.check_editable(id, true)?;
        let o = self.current.document.object(id)?;
        o.local_to_document.inverse()?;
        let p = o.path.as_ref().unwrap();
        let sub = p
            .subpaths
            .iter()
            .find(|s| s.anchors.iter().any(|n| n.id == a))
            .unwrap();
        if sub.closed
            || sub
                .segments
                .iter()
                .any(|s| !matches!(s.kind, SegmentKind::Line | SegmentKind::Cubic { .. }))
        {
            return Err(Error(
                "Continue requires an open line/cubic endpoint".into(),
            ));
        }
        let end = if sub.anchors.first().unwrap().id == a {
            ContinuationEnd::Start
        } else if sub.anchors.last().unwrap().id == a {
            ContinuationEnd::End
        } else {
            return Err(Error("Select an endpoint, not an interior node".into()));
        };
        Ok((id, sub.id, a, end))
    }
    pub fn begin_continue_drawing(&mut self, method: DrawingMethod) -> Result<()> {
        if self.operation.is_some() {
            return Err(Error("Operation already active".into()));
        }
        let (id, sid, _, end) = self.check_continue_drawing()?;
        let o = self.current.document.object(id)?;
        let path = o.path.as_ref().unwrap().clone();
        let sub = path.subpaths.iter().find(|s| s.id == sid).unwrap();
        let nodes = sub
            .anchors
            .iter()
            .map(|a| DrawNode {
                anchor: a.clone(),
                incoming: handles::handle(&path, a.id, Side::Incoming).unwrap_or(a.point),
                outgoing: handles::handle(&path, a.id, Side::Outgoing).unwrap_or(a.point),
            })
            .collect();
        let state = DrawState {
            ids: self.current.document.allocator().clone(),
            nodes,
            segments: sub.segments.iter().map(|s| s.id).collect(),
            cubics: sub
                .segments
                .iter()
                .filter(|s| matches!(s.kind, SegmentKind::Cubic { .. }))
                .map(|s| s.id)
                .collect(),
            closed: false,
            phase: DrawingPhase::Endpoint,
            edge: None,
            drivers: BTreeMap::new(),
            requests: BTreeMap::new(),
        };
        let count = sub.segments.len();
        let builder = DrawBuilder {
            object: id,
            subpath: sid,
            map: o.local_to_document,
            method,
            in_edit_mode: true,
            continuation: Some(Continuation {
                path,
                end,
                original_segments: count,
            }),
            confirmed: Arc::new(state),
            preview: None,
            past: vec![],
            future: vec![],
        };
        self.start_builder(builder)
    }
    fn start_builder(&mut self, builder: DrawBuilder) -> Result<()> {
        let (document, selection, _) = self.draw_candidate(&builder, builder.visible())?;
        self.operation = Some(Operation {
            reference_transform: false,
            captured: self.current.clone(),
            seed: self.current.document.clone(),
            selection,
            preview: Arc::new(document),
            validation_error: None,
            drawing: Some(builder),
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
    pub fn begin_draw(&mut self, point: Point<Document>, in_edit_mode: bool) -> Result<()> {
        self.begin_draw_method(point, in_edit_mode, DrawingMethod::Pen)
    }
    pub fn begin_draw_method(
        &mut self,
        point: Point<Document>,
        in_edit_mode: bool,
        method: DrawingMethod,
    ) -> Result<()> {
        if self.operation.is_some() {
            return Err(Error("Operation already active".into()));
        }
        let mut ids = self.current.document.allocator().clone();
        let object = ObjectId(ids.allocate()?);
        let subpath = SubpathId(ids.allocate()?);
        let empty = Arc::new(DrawState {
            ids,
            nodes: vec![],
            segments: vec![],
            cubics: BTreeSet::new(),
            closed: false,
            phase: DrawingPhase::Start,
            edge: None,
            drivers: BTreeMap::new(),
            requests: BTreeMap::new(),
        });
        let mut builder = DrawBuilder {
            object,
            subpath,
            map: Affine::identity(),
            method,
            in_edit_mode,
            continuation: None,
            confirmed: empty.clone(),
            preview: None,
            past: vec![],
            future: vec![],
        };
        let mut state = (*empty).clone();
        builder.add_point(&mut state, point.cast())?;
        builder.past.push(empty);
        builder.confirmed = Arc::new(state);
        self.start_builder(builder)
    }
    fn draw_candidate(
        &self,
        b: &DrawBuilder,
        state: &DrawState,
    ) -> Result<(SvgDocument, Selection, DrawState)> {
        if state.nodes.is_empty() {
            return Ok((
                (*self.current.document).clone(),
                self.current.selection.clone(),
                state.clone(),
            ));
        }
        if b.continuation
            .as_ref()
            .is_some_and(|c| state.segments.len() == c.original_segments && !state.closed)
        {
            return Ok((
                (*self.current.document).clone(),
                self.current.selection.clone(),
                state.clone(),
            ));
        }
        let mut path = b.path(state)?;
        let mut frontier = if let Some(c) = &b.continuation {
            handles::constraint_frontier(&c.path, &path)
        } else {
            path.subpaths
                .iter()
                .flat_map(|s| s.anchors.iter().map(|a| a.id))
                .collect()
        };
        if let Some(c) = &b.continuation {
            let old = c.path.subpaths.iter().find(|s| s.id == b.subpath).unwrap();
            frontier.insert(if c.end == ContinuationEnd::Start {
                old.anchors[0].id
            } else {
                old.anchors.last().unwrap().id
            });
            if state.closed {
                frontier.extend([old.anchors[0].id, old.anchors.last().unwrap().id]);
            }
        }
        handles::regenerate_affected(&mut path, &state.drivers, &frontier)?;
        path.validate()?;
        for ((id, side), wanted) in &state.requests {
            if let Some(actual) = handles::handle(&path, *id, *side) {
                let anchor = path.anchor(*id).unwrap().point;
                let scale = (wanted.x - anchor.x)
                    .abs()
                    .max((wanted.y - anchor.y).abs())
                    .max(1.);
                if (actual.x - wanted.x).abs().max((actual.y - wanted.y).abs())
                    > 128. * f64::EPSILON * scale
                {
                    return Err(Error(
                        "Drawing control conflicts with its paired handle constraint".into(),
                    ));
                }
            }
        }

        let document = if b.continuation.is_some() {
            self.current
                .document
                .author_subpath_drawing(b.object, b.subpath, &path)?
        } else {
            self.current
                .document
                .append_authored_path(b.object, &path)?
        };
        let mut normalized = state.clone();
        let sub = path.subpaths.iter().find(|s| s.id == b.subpath).unwrap();
        for n in &mut normalized.nodes {
            let a = path.anchor(n.anchor.id).unwrap();
            n.anchor = a.clone();
            if let Some(p) = handles::handle(&path, a.id, Side::Incoming) {
                n.incoming = p
            }
            if let Some(p) = handles::handle(&path, a.id, Side::Outgoing) {
                n.outgoing = p
            }
        }
        let _ = sub;
        let mut selection = self.current.selection.clone();
        if b.in_edit_mode {
            selection.edit_scope.insert(b.object);
        }
        if let Some(r) = b.reference(&normalized) {
            selection.selected = BTreeSet::from([r]);
            selection.active = Some(r);
        }
        Ok((document, selection, normalized))
    }
    fn drawing_update(
        &mut self,
        confirmed: bool,
        edit: impl FnOnce(&DrawBuilder, &mut DrawState) -> Result<()>,
    ) -> Result<()> {
        let mut builder = self
            .operation
            .as_ref()
            .and_then(|o| o.drawing.clone())
            .ok_or_else(|| Error("Drawing is not active".into()))?;
        let mut state = (*builder.confirmed).clone();
        state.requests.clear();
        let result =
            edit(&builder, &mut state).and_then(|()| self.draw_candidate(&builder, &state));
        match result {
            Ok((document, selection, state)) => {
                if confirmed {
                    builder.past.push(builder.confirmed.clone());
                    builder.confirmed = Arc::new(state);
                    builder.future.clear();
                    builder.preview = None;
                } else {
                    builder.preview = Some(state);
                }
                let o = self.operation.as_mut().unwrap();
                o.drawing = Some(builder);
                o.preview = Arc::new(document);
                o.selection = selection;
                o.validation_error = None;
                Ok(())
            }
            Err(e) => {
                self.invalidate_preview(e.clone());
                Err(e)
            }
        }
    }
    pub fn draw_place(&mut self, point: Point<Document>) -> Result<bool> {
        let phase = self
            .drawing_feedback()
            .ok_or_else(|| Error("Drawing is not active".into()))?
            .phase;
        self.drawing_update(true, |b, s| {
            let point = b.local(point)?;
            match phase {
                DrawingPhase::Start | DrawingPhase::Endpoint => b.add_point(s, point)?,
                DrawingPhase::StartControl | DrawingPhase::EndControl => {
                    let (i, side) = b.curve_control(s, phase == DrawingPhase::StartControl)?;
                    DrawBuilder::touch(s, i, side, point);
                    s.phase = if phase == DrawingPhase::StartControl {
                        DrawingPhase::EndControl
                    } else if s.closed {
                        DrawingPhase::Closed
                    } else {
                        DrawingPhase::Endpoint
                    };
                }
                DrawingPhase::Closed => return Err(Error("Stroke is closed; finish it".into())),
            }
            Ok(())
        })?;
        if self
            .drawing_feedback()
            .is_some_and(|f| f.phase == DrawingPhase::Closed)
        {
            self.finish_draw(false)
        } else {
            Ok(false)
        }
    }
    pub fn draw_append(&mut self, point: Point<Document>) -> Result<()> {
        self.draw_place(point).map(|_| ())
    }
    pub fn draw_hover(&mut self, point: Point<Document>) -> Result<()> {
        // A stationary pointer previews no new edge. In particular, never feed a
        // duplicate endpoint into the existing conservative host-indexing guard.
        let stationary = self
            .operation
            .as_ref()
            .and_then(|o| o.drawing.as_ref())
            .is_some_and(|b| {
                let s = &b.confirmed;
                s.phase == DrawingPhase::Endpoint
                    && b.active_index(s)
                        .is_some_and(|i| b.local(point).is_ok_and(|p| p == s.nodes[i].anchor.point))
            });
        if stationary {
            return self.discard_drawing_hover();
        }
        self.drawing_update(false, |b, s| {
            let p = b.local(point)?;
            match s.phase {
                DrawingPhase::Start | DrawingPhase::Endpoint => {
                    let phase = s.phase;
                    b.add_point(s, p)?;
                    s.phase = phase;
                }
                DrawingPhase::StartControl | DrawingPhase::EndControl => {
                    let (i, side) = b.curve_control(s, s.phase == DrawingPhase::StartControl)?;
                    DrawBuilder::touch(s, i, side, p)
                }
                DrawingPhase::Closed => (),
            }
            Ok(())
        })
    }
    pub fn draw_preview_drag(&mut self, control: Point<Document>) -> Result<()> {
        self.drawing_update(false, |b, s| b.pen_control(s, control))
    }
    pub fn draw_handle(&mut self, control: Point<Document>) -> Result<()> {
        self.drawing_update(true, |b, s| b.pen_control(s, control))
    }
    pub fn draw_confirm_preview(&mut self) -> Result<()> {
        let preview = self
            .operation
            .as_ref()
            .and_then(|o| o.drawing.as_ref())
            .and_then(|b| b.preview.clone());
        if let Some(preview) = preview {
            self.drawing_update(true, |_, s| {
                *s = preview;
                Ok(())
            })?;
        }
        Ok(())
    }
    pub fn drawing_close_point(&self) -> Option<Point<Document>> {
        let b = self.operation.as_ref()?.drawing.as_ref()?;
        let s = &b.confirmed;
        if s.phase != DrawingPhase::Endpoint || s.nodes.len() < 2 {
            return None;
        }
        let i = if b.prepend() { s.nodes.len() - 1 } else { 0 };
        if !self.is_ref_visible(Ref::Anchor(b.object, s.nodes[i].anchor.id)) {
            return None;
        }
        b.map.point(s.nodes[i].anchor.point).ok()
    }
    pub fn draw_close(&mut self) -> Result<bool> {
        self.drawing_update(true, |b, s| b.close(s))?;
        if self
            .drawing_feedback()
            .is_some_and(|f| f.phase == DrawingPhase::Closed)
        {
            self.finish_draw(false)
        } else {
            Ok(false)
        }
    }
    pub fn finish_draw(&mut self, close: bool) -> Result<bool> {
        if self.drawing_points().is_none() {
            return Err(Error("Drawing is not active".into()));
        }
        if close {
            self.drawing_update(true, |b, s| b.close(s))?;
        }
        self.discard_drawing_hover()?;
        if self.drawing_points().is_some_and(|n| n < 2) {
            self.cancel();
            return Ok(false);
        }
        self.confirm()
    }
    pub fn discard_drawing_hover(&mut self) -> Result<()> {
        let b = self
            .operation
            .as_ref()
            .and_then(|o| o.drawing.as_ref())
            .ok_or_else(|| Error("Drawing is not active".into()))?;
        let (doc, selection, _) = self.draw_candidate(b, &b.confirmed)?;
        let o = self.operation.as_mut().unwrap();
        o.preview = Arc::new(doc);
        o.selection = selection;
        o.drawing.as_mut().unwrap().preview = None;
        o.validation_error = None;
        Ok(())
    }
    fn drawing_history(&mut self, redo: bool) -> Result<bool> {
        let mut b = self
            .operation
            .as_ref()
            .and_then(|o| o.drawing.clone())
            .ok_or_else(|| Error("Drawing is not active".into()))?;
        let state = if redo { b.future.pop() } else { b.past.pop() };
        let changed = state.is_some();
        if let Some(state) = state {
            if redo {
                b.past.push(b.confirmed.clone())
            } else {
                b.future.push(b.confirmed.clone())
            }
            b.confirmed = state;
        }
        b.preview = None;
        let (doc, selection, _) = self.draw_candidate(&b, &b.confirmed)?;
        let o = self.operation.as_mut().unwrap();
        o.drawing = Some(b);
        o.preview = Arc::new(doc);
        o.selection = selection;
        o.validation_error = None;
        Ok(changed)
    }
    pub fn undo_drawing(&mut self) -> Result<bool> {
        self.drawing_history(false)
    }
    pub fn redo_drawing(&mut self) -> Result<bool> {
        self.drawing_history(true)
    }
    pub fn add_primitive(
        &mut self,
        kind: Primitive,
        center: Point<Document>,
        size: f64,
        in_edit_mode: bool,
    ) -> Result<bool> {
        if self.operation.is_some() {
            return Err(Error("Finish or cancel current drawing first".into()));
        }
        let (object, path) = primitive(
            kind,
            center,
            size,
            &mut self.current.document.allocator().clone(),
        )?;
        let document = self.current.document.append_authored_path(object, &path)?;
        let mut selection = self.current.selection.clone();
        if in_edit_mode {
            selection.edit_scope.insert(object);
            selection.selected = path.subpaths[0]
                .anchors
                .iter()
                .map(|a| Ref::Anchor(object, a.id))
                .collect();
            selection.active = path.subpaths[0]
                .anchors
                .first()
                .map(|a| Ref::Anchor(object, a.id));
        } else {
            selection.selected = BTreeSet::from([Ref::Object(object)]);
            selection.active = Some(Ref::Object(object));
        }
        self.operation = Some(Operation {
            reference_transform: false,
            captured: self.current.clone(),
            seed: self.current.document.clone(),
            preview: Arc::new(document),
            selection,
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
impl DrawBuilder {
    fn pen_control(&self, s: &mut DrawState, control: Point<Document>) -> Result<()> {
        let i = self
            .active_index(s)
            .ok_or_else(|| Error("Place a point first".into()))?;
        let control = self.local(control)?;
        let p = s.nodes[i].anchor.point;
        let existing = self
            .continuation
            .as_ref()
            .is_some_and(|c| c.path.anchor(s.nodes[i].anchor.id).is_some());
        if existing {
            let side = if self.prepend() {
                Side::Incoming
            } else {
                Side::Outgoing
            };
            DrawBuilder::touch(s, i, side, control);
        } else {
            let mirror = Point::new(p.x + (p.x - control.x), p.y + (p.y - control.y))?;
            let side = if self.prepend() {
                Side::Incoming
            } else {
                Side::Outgoing
            };
            s.nodes[i].incoming = if self.prepend() { control } else { mirror };
            s.nodes[i].outgoing = if self.prepend() { mirror } else { control };
            s.nodes[i].anchor.incoming = HandleMode::Aligned;
            s.nodes[i].anchor.outgoing = HandleMode::Aligned;
            s.drivers.insert(s.nodes[i].anchor.id, side);
            for side in [Side::Incoming, Side::Outgoing] {
                s.requests.insert(
                    (s.nodes[i].anchor.id, side),
                    if side == Side::Incoming {
                        s.nodes[i].incoming
                    } else {
                        s.nodes[i].outgoing
                    },
                );
            }
        }
        Ok(())
    }
}
