// SPDX-License-Identifier: GPL-3.0-or-later
use bezziator_core::*;
use bezziator_session::{Session, Transform};
use bezziator_svg::*;
fn session() -> Session {
    Session::new(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' viewBox='100 -50 400 200' transform='rotate(5)'><g transform='scale(-2 3)'><path id='p' d='M0 0L20 20'/></g><metadata>keep</metadata></svg>")).unwrap())
}
fn png() -> Vec<u8> {
    include_bytes!("../../../fixtures/reference/tiny.png").to_vec()
}
fn loaded() -> Session {
    let mut s = session();
    let id = s.document().objects()[0].id;
    let mut sel = Selection::default();
    sel.selected.insert(Ref::Object(id));
    sel.active = Some(Ref::Object(id));
    s.set_selection(sel).unwrap();
    s.replace_reference(png(), Point::new(300., 50.).unwrap(), (320., 160.))
        .unwrap();
    s
}
#[test]
fn load_replace_properties_remove_share_history_preserve_paths_and_selection() {
    let mut s = session();
    let source = s.document().source().to_string();
    let paths = s
        .document()
        .objects()
        .iter()
        .map(|o| (o.id, o.path.clone(), o.local_to_document))
        .collect::<Vec<_>>();
    assert!(
        s.replace_reference(png(), Point::new(300., 50.).unwrap(), (320., 160.))
            .unwrap()
    );
    let r = s.document().reference_image().unwrap().unwrap().clone();
    assert_eq!(r.pose.scale, 80.);
    assert!(r.pose.visible && r.pose.locked);
    assert_eq!(r.pose.opacity, 0.6);
    assert_eq!(
        s.document()
            .objects()
            .iter()
            .map(|o| (o.id, o.path.clone(), o.local_to_document))
            .collect::<Vec<_>>(),
        paths
    );
    assert_eq!(s.history_len(), 1);
    assert!(
        !s.replace_reference(png(), Point::new(0., 0.).unwrap(), (10., 10.))
            .unwrap()
    );
    assert_eq!(s.history_len(), 1);
    let mut pose = r.pose;
    pose.opacity = 0.25;
    pose.visible = false;
    pose.locked = false;
    s.set_reference_pose(pose).unwrap();
    let edited = s.document().source().to_string();
    s.replace_reference(png(), Point::new(0., 0.).unwrap(), (10., 10.))
        .unwrap();
    assert_eq!(s.document().source(), edited);
    s.remove_reference().unwrap();
    assert!(s.document().reference_image().unwrap().is_none());
    s.undo();
    assert_eq!(s.document().source(), edited);
    s.undo();
    s.undo();
    assert_eq!(s.document().source(), source);
}
#[test]
fn captured_pose_preview_cancel_noop_one_commit_checkpoint_and_reparse() {
    let mut s = loaded();
    assert!(s.begin_reference_transform().is_err());
    let mut p = s.document().reference_image().unwrap().unwrap().pose;
    p.locked = false;
    s.set_reference_pose(p).unwrap();
    let saved = s.save_snapshot().unwrap();
    s.mark_saved(&saved).unwrap();
    let source = s.document().source().to_string();
    let sel = s.selection().clone();
    let path = s
        .document()
        .objects()
        .iter()
        .map(|o| (o.id, o.path.clone(), o.local_to_document))
        .collect::<Vec<_>>();
    let h = s.history_len();
    s.begin_reference_transform().unwrap();
    for (x, y) in [(20., 30.), (-50., 10.), (0., 0.)] {
        s.preview_reference_transform(Transform::Move { x, y })
            .unwrap();
        assert_eq!(s.selection(), &sel);
        assert_eq!(
            s.document()
                .objects()
                .iter()
                .map(|o| (o.id, o.path.clone(), o.local_to_document))
                .collect::<Vec<_>>(),
            path
        );
    }
    assert_eq!(s.document().source(), source);
    assert!(!s.confirm().unwrap());
    assert_eq!(s.history_len(), h);
    s.begin_reference_transform().unwrap();
    s.preview_reference_transform(Transform::Move { x: 20., y: 30. })
        .unwrap();
    let moved = s.document().source().to_string();
    assert!(s.cancel());
    assert_eq!(s.document().source(), source);
    s.begin_reference_transform().unwrap();
    s.preview_reference_transform(Transform::Move { x: 20., y: 30. })
        .unwrap();
    s.confirm().unwrap();
    assert_eq!(s.history_len(), h + 1);
    assert_eq!(s.document().source(), moved);
    s.undo();
    assert_eq!(s.document().source(), source);
    assert!(!s.is_dirty());
    s.redo();
    let reopened = SvgDocument::parse(s.document().source()).unwrap();
    assert_eq!(
        reopened.reference_image().unwrap(),
        s.document().reference_image().unwrap()
    );
    assert_eq!(s.selection(), &sel);
}
#[test]
fn positive_uniform_centered_rotation_scale_and_failed_preview_block_confirm() {
    let mut s = loaded();
    let mut p = s.document().reference_image().unwrap().unwrap().pose;
    p.locked = false;
    s.set_reference_pose(p).unwrap();
    let center = Point::new(p.cx, p.cy).unwrap();
    s.begin_reference_transform().unwrap();
    s.preview_reference_transform(Transform::Rotate {
        degrees: 90.,
        pivot: center,
    })
    .unwrap();
    assert_eq!(
        s.document()
            .reference_image()
            .unwrap()
            .unwrap()
            .pose
            .degrees,
        90.
    );
    s.preview_reference_transform(Transform::Scale {
        x: 2.,
        y: 2.,
        pivot: center,
    })
    .unwrap();
    assert_eq!(
        s.document().reference_image().unwrap().unwrap().pose.scale,
        p.scale * 2.
    );
    assert_eq!(
        s.document()
            .reference_image()
            .unwrap()
            .unwrap()
            .pose
            .degrees,
        p.degrees
    );
    let last = s.document().source().to_string();
    assert!(
        s.preview_reference_transform(Transform::Scale {
            x: 0.,
            y: 0.,
            pivot: center
        })
        .is_err()
    );
    assert_eq!(s.document().source(), last);
    assert!(s.confirm().is_err());
    s.preview_reference_transform(Transform::Rotate {
        degrees: 0.,
        pivot: center,
    })
    .unwrap();
    assert!(!s.confirm().unwrap());
    s.begin_reference_transform().unwrap();
    assert!(
        s.preview_transform(Transform::Move { x: 10., y: 0. })
            .is_err()
    );
    assert!(s.confirm().is_err());
    assert!(s.cancel());
}
#[test]
fn zero_rotation_preserves_valid_noncanonical_captured_degrees() {
    let mut s = loaded();
    let mut pose = s.document().reference_image().unwrap().unwrap().pose;
    pose.locked = false;
    s.set_reference_pose(pose).unwrap();
    pose.degrees = 725.;
    s.set_reference_pose(pose).unwrap();
    let source = s.document().source().to_string();
    let h = s.history_len();
    s.begin_reference_transform().unwrap();
    s.preview_reference_transform(Transform::Rotate {
        degrees: 0.,
        pivot: Point::new(pose.cx, pose.cy).unwrap(),
    })
    .unwrap();
    assert_eq!(s.document().source(), source);
    assert!(!s.confirm().unwrap());
    assert_eq!(s.history_len(), h);
}
#[test]
fn fractional_multi_axis_pointer_moves_at_rotated_scaled_pose_revisit_commit_and_reopen() {
    let mut s = loaded();
    let mut pose = s.document().reference_image().unwrap().unwrap().pose;
    pose.locked = false;
    s.set_reference_pose(pose).unwrap();
    pose.cx = 300.;
    pose.cy = 200.;
    pose.scale = 3.5999999999999996;
    pose.degrees = 15.;
    s.set_reference_pose(pose).unwrap();
    let seed = s.document().source().to_string();
    let selection = s.selection().clone();
    let zoom = 1.8133333333333332;
    let (dx, dy) = (50. / zoom, 30. / zoom);
    s.begin_reference_transform().unwrap();
    s.preview_reference_transform(Transform::Move { x: dx, y: dy })
        .unwrap();
    let expected = s.document().source().to_string();
    let p = s.document().reference_image().unwrap().unwrap().pose;
    assert_eq!(p.cx, pose.cx + dx);
    assert_eq!(p.cy, pose.cy + dy);
    assert_eq!(p.scale, pose.scale);
    assert_eq!(p.degrees, pose.degrees);
    s.preview_reference_transform(Transform::Move { x: -dx, y: -dy })
        .unwrap();
    s.preview_reference_transform(Transform::Move { x: dx, y: dy })
        .unwrap();
    assert_eq!(s.document().source(), expected);
    s.preview_reference_transform(Transform::Move { x: 0., y: 0. })
        .unwrap();
    assert_eq!(s.document().source(), seed);
    s.preview_reference_transform(Transform::Move { x: dx, y: dy })
        .unwrap();
    assert!(s.confirm().unwrap());
    assert_eq!(s.selection(), &selection);
    s.undo();
    assert_eq!(s.document().source(), seed);
    s.redo();
    assert_eq!(s.document().source(), expected);
    assert_eq!(
        SvgDocument::parse(s.document().source())
            .unwrap()
            .reference_image()
            .unwrap(),
        s.document().reference_image().unwrap()
    );
}
