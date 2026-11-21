// SPDX-License-Identifier: GPL-3.0-or-later
use bezziator_core::{curves::Curve, *};
use bezziator_session::{Session, Transform, editing::*};
use bezziator_svg::*;
fn setup(body: &str) -> Session {
    let mut s=Session::new(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' xmlns:k='urn:keep'><metadata><k:payload>unchanged</k:payload></metadata>{body}</svg>")).unwrap());
    s.set_edit_mode(true).unwrap();
    s
}
fn segment(s: &Session, object: usize, index: usize) -> Ref {
    let o = &s.document().objects()[object];
    Ref::Segment(
        o.id,
        o.path.as_ref().unwrap().subpaths[0].segments[index].id,
    )
}
fn select(s: &mut Session, refs: &[Ref]) {
    s.set_selection(Selection {
        selected: refs.iter().copied().collect(),
        active: refs.first().copied(),
        edit_scope: s.document().objects().iter().map(|o| o.id).collect(),
    })
    .unwrap();
}
fn curve(s: &Session, r: Ref) -> Curve<Document> {
    let Ref::Segment(id, sid) = r else { panic!() };
    let o = s.document().object(id).unwrap();
    let p = o.path.as_ref().unwrap();
    Curve::from_segment(p, p.segment(sid).unwrap(), o.local_to_document).unwrap()
}
fn near(a: f64, b: f64) {
    assert!(
        (a - b).abs() <= 1e-10 * a.abs().max(b.abs()).max(1.),
        "{a} != {b}"
    )
}
fn shape(s: &Session) -> Vec<Path> {
    s.document()
        .objects()
        .iter()
        .map(|o| o.path.clone().unwrap())
        .collect()
}
#[test]
fn grabbed_parameter_repeatability_fixed_anchors_selection_and_history() {
    let mut s = setup(
        "<path d='M0 0C10 5 20 5 30 0C40 -5 50 -5 60 0C70 5 80 5 90 0'/><path d='M100 0C110 0 120 0 130 0'/>",
    );
    let r = segment(&s, 0, 1);
    let other = segment(&s, 1, 0);
    select(&mut s, &[r, other]);
    let selection = s.selection().clone();
    let before = s.document().clone();
    let old = shape(&s);
    let t = 0.3;
    let grabbed = curve(&s, r).at(t).unwrap();
    s.begin_segment_reshape(r, t).unwrap();
    s.preview_segment_reshape(12., -7.).unwrap();
    let preview = s.document().clone();
    let got = curve(&s, r).at(t).unwrap();
    near(got.x - grabbed.x, 12.);
    near(got.y - grabbed.y, -7.);
    assert_eq!(shape(&s)[1], old[1]);
    let path = &shape(&s)[0];
    assert_eq!(path.subpaths[0].anchors, old[0].subpaths[0].anchors);
    assert_eq!(path.subpaths[0].segments[0], old[0].subpaths[0].segments[0]);
    assert_eq!(path.subpaths[0].segments[2], old[0].subpaths[0].segments[2]);
    s.preview_segment_reshape(-3., 8.).unwrap();
    s.preview_segment_reshape(12., -7.).unwrap();
    assert_eq!(s.document(), &preview);
    assert_eq!(s.selection(), &selection);
    assert_eq!(s.history_len(), 0);
    s.preview_segment_reshape(0., 0.).unwrap();
    assert_eq!(s.document(), &before);
    s.preview_segment_reshape(12., -7.).unwrap();
    assert!(s.confirm().unwrap());
    assert_eq!(s.history_len(), 1);
    let after = s.document().clone();
    assert!(after.source().contains("<k:payload>unchanged</k:payload>"));
    let saved = s.save_snapshot().unwrap();
    s.mark_saved(&saved).unwrap();
    s.undo();
    assert_eq!(s.document(), &before);
    assert_eq!(s.selection(), &selection);
    assert!(s.is_dirty());
    s.redo();
    assert_eq!(s.document(), &after);
    assert!(!s.is_dirty());
}
#[test]
fn batch_transformed_reflected_and_large_origin() {
    let mut s = setup(
        "<g transform='matrix(-2 .3 .4 3 80 20)'><path d='M0 0C10 5 20 5 30 0'/></g><path d='M40 70C80 30 140 50 180 70'/>",
    );
    let refs = [segment(&s, 0, 0), segment(&s, 1, 0)];
    select(&mut s, &refs);
    let old = shape(&s);
    let points = refs.map(|r| curve(&s, r).at(0.5).unwrap());
    s.begin_selected_segment_reshape().unwrap();
    s.preview_segment_reshape(6., -9.).unwrap();
    for (i, r) in refs.into_iter().enumerate() {
        let point = curve(&s, r).at(0.5).unwrap();
        near(point.x - points[i].x, 6.);
        near(point.y - points[i].y, -9.);
        assert_eq!(shape(&s)[i].subpaths[0].anchors, old[i].subpaths[0].anchors);
        assert_eq!(
            shape(&s)[i].subpaths[0].segments[0].id,
            old[i].subpaths[0].segments[0].id
        );
    }
    assert!(s.confirm().unwrap());
    assert_eq!(s.history_len(), 1);
    let mut s=Session::new(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' viewBox='10000000000000000 0 100 100'><g transform='translate(10000000000000000 0)'><path d='M0 0C10 0 20 0 30 0'/></g></svg>")).unwrap());
    s.set_edit_mode(true).unwrap();
    let r = segment(&s, 0, 0);
    select(&mut s, &[r]);
    s.begin_selected_segment_reshape().unwrap();
    let got = s.preview_segment_reshape(12., 0.).unwrap();
    assert_eq!(got, (12., 0.));
    let SegmentKind::Cubic { first, second } = shape(&s)[0].subpaths[0].segments[0].kind else {
        panic!()
    };
    assert_eq!(first.x, 26.);
    assert_eq!(second.x, 36.);
    assert!(s.confirm().unwrap());
}
#[test]
fn line_materialization_is_explicit_local_and_zero_is_exact() {
    let mut s = setup("<path d='M0 0L30 0 M100 0L130 0'/>");
    let r = segment(&s, 0, 0);
    select(&mut s, &[r]);
    let before = s.document().clone();
    let path = shape(&s)[0].clone();
    s.begin_selected_segment_reshape().unwrap();
    s.preview_segment_reshape(0., 0.).unwrap();
    assert_eq!(s.document(), &before);
    assert!(!s.confirm().unwrap());
    assert_eq!(s.history_len(), 0);
    s.begin_selected_segment_reshape().unwrap();
    s.preview_segment_reshape(0., 9.).unwrap();
    let current = shape(&s)[0].clone();
    assert_eq!(current.subpaths[0].anchors, path.subpaths[0].anchors);
    assert_eq!(
        current.subpaths[0].segments[0].id,
        path.subpaths[0].segments[0].id
    );
    assert_eq!(current.subpaths[1], path.subpaths[1]);
    let SegmentKind::Cubic { first, second } = current.subpaths[0].segments[0].kind else {
        panic!()
    };
    assert_eq!(first, Point::new(10., 12.).unwrap());
    assert_eq!(second, Point::new(20., 12.).unwrap());
    s.cancel();
    assert_eq!(s.document(), &before);
    s.begin_selected_segment_reshape().unwrap();
    s.preview_segment_reshape(0., 9.).unwrap();
    assert!(s.confirm().unwrap());
    assert_eq!(s.history_len(), 1);
    s.undo();
    assert_eq!(s.document(), &before);
}
#[test]
fn invalid_preview_and_other_preview_kinds_are_atomic() {
    let mut s = setup("<path d='M0 0C10 0 20 0 30 0'/>");
    let r = segment(&s, 0, 0);
    select(&mut s, &[r]);
    let before = s.document().clone();
    for t in [0., 0.049, 0.951, 1., f64::NAN] {
        assert!(s.begin_segment_reshape(r, t).is_err());
        assert!(!s.operation_active());
    }
    s.begin_segment_reshape(r, 0.5).unwrap();
    s.preview_segment_reshape(3., 4.).unwrap();
    let valid = s.document().clone();
    assert!(s.preview_segment_reshape(f64::NAN, 0.).is_err());
    assert_eq!(s.document(), &valid);
    assert!(s.confirm().is_err());
    assert!(
        s.preview_transform(Transform::Move { x: 1., y: 0. })
            .is_err()
    );
    assert!(
        s.preview_edit(Motion::Move { x: 1., y: 0. }, &EditSettings::default())
            .is_err()
    );
    assert_eq!(s.document(), &valid);
    s.preview_segment_reshape(0., 0.).unwrap();
    assert_eq!(s.document(), &before);
    assert!(!s.confirm().unwrap());
    assert_eq!(s.history_len(), 0);
    let mut s = setup("<path d='M0 0C10 0 20 0 30 0'/><path d='M50 0Q60 10 70 0'/>");
    let refs = [segment(&s, 0, 0), segment(&s, 1, 0)];
    select(&mut s, &refs);
    let before = s.document().clone();
    assert!(s.begin_selected_segment_reshape().is_err());
    assert!(!s.operation_active());
    assert_eq!(s.document(), &before);
    assert_eq!(s.history_len(), 0);
}
#[test]
fn manual_modes_dependent_pairs_and_batch_conflicts() {
    let mut s = setup("<path d='M0 0C10 0 20 0 30 0C40 0 50 0 60 0'/>");
    let o = &s.document().objects()[0];
    let mut path = o.path.clone().unwrap();
    path.subpaths[0].anchors[0].outgoing = HandleMode::Vector;
    path.subpaths[0].anchors[1].incoming = HandleMode::Automatic;
    path.subpaths[0].anchors[1].outgoing = HandleMode::Automatic;
    s = Session::new(s.document().author_geometry(o.id, &path).unwrap());
    s.set_edit_mode(true).unwrap();
    let r = segment(&s, 0, 0);
    select(&mut s, &[r]);
    s.begin_selected_segment_reshape().unwrap();
    s.preview_segment_reshape(0., 6.).unwrap();
    let after = shape(&s);
    assert_eq!(after[0].subpaths[0].anchors[0].outgoing, HandleMode::Free);
    assert_eq!(
        after[0].subpaths[0].anchors[1].incoming,
        HandleMode::Aligned
    );
    assert_eq!(
        after[0].subpaths[0].anchors[1].outgoing,
        HandleMode::Aligned
    );
    s.cancel();
    let o = &s.document().objects()[0];
    let mut path = o.path.clone().unwrap();
    let a = &mut path.subpaths[0].anchors[1];
    a.incoming = HandleMode::Aligned;
    a.outgoing = HandleMode::Aligned;
    a.symmetrical = true;
    s = Session::new(s.document().author_geometry(o.id, &path).unwrap());
    s.set_edit_mode(true).unwrap();
    let refs = [segment(&s, 0, 0), segment(&s, 0, 1)];
    select(&mut s, &refs);
    let before = s.document().clone();
    s.begin_selected_segment_reshape().unwrap();
    assert!(
        s.preview_segment_reshape(0., 6.)
            .unwrap_err()
            .0
            .contains("constraints")
    );
    assert_eq!(s.document(), &before);
    assert!(s.confirm().is_err());
    s.cancel();
    assert_eq!(s.document(), &before);
}
#[test]
fn closed_coincident_and_unsupported_seam() {
    let mut s = setup(
        "<path xmlns:s='http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd' s:nodetypes='cccc' d='M0 0C10 0 30 0 40 0C40 10 30 30 20 30C10 30 0 10 0 0Z'/>",
    );
    let r = segment(&s, 0, 2);
    select(&mut s, &[r]);
    let before = shape(&s);
    s.begin_segment_reshape(r, 0.5).unwrap();
    s.preview_segment_reshape(0., 6.).unwrap();
    assert_eq!(
        shape(&s)[0].subpaths[0].anchors,
        before[0].subpaths[0].anchors
    );
    assert!(s.confirm().unwrap());
    let mut s = setup("<path d='M0 0C0 0 0 0 0 0'/>");
    let r = segment(&s, 0, 0);
    select(&mut s, &[r]);
    s.begin_segment_reshape(r, 0.5).unwrap();
    s.preview_segment_reshape(0., 3.).unwrap();
    assert_eq!(curve(&s, r).at(0.5).unwrap(), Point::new(0., 3.).unwrap());
    assert!(s.confirm().unwrap());
    let mut s = setup("<path d='M0 0L20 0L20 20Z'/>");
    let r = segment(&s, 0, 2);
    select(&mut s, &[r]);
    let before = s.document().clone();
    assert!(
        s.begin_segment_reshape(r, 0.5)
            .unwrap_err()
            .0
            .contains("seam")
    );
    assert_eq!(s.document(), &before);
}
#[test]
fn batch_selection_and_foreign_guard_are_not_waived() {
    let mut s = setup("<path d='M0 0C10 0 20 0 30 0'/>");
    let r = segment(&s, 0, 0);
    let o = &s.document().objects()[0];
    let a = Ref::Anchor(o.id, o.path.as_ref().unwrap().subpaths[0].anchors[0].id);
    select(&mut s, &[r, a]);
    assert!(s.check_segment_reshape().is_err());
    s.begin_segment_reshape(r, 0.5).unwrap();
    s.preview_segment_reshape(0., 3.).unwrap();
    s.cancel();
    let mut selected = s.selection().clone();
    selected.edit_scope.clear();
    s.set_selection(selected).unwrap();
    assert!(s.begin_segment_reshape(r, 0.5).is_err());
    let mut s = setup(
        "<path xmlns:s='http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd' s:nodetypes='aca' d='M0 0C10 0 20 0 30 0C40 0 50 0 60 0'/>",
    );
    let r = segment(&s, 0, 0);
    select(&mut s, &[r]);
    let before = s.document().clone();
    assert!(s.begin_selected_segment_reshape().is_err());
    assert_eq!(s.document(), &before);
    assert_eq!(s.history_len(), 0);
}
