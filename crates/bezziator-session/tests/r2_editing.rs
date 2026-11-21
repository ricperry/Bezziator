// SPDX-License-Identifier: GPL-3.0-or-later
use bezziator_core::*;
use bezziator_session::{Session, editing::*};
use bezziator_svg::*;
fn setup(body: &str) -> Session {
    Session::new(
        SvgDocument::parse(format!(
            "<svg xmlns='{SVG_NS}' width='400' height='300' viewBox='0 0 400 300'>{body}</svg>"
        ))
        .unwrap(),
    )
}
fn select(s: &mut Session, refs: Vec<Ref>) {
    let scope = refs.iter().map(|r| r.object()).collect();
    s.set_selection(Selection {
        active: refs.first().copied(),
        selected: refs.into_iter().collect(),
        edit_scope: scope,
    })
    .unwrap();
}
fn p(s: &Session, sub: usize, anchor: usize) -> Point<Local> {
    s.document().objects()[0].path.as_ref().unwrap().subpaths[sub].anchors[anchor].point
}
#[test]
fn strict_numeric_units_do_not_depend_on_zoom() {
    let map = Affine::<Document, Viewport>::new([2., 0., 0., 2., 50., 0.]).unwrap();
    assert_eq!(numeric("1e", "move", Axis::X, map), Numeric::Incomplete);
    assert_eq!(numeric("-", "move", Axis::X, map), Numeric::Incomplete);
    assert_eq!(numeric(".5", "scale", Axis::Both, map), Numeric::Valid(0.5));
    assert_eq!(
        numeric("-2e+3", "move", Axis::Both, map),
        Numeric::Valid(-2000.)
    );
    assert!(matches!(
        numeric("1e309", "move", Axis::Both, map),
        Numeric::Invalid(_)
    ));
    assert_eq!(numeric("25.4mm", "move", Axis::X, map), Numeric::Valid(48.));
    assert!(matches!(
        numeric("2/3", "scale", Axis::Both, map),
        Numeric::Invalid(_)
    ));
    assert!(matches!(
        numeric(&"1".repeat(129), "move", Axis::Both, map),
        Numeric::Invalid(_)
    ));
    let anisotropic = Affine::new([2., 0., 0., 3., 0., 0.]).unwrap();
    assert!(matches!(
        numeric("2mm", "move", Axis::Both, anisotropic),
        Numeric::Invalid(_)
    ));
}
#[test]
fn median_ownership_segment_scope_and_analytic_bounds() {
    let mut s = setup("<path d='M0 0 C0 10 10 10 10 0 L1000 0'/><path d='M20 0L30 0L40 0'/>");
    let a = s.document().objects()[0].clone();
    let b = s.document().objects()[1].clone();
    select(&mut s, vec![Ref::Object(a.id), Ref::Object(b.id)]);
    let ctx = s.edit_context(&EditSettings::default()).unwrap();
    assert!((ctx.pivot.x - 265.).abs() < 1e-9);
    let first = a.path.as_ref().unwrap().subpaths[0].anchors[0].id;
    select(
        &mut s,
        vec![
            Ref::Anchor(a.id, first),
            Ref::Handle(a.id, first, Side::Outgoing),
        ],
    );
    assert_eq!(
        s.edit_context(&EditSettings::default()).unwrap().pivot,
        Point::new(0., 0.).unwrap()
    );
    let seg = a.path.as_ref().unwrap().subpaths[0].segments[0].id;
    select(&mut s, vec![Ref::Segment(a.id, seg)]);
    assert_eq!(
        s.edit_context(&EditSettings::default()).unwrap().pivot,
        Point::new(5., 0.).unwrap()
    );
    let settings = EditSettings {
        pivot: Pivot::Bounds,
        ..Default::default()
    };
    let ctx = s.edit_context(&settings).unwrap();
    assert!((ctx.pivot.x - 5.).abs() < 1e-10 && (ctx.pivot.y - 3.75).abs() < 1e-10);
}
#[test]
fn final_fifteen_uses_owning_anchor_ray_and_captured_seed() {
    let radians = 7_f64.to_radians();
    let mut s = setup(&format!(
        "<path d='M0 0 C{} {} 20 0 30 0'/>",
        10. * radians.cos(),
        10. * radians.sin()
    ));
    let o = &s.document().objects()[0];
    let id = o.id;
    let anchor = o.path.as_ref().unwrap().subpaths[0].anchors[0].id;
    select(&mut s, vec![Ref::Handle(id, anchor, Side::Outgoing)]);
    let settings = EditSettings {
        pivot: Pivot::Cursor,
        snap: true,
        numeric: true,
        ..Default::default()
    };
    assert!((s.edit_context(&settings).unwrap().reference.unwrap() - 7.).abs() < 1e-12);
    s.begin_transform().unwrap();
    s.preview_edit(Motion::Rotate { degrees: 12. }, &settings)
        .unwrap();
    let first = handles::handle(
        s.document().objects()[0].path.as_ref().unwrap(),
        anchor,
        Side::Outgoing,
    )
    .unwrap();
    assert!((first.y.atan2(first.x).to_degrees() - 15.).abs() < 1e-10);
    let source = s.document().source().to_string();
    s.preview_edit(Motion::Rotate { degrees: 30. }, &settings)
        .unwrap();
    s.preview_edit(Motion::Rotate { degrees: 12. }, &settings)
        .unwrap();
    assert_eq!(s.document().source(), source);
}
#[test]
fn ordinary_connected_grs_and_radius_changes_use_start_geometry() {
    let mut s = setup("<path d='M0 0L10 0L20 0 M10 0L10 10'/>");
    let o = &s.document().objects()[0];
    let id = o.id;
    let first = o.path.as_ref().unwrap().subpaths[0].anchors[0].id;
    select(&mut s, vec![Ref::Anchor(id, first)]);
    let mut settings = EditSettings {
        pivot: Pivot::Cursor,
        proportional: true,
        radius: 20.,
        falloff: Falloff::Linear,
        ..Default::default()
    };
    s.begin_transform().unwrap();
    s.preview_edit(Motion::Move { x: 10., y: 0. }, &settings)
        .unwrap();
    assert!((p(&s, 0, 1).x - 15.).abs() < 1e-10);
    assert!((p(&s, 1, 0).x - 15.).abs() < 1e-10);
    settings.connected = true;
    s.preview_edit(Motion::Move { x: 10., y: 0. }, &settings)
        .unwrap();
    assert_eq!(p(&s, 1, 0), Point::new(10., 0.).unwrap());
    s.preview_edit(Motion::Rotate { degrees: 90. }, &settings)
        .unwrap();
    assert!(
        (p(&s, 0, 1).x - 50_f64.sqrt()).abs() < 1e-9
            && (p(&s, 0, 1).y - 50_f64.sqrt()).abs() < 1e-9
    );
    s.preview_edit(Motion::Scale { x: -1., y: -1. }, &settings)
        .unwrap();
    assert!(p(&s, 0, 1).x.abs() < 1e-10);
    let source = s.document().source().to_string();
    settings.radius = 40.;
    s.preview_edit(Motion::Scale { x: -1., y: -1. }, &settings)
        .unwrap();
    settings.radius = 20.;
    s.preview_edit(Motion::Scale { x: -1., y: -1. }, &settings)
        .unwrap();
    assert_eq!(s.document().source(), source);
}
#[test]
fn snap_priority_axis_and_individual_origins_are_pure_commands() {
    let mut s = setup("<path d='M0 0C2 0 8 0 10 0'/>");
    let o = &s.document().objects()[0];
    let id = o.id;
    let a = o.path.as_ref().unwrap().subpaths[0].anchors[0].id;
    select(&mut s, vec![Ref::Anchor(id, a)]);
    s.begin_transform().unwrap();
    let settings = EditSettings {
        snap: true,
        ..Default::default()
    };
    s.preview_edit(Motion::Move { x: 9., y: 0. }, &settings)
        .unwrap();
    assert_eq!(s.snap_feedback().unwrap().kind, "anchor");
    assert_eq!(p(&s, 0, 0), Point::new(10., 0.).unwrap());
    s.cancel();
    let settings = EditSettings {
        pivot: Pivot::Individual,
        ..Default::default()
    };
    s.begin_transform().unwrap();
    s.preview_edit(Motion::Rotate { degrees: 90. }, &settings)
        .unwrap();
    assert_eq!(p(&s, 0, 0), Point::new(0., 0.).unwrap());
    let first = handles::handle(
        s.document().objects()[0].path.as_ref().unwrap(),
        a,
        Side::Outgoing,
    )
    .unwrap();
    assert!(first.x.abs() < 1e-12 && (first.y - 2.).abs() < 1e-12);
    s.invalidate_preview(Error("incomplete numeric input".into()));
    assert!(s.confirm().is_err());
    s.preview_edit(Motion::Rotate { degrees: 90. }, &settings)
        .unwrap();
    assert!(s.confirm().unwrap());
}
#[test]
fn reviewed_numeric_snap_ownership_and_disconnected_regressions() {
    let tiny = Affine::<Document, Viewport>::new([1e-100, 0., 0., 2e-100, 0., 0.]).unwrap();
    assert!(matches!(
        numeric("1px", "move", Axis::Both, tiny),
        Numeric::Invalid(_)
    ));
    assert!(matches!(
        numeric("1e-400", "scale", Axis::Both, Affine::identity()),
        Numeric::Invalid(_)
    ));
    let physical = SvgDocument::parse(format!(
        "<svg xmlns='{SVG_NS}' width='100mm' height='50mm'/>"
    ))
    .unwrap();
    assert!((document_center(&physical).unwrap().x - 188.9763779527559).abs() < 1e-10);
    let mut s = setup("<path d='M0 0C30 0 70 0 100 0'/>");
    let o = s.document().objects()[0].clone();
    let a = o.path.as_ref().unwrap().subpaths[0].anchors[0].id;
    select(&mut s, vec![Ref::Handle(o.id, a, Side::Outgoing)]);
    s.begin_transform().unwrap();
    let settings = EditSettings {
        snap: true,
        grid: 0.,
        ..Default::default()
    };
    s.preview_edit(Motion::Move { x: 1., y: 1. }, &settings)
        .unwrap();
    assert!(s.snap_feedback().is_none());
    assert_eq!(
        handles::handle(
            s.document().objects()[0].path.as_ref().unwrap(),
            a,
            Side::Outgoing
        )
        .unwrap(),
        Point::new(31., 1.).unwrap()
    );
    s.cancel();
    let mut s = setup("<path d='M0 0L5 0C6 0 9 0 10 0'/>");
    let o = s.document().objects()[0].clone();
    let anchors = &o.path.as_ref().unwrap().subpaths[0].anchors;
    select(
        &mut s,
        vec![
            Ref::Anchor(o.id, anchors[0].id),
            Ref::Handle(o.id, anchors[1].id, Side::Outgoing),
        ],
    );
    s.begin_transform().unwrap();
    s.preview_edit(
        Motion::Move { x: 0., y: 10. },
        &EditSettings {
            proportional: true,
            radius: 10.,
            falloff: Falloff::Linear,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        handles::handle(
            s.document().objects()[0].path.as_ref().unwrap(),
            anchors[1].id,
            Side::Outgoing
        )
        .unwrap()
        .y,
        10.
    );
    s.cancel();
    let mut s = setup("<path d='M0 0L10 0'/><path d='M1000 0A10 10 0 0 1 1010 10'/>");
    let o = s.document().objects()[0].clone();
    let a = o.path.as_ref().unwrap().subpaths[0].anchors[0].id;
    select(&mut s, vec![Ref::Anchor(o.id, a)]);
    let mut selection = s.selection().clone();
    selection.edit_scope.insert(s.document().objects()[1].id);
    s.set_selection(selection).unwrap();
    s.begin_transform().unwrap();
    s.preview_edit(
        Motion::Move { x: 1., y: 0. },
        &EditSettings {
            proportional: true,
            connected: true,
            radius: 100.,
            ..Default::default()
        },
    )
    .unwrap();
    s.cancel();
    select(&mut s, vec![Ref::Object(o.id)]);
    s.begin_transform().unwrap();
    s.preview_edit(
        Motion::Scale { x: 1e-20, y: 1e-20 },
        &EditSettings {
            pivot: Pivot::Cursor,
            numeric: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        s.document().object(o.id).unwrap().own_transform.values()[0],
        1e-20
    );
}
#[test]
fn eligible_reference_and_snap_hysteresis() {
    let mut s = setup("<path d='M0 0L10 0'/><path transform='rotate(7)' d='M20 0L30 0'/>");
    let a = s.document().objects()[0].clone();
    let b = s.document().objects()[1].clone();
    select(&mut s, vec![Ref::Object(a.id)]);
    let mut selection = s.selection().clone();
    selection.active = Some(Ref::Object(b.id));
    s.set_selection(selection).unwrap();
    assert_eq!(
        s.edit_context(&EditSettings::default()).unwrap().reference,
        Some(0.)
    );
    assert!(
        s.edit_context(&EditSettings {
            pivot: Pivot::Active,
            ..Default::default()
        })
        .is_err()
    );
    let anchor = a.path.as_ref().unwrap().subpaths[0].anchors[0].id;
    select(&mut s, vec![Ref::Anchor(a.id, anchor)]);
    s.begin_transform().unwrap();
    let settings = EditSettings {
        snap: true,
        grid: 0.,
        ..Default::default()
    };
    s.preview_edit(Motion::Move { x: 3., y: 0. }, &settings)
        .unwrap();
    assert!(s.snap_feedback().is_some());
    s.preview_edit(Motion::Move { x: 1., y: 0. }, &settings)
        .unwrap();
    assert!(s.snap_feedback().is_some());
    s.preview_edit(Motion::Move { x: -3., y: 0. }, &settings)
        .unwrap();
    assert!(s.snap_feedback().is_none());
}
#[test]
fn proportional_negative_scale_at_radius_boundary_does_not_invent_tiny_motion() {
    let mut s = setup("<path d='M200 250L300 250L400 250 M300 250L300 350'/>");
    let o = s.document().objects()[0].clone();
    select(
        &mut s,
        vec![Ref::Anchor(
            o.id,
            o.path.as_ref().unwrap().subpaths[0].anchors[0].id,
        )],
    );
    s.begin_transform().unwrap();
    s.preview_edit(
        Motion::Scale { x: -1., y: -1. },
        &EditSettings {
            connected: true,
            proportional: true,
            radius: 200.,
            falloff: Falloff::Linear,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(p(&s, 0, 0), Point::new(200., 250.).unwrap());
    assert_eq!(p(&s, 0, 1), Point::new(200., 250.).unwrap());
    assert_eq!(p(&s, 0, 2), Point::new(400., 250.).unwrap());
    assert_eq!(p(&s, 1, 0), Point::new(300., 250.).unwrap());
}
#[test]
fn modal_components_are_independent_validated_and_keep_signed_factors() {
    let mut fields = NumericFields::default();
    for c in "10".chars() {
        fields.push(c);
    }
    fields.tab();
    for c in "20".chars() {
        fields.push(c);
    }
    assert_eq!(
        fields
            .motion(
                Motion::Move { x: 0., y: 0. },
                Axis::Both,
                Affine::identity()
            )
            .unwrap(),
        Motion::Move { x: 10., y: 20. }
    );
    fields.tab();
    fields.backspace();
    fields.backspace();
    for c in "-1".chars() {
        fields.push(c);
    }
    assert_eq!(
        fields
            .motion(
                Motion::Scale { x: 1., y: 1. },
                Axis::Both,
                Affine::identity()
            )
            .unwrap(),
        Motion::Scale { x: -1., y: 20. }
    );
    fields.tab();
    fields.push('e');
    assert!(
        fields
            .motion(
                Motion::Move { x: 0., y: 0. },
                Axis::Both,
                Affine::identity()
            )
            .is_err()
    );
    fields.backspace();
    assert!(
        fields
            .motion(
                Motion::Move { x: 0., y: 0. },
                Axis::Both,
                Affine::identity()
            )
            .is_ok()
    );
}
#[test]
fn segment_hysteresis_tracks_stable_target_when_nearest_parameter_changes() {
    let mut s = setup("<path d='M0 0L-100 0'/><path d='M100 -100L100 100'/>");
    let a = s.document().objects()[0].clone();
    let b = s.document().objects()[1].clone();
    select(
        &mut s,
        vec![Ref::Anchor(
            a.id,
            a.path.as_ref().unwrap().subpaths[0].anchors[0].id,
        )],
    );
    let mut selection = s.selection().clone();
    selection.edit_scope.insert(b.id);
    s.set_selection(selection).unwrap();
    s.begin_transform().unwrap();
    let settings = EditSettings {
        snap: true,
        grid: 0.,
        ..Default::default()
    };
    s.preview_edit(Motion::Move { x: 93., y: 0. }, &settings)
        .unwrap();
    let old = s.snap_feedback().unwrap();
    assert_eq!(old.kind, "segment");
    s.preview_edit(Motion::Move { x: 91., y: 1. }, &settings)
        .unwrap();
    let new = s.snap_feedback().unwrap();
    assert_eq!(old.target, new.target);
    assert!(new.point.y > 0.);
    s.preview_edit(Motion::Move { x: 87., y: 2. }, &settings)
        .unwrap();
    assert!(s.snap_feedback().is_none());
}
#[test]
fn resolved_rotation_readout_is_command_truth() {
    let mut s = setup("<path transform='rotate(20)' d='M0 0L10 0'/>");
    let id = s.document().objects()[0].id;
    select(&mut s, vec![Ref::Object(id)]);
    s.begin_transform().unwrap();
    let ctx = s
        .preview_edit(
            Motion::Rotate { degrees: 12. },
            &EditSettings {
                numeric: true,
                snap: true,
                ..Default::default()
            },
        )
        .unwrap();
    let angles = ctx.angles.unwrap();
    assert!((angles.reference - 20.).abs() < 1e-10);
    assert!((angles.final_angle - 30.).abs() < 1e-10);
    assert!((angles.delta - 10.).abs() < 1e-10);
    assert_eq!(
        ctx.resolved,
        Some(Motion::Rotate {
            degrees: angles.delta
        })
    );
}
#[test]
fn angular_snap_never_claims_a_multiple_lost_at_extreme_input_precision() {
    let mut s = setup("<path d='M0 0L10 0'/>");
    let id = s.document().objects()[0].id;
    select(&mut s, vec![Ref::Object(id)]);
    let source = s.document().source().to_string();
    s.begin_transform().unwrap();
    assert!(
        s.preview_edit(
            Motion::Rotate { degrees: 1e20 },
            &EditSettings {
                numeric: true,
                snap: true,
                ..Default::default()
            }
        )
        .is_err()
    );
    assert!(s.confirm().is_err());
    assert_eq!(s.document().source(), source);
    s.cancel();
    assert_eq!(s.history_len(), 0);
}
#[test]
fn grid_hysteresis_retains_old_cell_until_release_then_reacquires() {
    let mut s = setup("<path d='M100 100L1000 100'/>");
    let o = s.document().objects()[0].clone();
    select(
        &mut s,
        vec![Ref::Anchor(
            o.id,
            o.path.as_ref().unwrap().subpaths[0].anchors[0].id,
        )],
    );
    s.begin_transform().unwrap();
    let settings = EditSettings {
        snap: true,
        grid: 10.,
        ..Default::default()
    };
    s.preview_edit(Motion::Move { x: 3., y: 0. }, &settings)
        .unwrap();
    assert_eq!(
        s.snap_feedback().unwrap().point,
        Point::new(100., 100.).unwrap()
    );
    s.preview_edit(Motion::Move { x: 6., y: 0. }, &settings)
        .unwrap();
    assert_eq!(
        s.snap_feedback().unwrap().point,
        Point::new(100., 100.).unwrap()
    );
    s.preview_edit(Motion::Move { x: 13., y: 0. }, &settings)
        .unwrap();
    assert_eq!(
        s.snap_feedback().unwrap().point,
        Point::new(110., 100.).unwrap()
    );
}
