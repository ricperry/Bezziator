// SPDX-License-Identifier: GPL-3.0-or-later
use bezziator_core::{anchor_motion as math, curves::Curve, *};
use bezziator_session::{Session, editing::*};
use bezziator_svg::*;
fn setup(body: &str) -> Session {
    let mut s=Session::new(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' xmlns:k='urn:keep'><metadata><k:payload>untouched</k:payload></metadata>{body}</svg>")).unwrap());
    s.set_edit_mode(true).unwrap();
    s
}
fn anchor(s: &Session, o: usize, a: usize) -> Ref {
    let o = &s.document().objects()[o];
    Ref::Anchor(o.id, o.path.as_ref().unwrap().subpaths[0].anchors[a].id)
}
fn select(s: &mut Session, refs: &[Ref]) {
    s.set_selection(Selection {
        selected: refs.iter().copied().collect(),
        active: refs.first().copied(),
        edit_scope: s.document().objects().iter().map(|o| o.id).collect(),
    })
    .unwrap()
}
fn point(s: &Session, r: Ref) -> Point<Document> {
    let Ref::Anchor(id, a) = r else { panic!() };
    let o = s.document().object(id).unwrap();
    o.local_to_document
        .point(o.path.as_ref().unwrap().anchor(a).unwrap().point)
        .unwrap()
}
fn cfg(kind: AnchorMoveConstraint) -> EditSettings {
    EditSettings {
        anchor_move_constraint: kind,
        ..Default::default()
    }
}
fn near(a: f64, b: f64) {
    assert!(
        (a - b).abs() < 1e-7 * a.abs().max(b.abs()).max(1.),
        "{a} != {b}"
    )
}
const CURVE: &str =
    "<path d='M30 90C30 55 75 37.5 120 37.5C165 37.5 210 55 210 90'/><path d='M20 180L220 180'/>";
#[test]
fn normal_and_slide_toggle_from_seed_with_actual_readout() {
    let mut s = setup(CURVE);
    let a = anchor(&s, 0, 1);
    select(&mut s, &[a]);
    let before = s.document().clone();
    let selection = s.selection().clone();
    s.begin_transform().unwrap();
    let normal = s
        .preview_edit(
            Motion::Move { x: 9., y: 12. },
            &cfg(AnchorMoveConstraint::LocalNormal),
        )
        .unwrap();
    near(point(&s, a).x, 120.);
    near(point(&s, a).y, 49.5);
    assert_eq!(normal.resolved, Some(Motion::Move { x: 0., y: 12. }));
    let ctx = s
        .preview_edit(
            Motion::Move { x: 5., y: 0. },
            &cfg(AnchorMoveConstraint::CurveSlide),
        )
        .unwrap();
    assert!(point(&s, a).x > 120.);
    assert!(point(&s, a).y > 37.5);
    assert!(ctx.slide_estimate <= 0.01);
    let slide = s.document().clone();
    assert!(
        s.preview_edit(
            Motion::Move { x: 5., y: 0. },
            &EditSettings {
                slide_tolerance: 0.,
                ..cfg(AnchorMoveConstraint::CurveSlide)
            }
        )
        .is_err()
    );
    assert_eq!(s.document(), &slide);
    assert!(s.confirm().is_err());
    s.preview_edit(
        Motion::Move { x: 5., y: 0. },
        &cfg(AnchorMoveConstraint::Free),
    )
    .unwrap();
    near(point(&s, a).x, 125.);
    near(point(&s, a).y, 37.5);
    s.preview_edit(
        Motion::Move { x: 5., y: 0. },
        &cfg(AnchorMoveConstraint::CurveSlide),
    )
    .unwrap();
    assert_eq!(s.document(), &slide);
    assert_eq!(s.selection(), &selection);
    s.preview_edit(
        Motion::Move { x: 0., y: 0. },
        &cfg(AnchorMoveConstraint::CurveSlide),
    )
    .unwrap();
    assert_eq!(s.document(), &before);
    s.cancel();
    assert_eq!(s.document(), &before);
}
#[test]
fn signed_distance_clamp_extension_and_order() {
    let mut s = setup("<path d='M0 0L50 0L100 0L150 0'/>");
    let a = anchor(&s, 0, 1);
    select(&mut s, &[a]);
    s.begin_transform().unwrap();
    s.preview_edit(
        Motion::Move { x: 80., y: 4. },
        &cfg(AnchorMoveConstraint::CurveSlide),
    )
    .unwrap();
    assert_eq!(point(&s, a), Point::new(100., 0.).unwrap());
    s.preview_edit(
        Motion::Move { x: -20., y: 0. },
        &cfg(AnchorMoveConstraint::CurveSlide),
    )
    .unwrap();
    assert_eq!(point(&s, a), Point::new(30., 0.).unwrap());
    s.cancel();
    let first = anchor(&s, 0, 0);
    select(&mut s, &[first]);
    s.begin_transform().unwrap();
    s.preview_edit(
        Motion::Move { x: -12., y: 0. },
        &cfg(AnchorMoveConstraint::CurveSlide),
    )
    .unwrap();
    assert_eq!(point(&s, first), Point::new(-12., 0.).unwrap());
    s.cancel();
    let refs = [anchor(&s, 0, 1), anchor(&s, 0, 2)];
    select(&mut s, &refs);
    s.begin_transform().unwrap();
    s.preview_edit(
        Motion::Move { x: 15., y: 0. },
        &cfg(AnchorMoveConstraint::CurveSlide),
    )
    .unwrap();
    assert_eq!(point(&s, refs[0]), Point::new(65., 0.).unwrap());
    assert_eq!(point(&s, refs[1]), Point::new(115., 0.).unwrap());
    assert!(s.confirm().unwrap());
    assert_eq!(s.history_len(), 1);
}
#[test]
fn true_arc_distance_and_tiny_continuity() {
    let mut s = setup(CURVE);
    let a = anchor(&s, 0, 1);
    select(&mut s, &[a]);
    let o = &s.document().objects()[0];
    let path = o.path.as_ref().unwrap();
    let curve =
        Curve::from_segment(path, &path.subpaths[0].segments[1], o.local_to_document).unwrap();
    let mut work = 0;
    let total = math::length(&curve, 1e-3, &mut work).unwrap();
    let t = math::distance_parameter(&curve, 20., total, 1e-3, &mut work).unwrap();
    assert!((t - 20. / total).abs() > 0.001);
    let expected = curve.at(t).unwrap();
    s.begin_transform().unwrap();
    s.preview_edit(
        Motion::Move { x: 20., y: 0. },
        &cfg(AnchorMoveConstraint::CurveSlide),
    )
    .unwrap();
    assert!((point(&s, a).x - expected.x).hypot(point(&s, a).y - expected.y) < 0.001);
    let original = s.committed_document().clone();
    for delta in [-1e-6, 1e-6] {
        s.preview_edit(
            Motion::Move { x: delta, y: 0. },
            &cfg(AnchorMoveConstraint::CurveSlide),
        )
        .unwrap();
        assert!((point(&s, a).x - 120.).abs() < 1e-5);
        let now = s.document().objects()[0].path.as_ref().unwrap();
        let old = original.objects()[0].path.as_ref().unwrap();
        for (a, b) in now.subpaths[0]
            .segments
            .iter()
            .zip(&old.subpaths[0].segments)
        {
            if let (
                SegmentKind::Cubic {
                    first: a,
                    second: b,
                },
                SegmentKind::Cubic {
                    first: c,
                    second: d,
                },
            ) = (&a.kind, &b.kind)
            {
                assert!((a.x - c.x).hypot(a.y - c.y) < 1e-4);
                assert!((b.x - d.x).hypot(b.y - d.y) < 1e-4);
            }
        }
    }
    s.preview_edit(
        Motion::Move { x: 0., y: 0. },
        &cfg(AnchorMoveConstraint::CurveSlide),
    )
    .unwrap();
    assert_eq!(s.document(), &original);
    assert!(!s.confirm().unwrap());
}
#[test]
fn all_selected_targets_order_conflict_and_undefined_notice() {
    let mut s = setup("<path d='M0 0L50 0L100 0L150 0L200 0'/>");
    let refs = [anchor(&s, 0, 1), anchor(&s, 0, 3)];
    select(&mut s, &refs);
    s.begin_transform().unwrap();
    s.preview_edit(
        Motion::Move { x: 9., y: 0. },
        &cfg(AnchorMoveConstraint::CurveSlide),
    )
    .unwrap();
    assert_eq!(point(&s, refs[0]), Point::new(59., 0.).unwrap());
    assert_eq!(point(&s, refs[1]), Point::new(159., 0.).unwrap());
    s.cancel();
    let mut s = setup("<path d='M0 0L50 0L0 0'/>");
    let refs = [anchor(&s, 0, 0), anchor(&s, 0, 1)];
    select(&mut s, &refs);
    let before = s.document().clone();
    s.begin_transform().unwrap();
    assert!(
        s.preview_edit(
            Motion::Move { x: 40., y: 0. },
            &cfg(AnchorMoveConstraint::CurveSlide)
        )
        .unwrap_err()
        .0
        .contains("order")
    );
    assert_eq!(s.document(), &before);
    assert!(s.confirm().is_err());
    s.cancel();
    let mut s = setup("<path d='M3 4C3 4 3 4 3 4'/>");
    let a = anchor(&s, 0, 0);
    select(&mut s, &[a]);
    let before = s.document().clone();
    s.begin_transform().unwrap();
    for kind in [
        AnchorMoveConstraint::CurveSlide,
        AnchorMoveConstraint::LocalNormal,
    ] {
        let ctx = s
            .preview_edit(Motion::Move { x: 10., y: 5. }, &cfg(kind))
            .unwrap();
        assert!(ctx.handle_notice.is_some());
        assert_eq!(s.document(), &before);
    }
    assert!(!s.confirm().unwrap());
}
#[test]
fn reflected_normal_numeric_axes_and_history_save() {
    let mut s = setup(
        "<g transform='matrix(-2 .3 .4 3 80 20)'><path d='M0 0L20 0L40 0'/></g><path d='M0 120L100 120'/>",
    );
    let a = anchor(&s, 0, 1);
    select(&mut s, &[a]);
    let selection = s.selection().clone();
    let before = s.document().clone();
    let p = point(&s, a);
    s.begin_transform().unwrap();
    let mut numeric = NumericFields::default();
    for c in "12".chars() {
        numeric.push(c)
    }
    let motion = numeric
        .motion(Motion::Move { x: 0., y: 0. }, Axis::Y, Affine::identity())
        .unwrap();
    let ctx = s
        .preview_edit(
            motion,
            &EditSettings {
                axis: Axis::Y,
                ..cfg(AnchorMoveConstraint::LocalNormal)
            },
        )
        .unwrap();
    let q = point(&s, a);
    let tangent = math::unit(-2., 0.3).unwrap().unwrap();
    near((q.x - p.x) * tangent.0 + (q.y - p.y) * tangent.1, 0.);
    assert!(matches!(ctx.resolved, Some(Motion::Move { .. })));
    assert!(s.confirm().unwrap());
    let after = s.document().clone();
    assert_eq!(s.history_len(), 1);
    assert_eq!(s.selection(), &selection);
    assert!(
        s.document()
            .source()
            .contains("<k:payload>untouched</k:payload>")
    );
    let ticket = s.save_snapshot().unwrap();
    s.mark_saved(&ticket).unwrap();
    assert_eq!(
        SvgDocument::parse(ticket.source().to_string())
            .unwrap()
            .source(),
        after.source()
    );
    s.undo();
    assert_eq!(s.document(), &before);
    assert!(s.is_dirty());
    s.redo();
    assert_eq!(s.document(), &after);
    assert!(!s.is_dirty());
}
#[test]
fn closed_seam_inward_endpoint_and_curved_extension() {
    let mut s = setup(
        "<path xmlns:s='http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd' s:nodetypes='ccccc' d='M100 0C100 55.228 55.228 100 0 100C-55.228 100 -100 55.228 -100 0C-100 -55.228 -55.228 -100 0 -100C55.228 -100 100 -55.228 100 0Z'/>",
    );
    let a = anchor(&s, 0, 0);
    select(&mut s, &[a]);
    let old = s.document().objects()[0].path.clone().unwrap();
    s.begin_transform().unwrap();
    for y in [5., -5.] {
        let ctx = s
            .preview_edit(
                Motion::Move { x: 0., y },
                &cfg(AnchorMoveConstraint::CurveSlide),
            )
            .unwrap();
        let p = point(&s, a);
        assert!(p.x < 100.);
        assert_eq!(p.y.signum(), y.signum());
        assert!(ctx.slide_estimate <= 0.01);
        let current = s.document().objects()[0].path.as_ref().unwrap();
        assert!(current.subpaths[0].closed);
        assert_eq!(
            current.subpaths[0]
                .anchors
                .iter()
                .map(|a| a.id)
                .collect::<Vec<_>>(),
            old.subpaths[0]
                .anchors
                .iter()
                .map(|a| a.id)
                .collect::<Vec<_>>()
        );
    }
    s.cancel();
    let mut s = setup("<path d='M0 0C30 0 70 30 100 30'/>");
    let a = anchor(&s, 0, 0);
    select(&mut s, &[a]);
    s.begin_transform().unwrap();
    s.preview_edit(
        Motion::Move { x: 5., y: 0. },
        &cfg(AnchorMoveConstraint::CurveSlide),
    )
    .unwrap();
    assert!(point(&s, a).x > 0.);
    s.preview_edit(
        Motion::Move { x: -2., y: 0. },
        &EditSettings {
            slide_tolerance: 0.2,
            ..cfg(AnchorMoveConstraint::CurveSlide)
        },
    )
    .unwrap();
    assert_eq!(point(&s, a), Point::new(-2., 0.).unwrap());
    s.cancel();
}
#[test]
fn native_modes_tolerance_failure_and_strict_selection() {
    let mut s = setup(CURVE);
    let o = &s.document().objects()[0];
    let mut p = o.path.clone().unwrap();
    p.subpaths[0].anchors[0].outgoing = HandleMode::Vector;
    p.subpaths[0].anchors[1].incoming = HandleMode::Automatic;
    p.subpaths[0].anchors[1].outgoing = HandleMode::Automatic;
    s = Session::new(s.document().author_geometry(o.id, &p).unwrap());
    s.set_edit_mode(true).unwrap();
    let a = anchor(&s, 0, 1);
    select(&mut s, &[a]);
    s.begin_transform().unwrap();
    s.preview_edit(
        Motion::Move { x: 5., y: 0. },
        &cfg(AnchorMoveConstraint::CurveSlide),
    )
    .unwrap();
    let path = s.document().objects()[0].path.as_ref().unwrap();
    assert_eq!(path.subpaths[0].anchors[0].outgoing, HandleMode::Free);
    assert_eq!(path.subpaths[0].anchors[1].incoming, HandleMode::Aligned);
    assert_eq!(path.subpaths[0].anchors[1].outgoing, HandleMode::Aligned);
    s.cancel();
    let o = &s.document().objects()[0];
    let mut pair = o.path.clone().unwrap();
    let middle = &mut pair.subpaths[0].anchors[1];
    middle.incoming = HandleMode::Aligned;
    middle.outgoing = HandleMode::Aligned;
    middle.symmetrical = true;
    s = Session::new(s.document().author_geometry(o.id, &pair).unwrap());
    s.set_edit_mode(true).unwrap();
    let a = anchor(&s, 0, 1);
    select(&mut s, &[a]);
    let before = s.document().clone();
    s.begin_transform().unwrap();
    assert!(
        s.preview_edit(
            Motion::Move { x: 5., y: 0. },
            &cfg(AnchorMoveConstraint::CurveSlide)
        )
        .is_err()
    );
    assert_eq!(s.document(), &before);
    assert!(s.confirm().is_err());
    s.cancel();
    let mut s = setup("<path d='M0 0L50 0L50 50'/>");
    let a = anchor(&s, 0, 1);
    select(&mut s, &[a]);
    s.begin_transform().unwrap();
    s.preview_edit(
        Motion::Move { x: 0., y: 0. },
        &cfg(AnchorMoveConstraint::CurveSlide),
    )
    .unwrap();
    let before = s.document().clone();
    assert!(
        s.preview_edit(
            Motion::Move { x: 10., y: 0. },
            &cfg(AnchorMoveConstraint::CurveSlide)
        )
        .is_err()
    );
    assert_eq!(s.document(), &before);
    assert!(s.confirm().is_err());
    assert!(
        s.preview_edit(
            Motion::Move { x: f64::NAN, y: 0. },
            &cfg(AnchorMoveConstraint::LocalNormal)
        )
        .is_err()
    );
    s.cancel();
    let Ref::Anchor(id, aid) = a else { panic!() };
    select(&mut s, &[a, Ref::Handle(id, aid, Side::Incoming)]);
    assert!(s.check_anchor_move_constraint().is_err());
    s.begin_transform().unwrap_err();
    let mut s = setup("<path d='M0 0L50 0L50 50Z'/>");
    let a = anchor(&s, 0, 1);
    select(&mut s, &[a]);
    s.begin_transform().unwrap();
    assert!(
        s.preview_edit(
            Motion::Move { x: 2., y: 0. },
            &cfg(AnchorMoveConstraint::CurveSlide)
        )
        .unwrap_err()
        .0
        .contains("literal Close")
    );
    s.cancel();
}

#[test]
fn explicit_mixed_constraint_rejects_but_ordinary_move_remains() {
    let mut s = setup(CURVE);
    let a = anchor(&s, 0, 1);
    let Ref::Anchor(id, node) = a else { panic!() };
    select(&mut s, &[a, Ref::Handle(id, node, Side::Outgoing)]);
    s.begin_transform().unwrap();
    assert!(
        s.preview_edit(
            Motion::Move { x: 2., y: 3. },
            &cfg(AnchorMoveConstraint::LocalNormal)
        )
        .is_err()
    );
    let before = s.document().clone();
    assert!(s.confirm().is_err());
    s.preview_edit(
        Motion::Move { x: 2., y: 3. },
        &cfg(AnchorMoveConstraint::Free),
    )
    .unwrap();
    assert_ne!(s.document(), &before);
    s.cancel();
    assert_eq!(s.document(), &before);
}

#[test]
fn reflected_slide_lands_on_original_mapped_curve_and_keeps_source_map() {
    let mut s = setup(
        "<g transform='matrix(-2 .3 .4 3 80 20)'><path d='M30 90C30 55 75 37.5 120 37.5C165 37.5 210 55 210 90'/></g>",
    );
    let a = anchor(&s, 0, 1);
    select(&mut s, &[a]);
    let o = &s.document().objects()[0];
    let map = o.local_to_document;
    let path = o.path.as_ref().unwrap().clone();
    let incoming = Curve::from_segment(&path, &path.subpaths[0].segments[0], map).unwrap();
    let outgoing = Curve::from_segment(&path, &path.subpaths[0].segments[1], map).unwrap();
    let tangent = math::node_tangent(Some(&incoming), Some(&outgoing))
        .unwrap()
        .0
        .unwrap();
    let mut work = 0;
    let length = math::length(&outgoing, 0.001, &mut work).unwrap();
    let t = math::distance_parameter(&outgoing, 3., length, 0.0003, &mut work).unwrap();
    let expected = outgoing.at(t).unwrap();
    s.begin_transform().unwrap();
    let ctx = s
        .preview_edit(
            Motion::Move {
                x: 3. * tangent.0,
                y: 3. * tangent.1,
            },
            &cfg(AnchorMoveConstraint::CurveSlide),
        )
        .unwrap();
    assert!((point(&s, a).x - expected.x).hypot(point(&s, a).y - expected.y) < 0.001);
    assert!(ctx.slide_estimate <= 0.01);
    let o = &s.document().objects()[0];
    assert_eq!(o.local_to_document, map);
    assert!(s.document().source().contains("matrix(-2 .3 .4 3 80 20)"));
    let after = o.path.as_ref().unwrap();
    assert_eq!(
        after.subpaths[0]
            .anchors
            .iter()
            .map(|a| a.id)
            .collect::<Vec<_>>(),
        path.subpaths[0]
            .anchors
            .iter()
            .map(|a| a.id)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        after.subpaths[0]
            .segments
            .iter()
            .map(|s| s.id)
            .collect::<Vec<_>>(),
        path.subpaths[0]
            .segments
            .iter()
            .map(|s| s.id)
            .collect::<Vec<_>>()
    );
    s.cancel();
}
