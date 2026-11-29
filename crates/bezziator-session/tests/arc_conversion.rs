// SPDX-License-Identifier: GPL-3.0-or-later
use bezziator_core::*;
use bezziator_session::*;
use bezziator_svg::*;
use std::collections::BTreeSet;
fn session() -> Session {
    let mut s = Session::new(
        SvgDocument::parse(include_str!(
            "../../../fixtures/stabilization/mixed-editing.svg"
        ))
        .unwrap(),
    );
    let id = s.document().objects()[1].id;
    s.set_selection(Selection {
        selected: BTreeSet::from([Ref::Object(id)]),
        active: Some(Ref::Object(id)),
        edit_scope: BTreeSet::from([id]),
    })
    .unwrap();
    s
}
#[test]
fn explicit_plan_cancel_stale_commit_undo_redo_and_saved_reopen() {
    let mut s = session();
    let source = s.document().source().to_string();
    let selection = s.selection().clone();
    drop(s.prepare_arc_conversion(0.01).unwrap());
    assert_eq!(s.document().source(), source);
    assert!(!s.is_dirty());
    let stale = s.prepare_arc_conversion(0.01).unwrap();
    s.set_selection(selection.clone()).unwrap();
    assert!(s.commit_arc_conversion(stale).is_err());
    let plan = s.prepare_arc_conversion(0.01).unwrap();
    assert!(s.commit_arc_conversion(plan).unwrap());
    let converted = s.document().source().to_string();
    assert_eq!(s.history_len(), 1);
    assert_eq!(s.selection(), &selection);
    s.undo();
    assert_eq!(s.document().source(), source);
    assert!(!s.is_dirty());
    s.redo();
    assert_eq!(s.document().source(), converted);
    let saved = s.save_snapshot().unwrap();
    s.mark_saved(&saved).unwrap();
    assert!(!s.is_dirty());
    let reopened = SvgDocument::parse(s.document().source()).unwrap();
    assert_eq!(reopened.objects()[1].path, s.document().objects()[1].path);
}
#[test]
fn keyboard_single_node_navigation_is_source_order_scoped_and_does_not_dirty() {
    let mut s = session();
    let id = s.document().objects()[0].id;
    s.set_selection(Selection {
        selected: BTreeSet::from([Ref::Object(id)]),
        active: Some(Ref::Object(id)),
        edit_scope: BTreeSet::from([id]),
    })
    .unwrap();
    s.set_edit_mode(true).unwrap();
    let expected = s
        .document()
        .object(id)
        .unwrap()
        .path
        .as_ref()
        .unwrap()
        .subpaths[0]
        .anchors
        .iter()
        .map(|a| Ref::Anchor(id, a.id))
        .collect::<Vec<_>>();
    for r in &expected {
        s.cycle_path_or_node(false).unwrap();
        assert_eq!(s.selection().active, Some(*r));
        assert_eq!(s.selection().selected, BTreeSet::from([*r]));
    }
    s.cycle_path_or_node(false).unwrap();
    assert_eq!(s.selection().active, Some(expected[0]));
    s.cycle_path_or_node(true).unwrap();
    assert_eq!(s.selection().active, expected.last().copied());
    s.begin_transform().unwrap();
    assert!(s.cycle_path_or_node(false).is_err());
    s.preview_transform(Transform::Move { x: 10., y: 20. })
        .unwrap();
    s.cancel();
    assert!(!s.is_dirty());
    s.begin_transform().unwrap();
    s.preview_transform(Transform::Move { x: 10., y: 20. })
        .unwrap();
    assert!(s.confirm().unwrap());
    assert_eq!(s.history_len(), 1);
}

#[test]
fn line_node_on_mixed_arc_path_moves_exactly_before_optional_approximation() {
    let mut s = session();
    s.set_edit_mode(true).unwrap();
    s.cycle_path_or_node(false).unwrap();
    let original = s.document().source().to_string();
    s.begin_transform().unwrap();
    s.preview_transform(Transform::Move { x: 3., y: 4. })
        .unwrap();
    s.cancel();
    assert_eq!(s.document().source(), original);
    assert_eq!(s.history_len(), 0);
    let plan = s.prepare_arc_conversion(0.01).unwrap();
    assert!(s.commit_arc_conversion(plan).unwrap());
    let source = s.document().source().to_string();
    s.begin_transform().unwrap();
    s.preview_transform(Transform::Move { x: 3., y: 4. })
        .unwrap();
    s.cancel();
    assert_eq!(s.document().source(), source);
    assert_eq!(s.history_len(), 1);
    s.begin_transform().unwrap();
    s.preview_transform(Transform::Move { x: 3., y: 4. })
        .unwrap();
    assert!(s.confirm().unwrap());
    assert_eq!(s.history_len(), 2);
}
