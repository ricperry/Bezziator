// SPDX-License-Identifier: GPL-3.0-or-later
use bezziator_core::*;
use bezziator_session::{Session, editing::*};
use bezziator_svg::*;
fn setup(body: &str) -> Session {
    let mut s=Session::new(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' xmlns:k='urn:keep'><metadata><k:payload>unchanged</k:payload></metadata>{body}</svg>")).unwrap());
    s.set_edit_mode(true).unwrap();
    s
}
fn handle(s: &Session, o: usize, a: usize, side: Side) -> Ref {
    let o = &s.document().objects()[o];
    Ref::Handle(
        o.id,
        o.path.as_ref().unwrap().subpaths[0].anchors[a].id,
        side,
    )
}
fn select(s: &mut Session, refs: Vec<Ref>) {
    s.set_selection(Selection {
        active: refs.first().copied(),
        selected: refs.into_iter().collect(),
        edit_scope: s.document().objects().iter().map(|o| o.id).collect(),
    })
    .unwrap()
}
fn point(s: &Session, r: Ref) -> Point<Document> {
    let Ref::Handle(id, a, side) = r else {
        panic!()
    };
    let o = s.document().object(id).unwrap();
    o.local_to_document
        .point(handles::handle(o.path.as_ref().unwrap(), a, side).unwrap())
        .unwrap()
}
fn near(a: f64, b: f64) {
    assert!(
        (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.),
        "{a} != {b}"
    )
}
fn settings(kind: HandleMoveConstraint) -> EditSettings {
    EditSettings {
        handle_move_constraint: kind,
        ..Default::default()
    }
}
#[test]
fn captured_toggles_signed_projection_and_actual_readout() {
    let mut s = setup("<path d='M40 70C80 30 140 50 180 70'/>");
    let h = handle(&s, 0, 0, Side::Outgoing);
    select(&mut s, vec![h]);
    let original = s.document().clone();
    let selection = s.selection().clone();
    s.begin_transform().unwrap();
    let motion = Motion::Move { x: 20., y: 0. };
    let ctx = s
        .preview_edit(motion, &settings(HandleMoveConstraint::Angle))
        .unwrap();
    near(point(&s, h).x, 90.);
    near(point(&s, h).y, 20.);
    let Some(Motion::Move { x, y }) = ctx.resolved else {
        panic!()
    };
    near(x, 10.);
    near(y, -10.);
    let angle = s.document().clone();
    s.preview_edit(motion, &settings(HandleMoveConstraint::Free))
        .unwrap();
    near(point(&s, h).x, 100.);
    near(point(&s, h).y, 30.);
    s.preview_edit(motion, &settings(HandleMoveConstraint::Length))
        .unwrap();
    let p = point(&s, h);
    near((p.x - 40.).hypot(p.y - 70.), 40_f64.hypot(40.));
    s.preview_edit(motion, &settings(HandleMoveConstraint::Angle))
        .unwrap();
    assert_eq!(s.document(), &angle);
    assert_eq!(s.committed_document(), &original);
    assert_eq!(s.history_len(), 0);
    assert_eq!(s.selection(), &selection);
    s.cancel();
    assert_eq!(s.document(), &original);
    let mut s = setup("<path d='M0 0C10 0 20 0 30 0'/>");
    let h = handle(&s, 0, 0, Side::Outgoing);
    select(&mut s, vec![h]);
    s.begin_transform().unwrap();
    s.preview_edit(
        Motion::Move { x: -25., y: 7. },
        &settings(HandleMoveConstraint::Angle),
    )
    .unwrap();
    assert_eq!(point(&s, h), Point::new(-15., 0.).unwrap());
}
#[test]
fn fixed_radius_under_reflection_numeric_axes_and_history() {
    let mut s = setup(
        "<g transform='translate(80 20) matrix(-2 .3 .4 3 0 0)'><path d='M0 0C10 5 20 0 30 0'/></g><path d='M40 70C80 30 140 50 180 70'/>",
    );
    let a = handle(&s, 0, 0, Side::Outgoing);
    let b = handle(&s, 1, 0, Side::Outgoing);
    select(&mut s, vec![b, a]);
    let before = s.document().clone();
    let selection = s.selection().clone();
    let originals = [point(&s, a), point(&s, b)];
    s.begin_transform().unwrap();
    let mut numeric = NumericFields::default();
    for c in "20".chars() {
        numeric.push(c)
    }
    numeric.tab();
    numeric.push('5');
    let motion = numeric
        .motion(Motion::Move { x: 0., y: 0. }, Axis::X, Affine::identity())
        .unwrap();
    let mut cfg = settings(HandleMoveConstraint::Angle);
    cfg.axis = Axis::X;
    cfg.numeric = true;
    s.preview_edit(motion, &cfg).unwrap();
    near(point(&s, b).x, 90.);
    near(point(&s, b).y, 20.);
    cfg.handle_move_constraint = HandleMoveConstraint::Length;
    s.preview_edit(Motion::Move { x: 20., y: 5. }, &cfg)
        .unwrap();
    for (r, p) in [a, b].into_iter().zip(originals) {
        let Ref::Handle(id, anchor, _) = r else {
            panic!()
        };
        let o = s.document().object(id).unwrap();
        let anchor = o
            .local_to_document
            .point(o.path.as_ref().unwrap().anchor(anchor).unwrap().point)
            .unwrap();
        let now = point(&s, r);
        near(
            (now.x - anchor.x).hypot(now.y - anchor.y),
            (p.x - anchor.x).hypot(p.y - anchor.y),
        );
    }
    assert!(s.confirm().unwrap());
    let after = s.document().clone();
    assert_eq!(s.history_len(), 1);
    assert_eq!(s.selection(), &selection);
    assert!(
        s.document()
            .source()
            .contains("<k:payload>unchanged</k:payload>")
    );
    let ticket = s.save_snapshot().unwrap();
    s.mark_saved(&ticket).unwrap();
    s.undo();
    assert_eq!(s.document(), &before);
    assert_eq!(s.selection(), &selection);
    s.redo();
    assert_eq!(s.document(), &after);
    assert!(!s.is_dirty());
}
#[test]
fn undefined_directions_and_zero_moves_preserve_seed_modes() {
    for collapsed in [true, false] {
        let raw = if collapsed {
            "M0 0C0 0 20 0 30 0"
        } else {
            "M0 0C10 0 20 0 30 0"
        };
        let mut s = setup(&format!("<path d='{raw}'/>"));
        let o = &s.document().objects()[0];
        let mut path = o.path.clone().unwrap();
        path.subpaths[0].anchors[0].outgoing = HandleMode::Automatic;
        let doc = s.document().author_geometry(o.id, &path).unwrap();
        s = Session::new(doc);
        s.set_edit_mode(true).unwrap();
        let h = handle(&s, 0, 0, Side::Outgoing);
        select(&mut s, vec![h]);
        let before = s.document().clone();
        s.begin_transform().unwrap();
        for kind in [HandleMoveConstraint::Angle, HandleMoveConstraint::Length] {
            let cfg = settings(kind);
            let zero = s.preview_edit(Motion::Move { x: 0., y: 0. }, &cfg).unwrap();
            assert_eq!(s.document(), &before);
            if collapsed {
                assert!(zero.handle_notice.is_some())
            }
            let delta = if collapsed {
                Motion::Move { x: 5., y: 7. }
            } else if kind == HandleMoveConstraint::Length {
                Motion::Move { x: -10., y: 0. }
            } else {
                Motion::Move { x: 0., y: 7. }
            };
            let ctx = s.preview_edit(delta, &cfg).unwrap();
            assert_eq!(s.document(), &before);
            if kind == HandleMoveConstraint::Length {
                assert!(ctx.handle_notice.is_some())
            }
        }
        assert!(!s.confirm().unwrap());
        assert_eq!(s.history_len(), 0);
        assert!(!s.is_dirty());
    }
}
#[test]
fn strict_eligibility_and_pair_errors_preserve_last_preview() {
    let mut s = setup("<path d='M0 0C10 0 20 0 30 0'/>");
    let h = handle(&s, 0, 0, Side::Outgoing);
    let Ref::Handle(id, a, _) = h else { panic!() };
    select(&mut s, vec![h, Ref::Anchor(id, a)]);
    assert!(s.check_handle_move_constraint().is_err());
    s.begin_transform().unwrap();
    s.preview_edit(
        Motion::Move { x: 3., y: 4. },
        &settings(HandleMoveConstraint::Free),
    )
    .unwrap();
    let previous = s.document().clone();
    assert!(
        s.preview_edit(
            Motion::Move { x: 3., y: 4. },
            &settings(HandleMoveConstraint::Angle)
        )
        .is_err()
    );
    assert_eq!(s.document(), &previous);
    assert!(s.confirm().is_err());
    s.cancel();
    let mut s = setup("<path d='M0 0C10 0 20 0 30 0C40 0 50 0 60 0'/>");
    let o = &s.document().objects()[0];
    let mut p = o.path.clone().unwrap();
    let a = &mut p.subpaths[0].anchors[1];
    a.incoming = HandleMode::Aligned;
    a.outgoing = HandleMode::Aligned;
    a.symmetrical = true;
    s = Session::new(s.document().author_geometry(o.id, &p).unwrap());
    s.set_edit_mode(true).unwrap();
    let incoming = handle(&s, 0, 1, Side::Incoming);
    let outgoing = handle(&s, 0, 1, Side::Outgoing);
    select(&mut s, vec![incoming, outgoing]);
    let before = s.document().clone();
    s.begin_transform().unwrap();
    assert!(
        s.preview_edit(
            Motion::Move { x: 0., y: 5. },
            &settings(HandleMoveConstraint::Length)
        )
        .unwrap_err()
        .0
        .contains("constraints")
    );
    assert_eq!(s.document(), &before);
    s.cancel();
    select(&mut s, vec![incoming]);
    s.begin_transform().unwrap();
    s.preview_edit(
        Motion::Move { x: 0., y: 5. },
        &settings(HandleMoveConstraint::Length),
    )
    .unwrap();
    near(point(&s, incoming).y, -point(&s, outgoing).y);
    s.cancel();
    assert_eq!(s.document(), &before);
}
#[test]
fn snapping_uses_projected_reference_and_rejects_incompatible_latches() {
    let mut s = setup(
        "<path d='M0 0C10 10 20 20 30 30'/><path d='M100 0C100 10 110 10 110 20'/><path d='M15 15L15 20'/><path d='M13 12L13 20'/>",
    );
    let a = handle(&s, 0, 0, Side::Outgoing);
    let b = handle(&s, 1, 0, Side::Outgoing);
    select(&mut s, vec![a, b]);
    s.begin_transform().unwrap();
    let mut cfg = settings(HandleMoveConstraint::Angle);
    cfg.snap = true;
    cfg.grid = 0.;
    s.preview_edit(Motion::Move { x: 4., y: 1. }, &cfg).unwrap();
    assert_eq!(
        s.snap_feedback().unwrap().point,
        Point::new(15., 15.).unwrap()
    );
    near(point(&s, a).x, 15.);
    near(point(&s, a).y, 15.);
    assert_eq!(point(&s, b), Point::new(100., 15.).unwrap());
    cfg.handle_move_constraint = HandleMoveConstraint::Length;
    s.preview_edit(Motion::Move { x: 4., y: 1. }, &cfg).unwrap();
    assert!(s.snap_feedback().is_none());
    near(point(&s, a).x.hypot(point(&s, a).y), 10_f64.hypot(10.));
    s.cancel();
    let mut s = setup("<path d='M0 0C10 0 20 0 30 0'/><path d='M8 6L8 16'/><path d='M9 5L9 20'/>");
    let h = handle(&s, 0, 0, Side::Outgoing);
    select(&mut s, vec![h]);
    s.begin_transform().unwrap();
    let mut cfg = settings(HandleMoveConstraint::Length);
    cfg.snap = true;
    cfg.grid = 0.;
    s.preview_edit(Motion::Move { x: -1., y: 5. }, &cfg)
        .unwrap();
    assert_eq!(
        s.snap_feedback().unwrap().point,
        Point::new(8., 6.).unwrap()
    );
    assert_eq!(point(&s, h), Point::new(8., 6.).unwrap());
}

#[test]
fn locked_snap_must_remain_reachable_after_axis_filtering() {
    let mut s = setup("<path d='M0 0C0 10 10 20 20 20'/><path d='M0 15L5 15'/>");
    let h = handle(&s, 0, 0, Side::Outgoing);
    select(&mut s, vec![h]);
    let original = s.document().clone();
    s.begin_transform().unwrap();
    let mut cfg = settings(HandleMoveConstraint::Angle);
    cfg.axis = Axis::X;
    cfg.snap = true;
    cfg.grid = 0.;
    s.preview_edit(Motion::Move { x: 3., y: 0. }, &cfg).unwrap();
    assert!(s.snap_feedback().is_none());
    assert_eq!(s.document(), &original);
    assert!(!s.confirm().unwrap());
}
#[test]
fn changed_handle_modes_and_absent_scope_checks() {
    let mut s = setup("<path d='M0 0C10 0 20 0 30 0'/>");
    let o = &s.document().objects()[0];
    let mut p = o.path.clone().unwrap();
    p.subpaths[0].anchors[0].incoming = HandleMode::Automatic;
    p.subpaths[0].anchors[0].outgoing = HandleMode::Vector;
    s = Session::new(s.document().author_geometry(o.id, &p).unwrap());
    s.set_edit_mode(true).unwrap();
    let h = handle(&s, 0, 0, Side::Outgoing);
    let opposite = handle(&s, 0, 1, Side::Incoming);
    select(&mut s, vec![h]);
    let before = s.document().clone();
    let untouched = point(&s, opposite);
    s.begin_transform().unwrap();
    s.preview_edit(
        Motion::Move { x: 0., y: 5. },
        &settings(HandleMoveConstraint::Length),
    )
    .unwrap();
    let a = &s.document().objects()[0].path.as_ref().unwrap().subpaths[0].anchors[0];
    assert_eq!(a.incoming, HandleMode::Aligned);
    assert_eq!(a.outgoing, HandleMode::Free);
    assert_eq!(point(&s, opposite), untouched);
    assert!(s.confirm().unwrap());
    assert_eq!(s.history_len(), 1);
    s.undo();
    assert_eq!(s.document(), &before);
    let mut selection = s.selection().clone();
    selection.edit_scope.clear();
    s.set_selection(selection).unwrap();
    assert!(s.check_handle_move_constraint().is_err());
    assert!(s.begin_transform().is_err());
    assert_eq!(s.document(), &before);
    let mut line = setup("<path d='M0 0L10 0'/>");
    let absent = handle(&line, 0, 0, Side::Outgoing);
    select(&mut line, vec![absent]);
    let original = line.document().clone();
    assert!(line.check_handle_move_constraint().is_err());
    assert!(line.begin_transform().is_err());
    assert_eq!(line.document(), &original);
}
#[test]
fn translated_origin_does_not_hide_representable_locked_move() {
    let doc=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' viewBox='10000000000000000 0 100 100'><g transform='translate(10000000000000000 0)'><path d='M0 0C10 0 20 0 30 0'/></g></svg>")).unwrap();
    let mut s = Session::new(doc);
    s.set_edit_mode(true).unwrap();
    let h = handle(&s, 0, 0, Side::Outgoing);
    select(&mut s, vec![h]);
    let before = s.document().clone();
    s.begin_transform().unwrap();
    let ctx = s
        .preview_edit(
            Motion::Move { x: 10., y: 0. },
            &settings(HandleMoveConstraint::Angle),
        )
        .unwrap();
    let Ref::Handle(id, a, side) = h else {
        panic!()
    };
    let object = s.document().object(id).unwrap();
    assert_eq!(
        handles::handle(object.path.as_ref().unwrap(), a, side).unwrap(),
        Point::new(20., 0.).unwrap()
    );
    assert_eq!(ctx.resolved, Some(Motion::Move { x: 10., y: 0. }));
    assert!(s.confirm().unwrap());
    assert_eq!(s.history_len(), 1);
    s.undo();
    assert_eq!(s.document(), &before);
}
