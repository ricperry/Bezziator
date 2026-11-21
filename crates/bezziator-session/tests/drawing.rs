use bezziator_core::{primitives::Primitive, *};
use bezziator_session::{DrawingMethod as Method, DrawingPhase as Phase, *};
use bezziator_svg::SvgDocument;
use std::collections::BTreeSet;
fn p(x: f64, y: f64) -> Point<Document> {
    Point::new(x, y).unwrap()
}
fn empty() -> Session {
    Session::new(SvgDocument::parse("<svg xmlns='http://www.w3.org/2000/svg' width='200' height='200'><metadata>keep</metadata></svg>").unwrap())
}
fn continued(start: bool) -> (Session, ObjectId, SubpathId, Vec<AnchorId>) {
    let mut s=Session::new(SvgDocument::parse("<svg xmlns='http://www.w3.org/2000/svg' width='200' height='200'><g transform='translate(10 20) scale(2 -1)'><path id='keep' data-extra='retained' d='m10 20 c5 0 15 0 20 0 s15 5 20 0 m 20 20 l 10 0'/></g><metadata>opaque payload</metadata></svg>").unwrap());
    let o = &s.document().objects()[0];
    let id = o.id;
    let sub = &o.path.as_ref().unwrap().subpaths[0];
    let sid = sub.id;
    let ids = sub.anchors.iter().map(|a| a.id).collect::<Vec<_>>();
    let r = Ref::Anchor(id, if start { ids[0] } else { *ids.last().unwrap() });
    s.set_selection(Selection {
        selected: BTreeSet::from([r]),
        active: Some(r),
        edit_scope: BTreeSet::from([id]),
    })
    .unwrap();
    s.set_edit_mode(true).unwrap();
    (s, id, sid, ids)
}
#[test]
fn discrete_confirmed_controls_hover_and_phase_history() {
    let mut s = empty();
    let original = s.document().source().to_owned();
    s.begin_draw_method(p(10., 10.), true, Method::Curve)
        .unwrap();
    s.draw_place(p(100., 50.)).unwrap();
    assert_eq!(s.drawing_feedback().unwrap().phase, Phase::StartControl);
    let id = s.document().objects()[0].id;
    let a = s.document().objects()[0].path.as_ref().unwrap().subpaths[0].anchors[0].id;
    assert!(matches!(
        s.selection().active,
        Some(Ref::Handle(_, _, Side::Outgoing))
    ));
    s.draw_hover(p(30., 70.)).unwrap();
    assert_eq!(
        handles::handle(
            s.document().object(id).unwrap().path.as_ref().unwrap(),
            a,
            Side::Outgoing
        )
        .unwrap(),
        Point::new(30., 70.).unwrap()
    );
    s.undo_drawing().unwrap();
    assert_eq!(s.drawing_feedback().unwrap().phase, Phase::Endpoint);
    assert!(s.redo_drawing().unwrap());
    assert_eq!(s.drawing_feedback().unwrap().phase, Phase::StartControl);
    s.draw_place(p(35., 15.)).unwrap();
    let confirmed = s.document().clone();
    s.draw_hover(p(90., 90.)).unwrap();
    assert_ne!(s.document(), &confirmed);
    s.finish_draw(false).unwrap();
    assert_eq!(s.document(), &confirmed);
    assert_eq!(s.history_len(), 1);
    assert_eq!(
        s.document().objects()[0].path.as_ref().unwrap().subpaths[0]
            .anchors
            .len(),
        2
    );
    s.undo();
    assert_eq!(s.document().source(), original);
    s.redo();
    assert_eq!(s.document(), &confirmed);
}
#[test]
fn initial_phase_undo_stays_in_owner_hover_retains_redo_and_bad_hover_finishes_confirmed() {
    let mut s = empty();
    let base = s.document().source().to_owned();
    s.begin_draw_method(p(1., 2.), true, Method::Straight)
        .unwrap();
    assert!(s.undo_drawing().unwrap());
    assert_eq!(s.drawing_feedback().unwrap().phase, Phase::Start);
    assert_eq!(s.undo(), UndoEffect::NoChange);
    assert!(s.operation_active());
    s.draw_hover(p(4., 5.)).unwrap();
    assert!(s.can_redo());
    s.redo_drawing().unwrap();
    s.draw_place(p(20., 30.)).unwrap();
    let confirmed = s.document().source().to_owned();
    let mut bad = p(0., 0.);
    bad.x = f64::NAN;
    assert!(s.draw_hover(bad).is_err());
    assert!(s.confirm().is_err());
    assert!(s.finish_draw(false).unwrap());
    assert_eq!(s.document().source(), confirmed);
    s.undo();
    assert_eq!(s.document().source(), base);
    s.begin_draw_method(p(1., 1.), true, Method::Straight)
        .unwrap();
    assert!(!s.finish_draw(false).unwrap());
    assert_eq!(s.document().source(), base);
}
#[test]
fn prepend_append_preserve_compound_transforms_ids_and_opposite_controls() {
    for start in [false, true] {
        let (mut s, id, sid, ids) = continued(start);
        let original = s.document().clone();
        let old = original.object(id).unwrap().path.as_ref().unwrap().clone();
        let other = old.subpaths[1].clone();
        s.begin_continue_drawing(Method::Curve).unwrap();
        assert_eq!(s.document(), &original);
        s.draw_place(p(if start { 10. } else { 140. }, 0.)).unwrap();
        s.draw_place(p(if start { 20. } else { 120. }, -10.))
            .unwrap();
        s.draw_place(p(if start { 0. } else { 145. }, 10.)).unwrap();
        s.finish_draw(false).unwrap();
        let o = s.document().object(id).unwrap();
        assert_eq!(
            o.local_to_document,
            original.object(id).unwrap().local_to_document
        );
        let path = o.path.as_ref().unwrap();
        assert_eq!(path.subpaths[1], other);
        let sub = &path.subpaths[0];
        assert_eq!(sub.id, sid);
        assert_eq!(sub.anchors.len(), 4);
        for a in &old.subpaths[0].anchors {
            assert_eq!(path.anchor(a.id).unwrap().point, a.point)
        }
        for oldseg in &old.subpaths[0].segments {
            assert_eq!(path.segment(oldseg.id).unwrap(), oldseg)
        }
        assert_eq!(
            sub.anchors.iter().filter(|a| ids.contains(&a.id)).count(),
            3
        );
        assert!(s.document().source().contains("data-extra='retained'"));
        assert!(s.document().source().contains("opaque payload"));
        assert_eq!(s.history_len(), 1);
        s.undo();
        assert_eq!(s.document(), &original);
        s.redo();
        assert_eq!(
            s.document()
                .object(id)
                .unwrap()
                .path
                .as_ref()
                .unwrap()
                .subpaths[1],
            other
        );
    }
}
#[test]
fn prepend_pen_control_faces_source_direction() {
    let (mut s, id, _, _) = continued(true);
    s.begin_continue_drawing(Method::Pen).unwrap();
    s.draw_place(p(10., 0.)).unwrap();
    s.draw_handle(p(0., -10.)).unwrap();
    let path = s.document().object(id).unwrap().path.as_ref().unwrap();
    let a = &path.subpaths[0].anchors[0];
    let control = s
        .document()
        .object(id)
        .unwrap()
        .local_to_document
        .point(handles::handle(path, a.id, Side::Outgoing).unwrap())
        .unwrap();
    assert_eq!(control, p(20., 10.));
    s.finish_draw(false).unwrap();
}
#[test]
fn curve_close_reuses_seam_and_confirmed_phases() {
    for start in [false, true] {
        let (mut s, id, _, _) = continued(start);
        let base = s.document().clone();
        s.begin_continue_drawing(Method::Curve).unwrap();
        let close = s.drawing_close_point().unwrap();
        let oldpath = base.object(id).unwrap().path.as_ref().unwrap();
        let opposite = if start {
            oldpath.subpaths[0].anchors.last().unwrap()
        } else {
            &oldpath.subpaths[0].anchors[0]
        };
        assert_eq!(
            close,
            base.object(id)
                .unwrap()
                .local_to_document
                .point(opposite.point)
                .unwrap()
        );
        assert!(!s.draw_close().unwrap());
        assert_eq!(s.drawing_feedback().unwrap().phase, Phase::StartControl);
        s.draw_place(p(80., -10.)).unwrap();
        assert!(s.draw_place(p(50., 30.)).unwrap());
        let sub = &s
            .document()
            .object(id)
            .unwrap()
            .path
            .as_ref()
            .unwrap()
            .subpaths[0];
        assert!(sub.closed);
        assert_eq!(sub.anchors.len(), 3);
        assert_eq!(sub.segments.len(), 3);
        assert_eq!(sub.segments.last().unwrap().end, sub.anchors[0].id);
        s.undo();
        assert_eq!(s.document(), &base);
    }
}
#[test]
fn primitives_enter_scope_and_focus_adopts_only_new_refs() {
    let (mut s, id, _, ids) = continued(false);
    let allowed = BTreeSet::from([id]);
    s.apply_visibility(VisibilityCommand::ToggleFocus, &allowed)
        .unwrap();
    assert!(!s.is_ref_visible(Ref::Anchor(id, ids[0])));
    s.add_primitive(Primitive::Circle, p(80., 80.), 50., true)
        .unwrap();
    let new = s.document().objects().last().unwrap();
    let nid = new.id;
    for a in &new.path.as_ref().unwrap().subpaths[0].anchors {
        assert!(s.is_ref_visible(Ref::Anchor(nid, a.id)));
        for side in [Side::Incoming, Side::Outgoing] {
            assert!(s.is_ref_visible(Ref::Handle(nid, a.id, side)))
        }
    }
    assert!(s.selection().edit_scope.contains(&nid));
    assert!(!s.is_ref_visible(Ref::Anchor(id, ids[0])));
    assert_eq!(s.history_len(), 1);
}
#[test]
fn continuation_guards_and_pen_cancel() {
    let (mut s, _, _, _) = continued(false);
    let source = s.document().source().to_owned();
    s.begin_continue_drawing(Method::Pen).unwrap();
    assert!(!s.finish_draw(false).unwrap());
    assert_eq!(s.document().source(), source);
    let mut sel = s.selection().clone();
    sel.selected
        .extend(sel.edit_scope.iter().map(|id| Ref::Object(*id)));
    s.set_selection(sel).unwrap();
    assert!(s.check_continue_drawing().is_err());
    s.begin_draw(p(1., 1.), true).unwrap();
    s.draw_handle(p(2., 3.)).unwrap();
    s.draw_append(p(5., 6.)).unwrap();
    s.draw_preview_drag(p(9., 4.)).unwrap();
    s.cancel();
    assert_eq!(s.document().source(), source);
}
#[test]
fn closing_generated_opposite_endpoint_adopts_manual_modes_not_unrelated_nodes() {
    for start in [false, true] {
        let (mut s, id, _, ids) = continued(start);
        let mut sel = s.selection().clone();
        sel.selected = BTreeSet::from([
            Ref::Anchor(id, ids[0]),
            Ref::Anchor(id, *ids.last().unwrap()),
        ]);
        s.set_selection(sel).unwrap();
        s.set_handle_mode(HandleMode::Automatic, false).unwrap();
        let before = s.document().clone();
        let endpoint = Ref::Anchor(id, if start { ids[0] } else { *ids.last().unwrap() });
        s.set_selection(Selection {
            selected: BTreeSet::from([endpoint]),
            active: Some(endpoint),
            edit_scope: BTreeSet::from([id]),
        })
        .unwrap();
        s.begin_continue_drawing(Method::Curve).unwrap();
        s.draw_close().unwrap();
        s.draw_place(p(80., -10.)).unwrap();
        s.draw_place(p(40., 30.)).unwrap();
        let path = s.document().object(id).unwrap().path.as_ref().unwrap();
        for a in [ids[0], *ids.last().unwrap()] {
            assert_eq!(path.anchor(a).unwrap().incoming, HandleMode::Aligned);
            assert_eq!(path.anchor(a).unwrap().outgoing, HandleMode::Aligned);
        }
        assert_eq!(
            path.anchor(ids[1]).unwrap(),
            before
                .object(id)
                .unwrap()
                .path
                .as_ref()
                .unwrap()
                .anchor(ids[1])
                .unwrap()
        );
        assert!(s.document().object(id).unwrap().has_authoritative_state());
    }
}

#[test]
fn focused_continuation_never_picks_hidden_opposite_and_adopts_all_new_refs() {
    let (mut s, id, _, ids) = continued(false);
    s.apply_visibility(VisibilityCommand::ToggleFocus, &BTreeSet::from([id]))
        .unwrap();
    assert!(!s.is_ref_visible(Ref::Anchor(id, ids[0])));
    s.begin_continue_drawing(Method::Curve).unwrap();
    assert!(s.drawing_close_point().is_none());
    s.draw_place(p(140., 0.)).unwrap();
    s.draw_place(p(120., -10.)).unwrap();
    s.draw_place(p(135., 10.)).unwrap();
    s.finish_draw(false).unwrap();
    let sub = &s
        .document()
        .object(id)
        .unwrap()
        .path
        .as_ref()
        .unwrap()
        .subpaths[0];
    let new = sub.anchors.last().unwrap().id;
    assert!(s.is_ref_visible(Ref::Anchor(id, new)));
    assert!(s.is_ref_visible(Ref::Segment(id, sub.segments.last().unwrap().id)));
    assert!(s.is_ref_visible(Ref::Handle(id, new, Side::Incoming)));
    assert!(!s.is_ref_visible(Ref::Anchor(id, ids[0])));
    s.begin_continue_drawing(Method::Curve).unwrap();
    assert!(s.drawing_close_point().is_none());
    s.cancel();
}
#[test]
fn same_point_straight_hover_does_not_invent_a_degenerate_edge() {
    let mut s = empty();
    let point = p(280.2985074626866, 30.1492537313433);
    s.begin_draw_method(point, true, Method::Straight).unwrap();
    let first = s.document().source().to_owned();
    s.draw_hover(point).unwrap();
    s.draw_hover(p(300., 40.)).unwrap();
    s.draw_hover(point).unwrap();
    s.draw_hover(point).unwrap();
    assert_eq!(s.document().source(), first);
    assert_eq!(s.drawing_feedback().unwrap().points, 1);
    assert!(!s.drawing_feedback().unwrap().hover);
    s.draw_place(p(310., 40.)).unwrap();
    s.finish_draw(false).unwrap();
    assert_eq!(s.history_len(), 1);
}
#[test]
fn two_node_continuation_close_keeps_private_modes_ids_and_save_reparse() {
    for start in [false, true] {
        let mut s = empty();
        s.begin_draw_method(p(20., 40.), true, Method::Curve)
            .unwrap();
        s.draw_place(p(100., 40.)).unwrap();
        s.draw_place(p(35., 10.)).unwrap();
        s.finish_draw(false).unwrap();
        let doc = SvgDocument::parse(s.document().source().replace(
            "fill=\"none\"",
            "xmlns:keep=\"urn:keep\" keep:nodetypes=\"opaque\" fill=\"none\"",
        ))
        .unwrap();
        s = Session::new(doc);
        s.set_edit_mode(true).unwrap();
        let o = &s.document().objects()[0];
        let id = o.id;
        let sub = &o.path.as_ref().unwrap().subpaths[0];
        let ids = sub.anchors.iter().map(|a| a.id).collect::<Vec<_>>();
        let old_segment = sub.segments[0].id;
        let endpoint = Ref::Anchor(id, if start { ids[0] } else { ids[1] });
        assert_eq!(o.nodetypes.codes.as_deref(), Some("cc"));
        let open = s.document().source().to_owned();
        s.set_selection(Selection {
            selected: BTreeSet::from([endpoint]),
            active: Some(endpoint),
            edit_scope: BTreeSet::from([id]),
        })
        .unwrap();
        s.begin_continue_drawing(Method::Curve).unwrap();
        s.draw_close().unwrap();
        s.draw_place(p(110., 70.)).unwrap();
        s.draw_place(p(10., 70.)).unwrap();
        let saved = s.save_snapshot().unwrap();
        s.mark_saved(&saved).unwrap();
        let loaded = SvgDocument::parse(saved.source()).unwrap();
        let o = loaded.object(id).unwrap();
        assert!(o.has_authoritative_state());
        assert!(o.nodetypes.codes.is_none());
        let sub = &o.path.as_ref().unwrap().subpaths[0];
        assert!(sub.closed);
        assert_eq!(sub.anchors.iter().map(|a| a.id).collect::<Vec<_>>(), ids);
        assert_eq!(sub.segments.len(), 2);
        assert_eq!(sub.segments[0].id, old_segment);
        assert!(
            sub.anchors
                .iter()
                .all(|a| a.incoming == HandleMode::Free && a.outgoing == HandleMode::Free)
        );
        assert!(loaded.source().contains("keep:nodetypes=\"opaque\""));
        assert_eq!(s.history_len(), 1);
        s.undo();
        assert_eq!(s.document().source(), open);
        s.redo();
        assert_eq!(s.document().source(), saved.source());
        assert!(!s.is_dirty());
    }
}
