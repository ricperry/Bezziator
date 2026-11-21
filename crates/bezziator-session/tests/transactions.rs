// SPDX-License-Identifier: GPL-3.0-or-later
use bezziator_core::*;
use bezziator_session::*;
use bezziator_svg::*;
use std::collections::BTreeSet;
fn svg(d: &str) -> String {
    format!("<svg xmlns='{SVG_NS}'><path id='p' d='{d}'/></svg>")
}
fn setup(d: &str) -> Session {
    Session::new(SvgDocument::parse(svg(d)).unwrap())
}
fn select(session: &mut Session, refs: Vec<Ref>, edit: bool) {
    let id = session.document().objects()[0].id;
    session
        .set_selection(Selection {
            active: refs.first().copied(),
            selected: refs.into_iter().collect(),
            edit_scope: if edit {
                BTreeSet::from([id])
            } else {
                BTreeSet::new()
            },
        })
        .unwrap();
}
fn point(session: &Session, index: usize) -> Point<Local> {
    session.document().objects()[0]
        .path
        .as_ref()
        .unwrap()
        .subpaths[0]
        .anchors[index]
        .point
}
fn reparse_agrees(session: &Session) {
    let reparsed = SvgDocument::parse(session.document().source()).unwrap();
    for (a, b) in session.document().objects().iter().zip(reparsed.objects()) {
        assert_eq!(a.path, b.path);
        assert_eq!(a.local_to_document, b.local_to_document);
    }
}
#[test]
fn captured_start_one_commit_undo_redo_and_geometry_source_agree() {
    let mut s = setup("M0 0 C1 2 3 4 5 6 L10 10");
    let o = &s.document().objects()[0];
    let id = o.id;
    let anchor = o.path.as_ref().unwrap().subpaths[0].anchors[1].id;
    select(&mut s, vec![Ref::Anchor(id, anchor)], true);
    let before = s.document().clone();
    let state = s.selection().clone();
    s.begin_transform().unwrap();
    s.preview_transform(Transform::Move { x: 10., y: 20. })
        .unwrap();
    assert_eq!(point(&s, 1), Point::new(15., 26.).unwrap());
    reparse_agrees(&s);
    s.preview_transform(Transform::Move { x: 2., y: 3. })
        .unwrap();
    assert_eq!(point(&s, 1), Point::new(7., 9.).unwrap());
    assert_eq!(s.committed_document(), &before);
    assert!(!s.is_dirty());
    assert_eq!(s.history_len(), 0);
    assert!(s.confirm().unwrap());
    assert!(s.is_dirty());
    assert_eq!(s.history_len(), 1);
    reparse_agrees(&s);
    assert_eq!(s.undo(), UndoEffect::Undone);
    assert_eq!(s.document(), &before);
    assert_eq!(s.selection(), &state);
    assert!(!s.is_dirty());
    reparse_agrees(&s);
    assert_eq!(s.redo(), UndoEffect::Redone);
    assert_eq!(point(&s, 1), Point::new(7., 9.).unwrap());
    reparse_agrees(&s);
}
#[test]
fn explicit_cancel_restores_provisional_topology_ids_allocator_and_state() {
    let mut s = setup("M0 0L5 6");
    let o = &s.document().objects()[0];
    let id = o.id;
    let anchor = o.path.as_ref().unwrap().subpaths[0].anchors[1].id;
    select(&mut s, vec![Ref::Anchor(id, anchor)], true);
    let before = s.document().clone();
    let selection = s.selection().clone();
    let next_id = before.allocator().next();
    s.begin_extrude(id, anchor).unwrap();
    let preview_id = match s.selection().active.unwrap() {
        Ref::Anchor(_, a) => a,
        _ => panic!(),
    };
    assert!(preview_id.0 >= next_id);
    assert_eq!(
        s.document().objects()[0].path.as_ref().unwrap().subpaths[0]
            .anchors
            .len(),
        3
    );
    let allocator = s.document().allocator().clone();
    s.preview_transform(Transform::Move { x: 7., y: 8. })
        .unwrap();
    assert_eq!(s.document().allocator(), &allocator);
    s.preview_transform(Transform::Move { x: 2., y: 3. })
        .unwrap();
    assert_eq!(s.document().allocator(), &allocator);
    assert!(s.cancel());
    assert_eq!(s.document(), &before);
    assert_eq!(s.selection(), &selection);
    assert_eq!(s.history_len(), 0);
    assert!(!s.is_dirty());
    s.begin_extrude(id, anchor).unwrap();
    assert_eq!(s.selection().active, Some(Ref::Anchor(id, preview_id)));
    s.preview_transform(Transform::Move { x: 2., y: 3. })
        .unwrap();
    assert!(s.confirm().unwrap());
    assert_eq!(s.history_len(), 1);
    assert_eq!(s.undo(), UndoEffect::Undone);
    assert_eq!(s.document(), &before);
    assert_eq!(s.selection(), &selection);
    assert_eq!(s.redo(), UndoEffect::Redone);
    assert_eq!(s.selection().active, Some(Ref::Anchor(id, preview_id)));
}
#[test]
fn semantic_noops_preserve_bytes_redo_branch_and_dirty_checkpoint() {
    let input = format!(
        "<svg xmlns='{SVG_NS}'><g transform='matrix(1.2 .3 .7 2.3 5 6)'><path transform='translate(2 3)' d='m0 0 1 2'/></g></svg>"
    );
    let mut s = Session::new(SvgDocument::parse(input).unwrap());
    let id = s.document().objects()[0].id;
    select(&mut s, vec![Ref::Object(id)], false);
    for transform in [
        Transform::Move { x: 0., y: 0. },
        Transform::Rotate {
            degrees: 360.,
            pivot: Point::new(0., 0.).unwrap(),
        },
        Transform::Rotate {
            degrees: -360.,
            pivot: Point::new(5., 6.).unwrap(),
        },
        Transform::Scale {
            x: 1.,
            y: 1.,
            pivot: Point::new(0., 0.).unwrap(),
        },
    ] {
        let before = s.document().clone();
        s.begin_transform().unwrap();
        s.preview_transform(transform).unwrap();
        assert!(!s.confirm().unwrap());
        assert_eq!(s.document(), &before);
        assert!(!s.is_dirty());
        assert_eq!(s.history_len(), 0);
    }
    s.begin_transform().unwrap();
    s.preview_transform(Transform::Move { x: 3., y: 4. })
        .unwrap();
    assert!(s.confirm().unwrap());
    s.undo();
    let before = s.document().clone();
    s.begin_transform().unwrap();
    s.preview_transform(Transform::Move { x: 0., y: 0. })
        .unwrap();
    assert!(!s.confirm().unwrap());
    assert_eq!(s.document(), &before);
    assert_eq!(s.redo(), UndoEffect::Redone);
}
#[test]
fn shared_anchor_segment_and_handle_targets_transform_once() {
    let mut s = setup("M0 0 C1 0 2 0 3 0 C4 0 5 0 6 0");
    let o = &s.document().objects()[0];
    let id = o.id;
    let p = o.path.as_ref().unwrap();
    let shared = p.subpaths[0].anchors[1].id;
    let segment = p.subpaths[0].segments[0].id;
    select(
        &mut s,
        vec![
            Ref::Segment(id, segment),
            Ref::Anchor(id, shared),
            Ref::Handle(id, shared, Side::Incoming),
        ],
        true,
    );
    s.begin_transform().unwrap();
    s.preview_transform(Transform::Move { x: 10., y: 2. })
        .unwrap();
    assert_eq!(point(&s, 0), Point::new(10., 2.).unwrap());
    assert_eq!(point(&s, 1), Point::new(13., 2.).unwrap());
    assert_eq!(point(&s, 2), Point::new(6., 0.).unwrap());
    let p = s.document().objects()[0].path.as_ref().unwrap();
    if let SegmentKind::Cubic { first, second } = p.subpaths[0].segments[0].kind {
        assert_eq!(first, Point::new(11., 2.).unwrap());
        assert_eq!(second, Point::new(12., 2.).unwrap());
    } else {
        panic!()
    }
    if let SegmentKind::Cubic { first, second } = p.subpaths[0].segments[1].kind {
        assert_eq!(first, Point::new(14., 2.).unwrap());
        assert_eq!(second, Point::new(5., 0.).unwrap());
    } else {
        panic!()
    }
    reparse_agrees(&s);
    assert!(s.confirm().unwrap());
}
#[test]
fn handle_only_smooth_dependency_and_object_dominance() {
    let mut s = setup("M0 0 C1 2 3 4 5 6 S7 8 9 10 L 90,91");
    let o = &s.document().objects()[0];
    let id = o.id;
    let a = o.path.as_ref().unwrap().subpaths[0].anchors[1].id;
    select(&mut s, vec![Ref::Handle(id, a, Side::Incoming)], true);
    s.begin_transform().unwrap();
    s.preview_transform(Transform::Move { x: 2., y: 0. })
        .unwrap();
    assert!(
        s.document()
            .source()
            .contains("C1 2 5 4 5 6 C7 8 7 8 9 10 L 90,91")
    );
    assert_eq!(point(&s, 1), Point::new(5., 6.).unwrap());
    s.cancel();
    let original = s.document().objects()[0].path.clone();
    select(&mut s, vec![Ref::Object(id), Ref::Anchor(id, a)], false);
    s.begin_transform().unwrap();
    s.preview_transform(Transform::Move { x: 2., y: 0. })
        .unwrap();
    assert_eq!(s.document().objects()[0].path, original);
    assert_eq!(
        s.document().objects()[0].own_transform.values(),
        [1., 0., 0., 1., 2., 0.]
    );
    // A collapsed explicit cubic control exists and is editable; an implicit line handle does not.
    let mut zero = setup("M0 0C0 0 1 1 1 1");
    let o = &zero.document().objects()[0];
    let id = o.id;
    let anchor = o.path.as_ref().unwrap().subpaths[0].anchors[0].id;
    select(
        &mut zero,
        vec![Ref::Handle(id, anchor, Side::Outgoing)],
        true,
    );
    zero.begin_transform().unwrap();
    zero.preview_transform(Transform::Move { x: 2., y: 0. })
        .unwrap();
    assert_eq!(point(&zero, 0), Point::new(0., 0.).unwrap());
    if let SegmentKind::Cubic { first, .. } =
        zero.document().objects()[0].path.as_ref().unwrap().subpaths[0].segments[0].kind
    {
        assert_eq!(first, Point::new(2., 0.).unwrap());
    } else {
        panic!()
    }
    assert!(zero.confirm().unwrap());
}
#[test]
fn nested_document_units_rotation_negative_scale_and_saved_state() {
    let mut s =
        Session::new(SvgDocument::parse(include_str!("../../../fixtures/r1/nested.svg")).unwrap());
    let o = &s.document().objects()[0];
    let id = o.id;
    let a = o.path.as_ref().unwrap().subpaths[0].anchors[0].id;
    select(&mut s, vec![Ref::Anchor(id, a)], true);
    s.begin_transform().unwrap();
    s.preview_transform(Transform::Move { x: 6., y: 9. })
        .unwrap();
    assert_eq!(point(&s, 0), Point::new(4., -1.).unwrap());
    assert!(
        s.document()
            .source()
            .contains("transform=\"translate(4 5)\"")
    );
    assert!(s.confirm().unwrap());
    let save = s.save_snapshot().unwrap();
    s.mark_saved(&save).unwrap();
    assert!(!s.is_dirty());
    s.begin_transform().unwrap();
    s.preview_transform(Transform::Rotate {
        degrees: 90.,
        pivot: Point::new(0., 0.).unwrap(),
    })
    .unwrap();
    let o = &s.document().objects()[0];
    let root = o.local_to_document.point(point(&s, 0)).unwrap();
    assert!((root.x + 8.).abs() < 1e-12 && (root.y - 26.).abs() < 1e-12);
    s.confirm().unwrap();
    assert!(s.is_dirty());
    s.undo();
    assert!(!s.is_dirty());
    s.redo();
    assert!(s.is_dirty());
    s.begin_transform().unwrap();
    s.preview_transform(Transform::Scale {
        x: -1.,
        y: 0.,
        pivot: Point::new(0., 0.).unwrap(),
    })
    .unwrap();
    s.confirm().unwrap();
    reparse_agrees(&s);
}
#[test]
fn checkpoint_branches_late_save_and_foreign_ticket() {
    let mut s = setup("M0 0L1 1");
    let id = s.document().objects()[0].id;
    select(&mut s, vec![Ref::Object(id)], false);
    let zero = s.save_snapshot().unwrap();
    s.begin_transform().unwrap();
    s.preview_transform(Transform::Move { x: 2., y: 3. })
        .unwrap();
    s.confirm().unwrap();
    let saved = s.save_snapshot().unwrap();
    s.mark_saved(&saved).unwrap();
    assert!(!s.is_dirty());
    s.undo();
    assert!(s.is_dirty());
    s.begin_transform().unwrap();
    s.preview_transform(Transform::Move { x: 4., y: 5. })
        .unwrap();
    s.confirm().unwrap();
    assert!(s.is_dirty());
    assert_eq!(s.redo(), UndoEffect::NoChange);
    s.mark_saved(&zero).unwrap();
    assert!(s.is_dirty());
    s.undo();
    assert!(!s.is_dirty());
    assert!(setup("M0 0").mark_saved(&saved).is_err());
}
#[test]
fn failed_preview_is_atomic_and_undo_first_cancels() {
    let mut s = setup("M0 0L1 1");
    let o = &s.document().objects()[0];
    let id = o.id;
    let a = o.path.as_ref().unwrap().subpaths[0].anchors[0].id;
    select(&mut s, vec![Ref::Anchor(id, a)], true);
    let start = s.document().clone();
    s.begin_transform().unwrap();
    s.preview_transform(Transform::Move { x: 2., y: 3. })
        .unwrap();
    let valid = s.document().clone();
    assert!(
        s.preview_transform(Transform::Move { x: f64::NAN, y: 0. })
            .is_err()
    );
    assert_eq!(s.document(), &valid);
    assert!(s.confirm().is_err());
    assert!(s.save_snapshot().is_err());
    assert_eq!(s.undo(), UndoEffect::CancelledPreview);
    assert_eq!(s.document(), &start);
    assert_eq!(s.history_len(), 0);
}
#[test]
fn unsafe_coordinates_and_unsupported_targets_fail_without_mutation() {
    for (body, whole) in [
        (
            "<g transform='translate(1e100)'><path d='M1 0L2 1'/></g>",
            false,
        ),
        (
            "<g transform='translate(1e20)'><path d='M0 0L0 1'/></g>",
            false,
        ),
        ("<path transform='translate(1e20)' d='M0 0L0 1'/>", true),
        ("<path d='M1e308 0L1e308 1'/>", true),
        ("<path d='M0 0 C1e308 0 1e308 1 0 1'/>", true),
        ("<g transform='scale(0)'><path d='M0 0L1 1'/></g>", false),
        ("<path d='M0 0Q1 2 3 4'/>", false),
    ] {
        let source = format!("<svg xmlns='{SVG_NS}'>{body}</svg>");
        let mut s = Session::new(SvgDocument::parse(&source).unwrap());
        let o = &s.document().objects()[0];
        let id = o.id;
        let a = o.path.as_ref().unwrap().subpaths[0].anchors[0].id;
        select(
            &mut s,
            vec![if whole {
                Ref::Object(id)
            } else {
                Ref::Anchor(id, a)
            }],
            !whole,
        );
        let start = s.document().clone();
        if s.begin_transform().is_ok() {
            let amount = if body.contains("1e308") { 1e308 } else { 1. };
            assert!(
                s.preview_transform(Transform::Move { x: amount, y: 0. })
                    .is_err(),
                "{source}"
            );
            assert_eq!(s.document(), &start);
            s.cancel();
        }
        assert_eq!(s.committed_document(), &start);
        assert_eq!(s.history_len(), 0);
        assert!(!s.is_dirty());
    }
}
#[test]
fn scope_active_ref_and_selection_are_transient() {
    let mut s = setup("M0 0L1 1");
    let o = &s.document().objects()[0];
    let id = o.id;
    let a = o.path.as_ref().unwrap().subpaths[0].anchors[0].id;
    select(&mut s, vec![Ref::Anchor(id, a)], false);
    assert!(s.begin_transform().is_err());
    assert!(!s.is_dirty());
    assert_eq!(s.history_len(), 0);
    let before = s.selection().clone();
    let mut bad = before.clone();
    bad.active = Some(Ref::Anchor(id, AnchorId(999)));
    assert!(s.set_selection(bad).is_err());
    assert_eq!(s.selection(), &before);
    select(&mut s, vec![Ref::Handle(id, a, Side::Incoming)], true);
    assert!(s.begin_transform().is_err());
}

#[test]
fn multi_object_compound_transaction_and_late_failure_are_atomic() {
    let source = format!(
        "<svg xmlns='{SVG_NS}'><g transform='scale(2)'><path fill-rule='evenodd' d='M0 0L2 0L2 2Z M10 10L11 10L11 11Z'/></g><g transform='translate(10)'><path d='M0 0C1 0 2 0 3 0'/></g></svg>"
    );
    let mut s = Session::new(SvgDocument::parse(&source).unwrap());
    let a = s.document().objects()[0].clone();
    let b = s.document().objects()[1].clone();
    let pa = a.path.as_ref().unwrap();
    let pb = b.path.as_ref().unwrap();
    let selection = Selection {
        selected: BTreeSet::from([
            Ref::Subpath(a.id, pa.subpaths[0].id),
            Ref::Anchor(b.id, pb.subpaths[0].anchors[0].id),
        ]),
        active: Some(Ref::Anchor(b.id, pb.subpaths[0].anchors[0].id)),
        edit_scope: BTreeSet::from([a.id, b.id]),
    };
    s.set_selection(selection).unwrap();
    let original = s.document().clone();
    s.begin_transform().unwrap();
    s.preview_transform(Transform::Move { x: 4., y: 2. })
        .unwrap();
    let first = s.document().objects()[0].path.as_ref().unwrap();
    assert_eq!(
        first.subpaths[0].anchors[0].point,
        Point::new(2., 1.).unwrap()
    );
    assert_eq!(first.subpaths[1], pa.subpaths[1]);
    assert_eq!(first.subpaths[0].id, pa.subpaths[0].id);
    assert_eq!(s.document().objects()[0].fill_rule, "evenodd");
    assert_eq!(
        s.document().objects()[1].path.as_ref().unwrap().subpaths[0].anchors[0].point,
        Point::new(4., 2.).unwrap()
    );
    assert_eq!(s.document().objects()[1].id, b.id);
    reparse_agrees(&s);
    assert!(s.confirm().unwrap());
    assert_eq!(s.history_len(), 1);
    s.undo();
    assert_eq!(s.document(), &original);
    // The second object's tiny legal scale makes a large document delta overflow its local point.
    let source = source.replace("translate(10)", "scale(1e-100)");
    let mut s = Session::new(SvgDocument::parse(&source).unwrap());
    let a = s.document().objects()[0].clone();
    let b = s.document().objects()[1].clone();
    let selection = Selection {
        selected: BTreeSet::from([
            Ref::Anchor(a.id, a.path.as_ref().unwrap().subpaths[0].anchors[0].id),
            Ref::Anchor(b.id, b.path.as_ref().unwrap().subpaths[0].anchors[0].id),
        ]),
        active: None,
        edit_scope: BTreeSet::from([a.id, b.id]),
    };
    s.set_selection(selection).unwrap();
    let original = s.document().clone();
    s.begin_transform().unwrap();
    assert!(
        s.preview_transform(Transform::Move { x: 1e250, y: 0. })
            .is_err()
    );
    assert_eq!(s.document(), &original);
    assert_eq!(s.committed_document(), &original);
    assert!(!s.is_dirty());
    assert_eq!(s.history_len(), 0);
    s.cancel();
}
