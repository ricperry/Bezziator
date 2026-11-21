// SPDX-License-Identifier: GPL-3.0-or-later
use bezziator_core::*;
use bezziator_session::{
    PatternTarget, SelectionCommand as Select, Session, Transform, VisibilityCommand as Vis,
    editing::*,
};
use bezziator_svg::*;
use std::collections::BTreeSet;
fn setup() -> Session {
    let mut s=Session::new(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' xmlns:k='urn:keep'><metadata><k:payload>same</k:payload></metadata><path d='M0 0C10 0 20 0 30 0C40 0 50 0 60 0C70 0 80 0 90 0 M0 50C10 50 20 50 30 50'/><path d='M100 0C110 0 120 0 130 0'/></svg>")).unwrap());
    s.set_edit_mode(true).unwrap();
    s.set_selection(Selection {
        edit_scope: s.document().objects().iter().map(|o| o.id).collect(),
        ..Default::default()
    })
    .unwrap();
    s
}
fn node(s: &Session, o: usize, sub: usize, a: usize) -> Ref {
    let o = &s.document().objects()[o];
    Ref::Anchor(o.id, o.path.as_ref().unwrap().subpaths[sub].anchors[a].id)
}
fn handle(a: Ref, side: Side) -> Ref {
    let Ref::Anchor(id, a) = a else { panic!() };
    Ref::Handle(id, a, side)
}
fn segment(s: &Session, o: usize, sub: usize, i: usize) -> Ref {
    let o = &s.document().objects()[o];
    Ref::Segment(o.id, o.path.as_ref().unwrap().subpaths[sub].segments[i].id)
}
fn sub(s: &Session, o: usize, i: usize) -> Ref {
    let o = &s.document().objects()[o];
    Ref::Subpath(o.id, o.path.as_ref().unwrap().subpaths[i].id)
}
fn allowed(s: &Session) -> BTreeSet<ObjectId> {
    s.document().objects().iter().map(|o| o.id).collect()
}
fn select(s: &mut Session, refs: &[Ref], active: Option<Ref>) {
    s.set_selection(Selection {
        selected: refs.iter().copied().collect(),
        active,
        edit_scope: s.selection().edit_scope.clone(),
    })
    .unwrap()
}
fn vis(s: &mut Session, c: Vis) {
    s.apply_visibility(c, &allowed(s)).unwrap();
}
#[test]
fn anchor_hides_handles_but_not_base_segment_and_reveal_does_not_select() {
    let mut s = setup();
    let a = node(&s, 0, 0, 1);
    let h = handle(a, Side::Outgoing);
    let seg = segment(&s, 0, 0, 1);
    select(&mut s, &[a], Some(h));
    let before = s.document().clone();
    vis(&mut s, Vis::HideSelected);
    assert!(!s.is_ref_visible(a));
    assert!(!s.is_ref_visible(h));
    assert!(!s.is_ref_visible(handle(a, Side::Incoming)));
    assert!(s.is_ref_visible(seg));
    assert!(s.preview_hidden_objects().is_empty());
    assert!(s.selection().selected.is_empty());
    assert_eq!(s.selection().active, None);
    assert_eq!(s.document(), &before);
    vis(&mut s, Vis::Reveal);
    assert!(s.is_ref_visible(a));
    assert!(s.selection().selected.is_empty());
    assert_eq!(s.history_len(), 0);
    assert!(!s.is_dirty());
}
#[test]
fn subpath_masks_patterns_and_routes_without_changing_source_ordinals() {
    let mut s = setup();
    let component = sub(&s, 0, 1);
    select(&mut s, &[component], Some(component));
    vis(&mut s, Vis::HideSelected);
    assert!(!s.is_ref_visible(node(&s, 0, 1, 0)));
    assert!(!s.is_ref_visible(segment(&s, 0, 1, 0)));
    assert!(s.is_ref_visible(node(&s, 0, 0, 0)));
    let universe = allowed(&s);
    s.apply_selection_command(
        Select::Pattern {
            target: PatternTarget::Nodes,
            every: 2,
            starting_at: 1,
        },
        &universe,
    )
    .unwrap();
    assert_eq!(s.selection().selected.len(), 3);
    let hidden = node(&s, 0, 0, 1);
    select(&mut s, &[hidden], Some(hidden));
    vis(&mut s, Vis::HideSelected);
    let a = node(&s, 0, 0, 0);
    let b = node(&s, 0, 0, 3);
    select(&mut s, &[a], Some(a));
    s.apply_selection_command(Select::RouteTo { target: b }, &allowed(&s))
        .unwrap();
    assert!(s.selection().selected.contains(&node(&s, 0, 0, 2)));
    assert!(!s.selection().selected.contains(&hidden));
    assert_eq!(s.selection().active, Some(b));
}
#[test]
fn focus_keeps_manual_hides_separate_and_segment_keeps_only_facing_handles() {
    let mut s = setup();
    let a = node(&s, 0, 0, 1);
    let hidden = handle(a, Side::Incoming);
    select(&mut s, &[hidden], Some(hidden));
    vis(&mut s, Vis::HideSelected);
    let keep = node(&s, 0, 0, 2);
    select(&mut s, &[keep], Some(keep));
    vis(&mut s, Vis::ToggleFocus);
    assert!(s.is_ref_visible(keep));
    assert!(s.is_ref_visible(handle(keep, Side::Outgoing)));
    assert!(!s.is_ref_visible(a));
    vis(&mut s, Vis::ToggleFocus);
    assert!(s.is_ref_visible(a));
    assert!(!s.is_ref_visible(hidden));
    let seg = segment(&s, 0, 0, 1);
    select(&mut s, &[seg], Some(seg));
    vis(&mut s, Vis::ToggleFocus);
    assert!(s.is_ref_visible(a));
    assert!(s.is_ref_visible(keep));
    assert!(s.is_ref_visible(handle(a, Side::Outgoing)));
    assert!(s.is_ref_visible(handle(keep, Side::Incoming)));
    assert!(!s.is_ref_visible(handle(keep, Side::Outgoing)));
    vis(&mut s, Vis::Reveal);
    assert!(s.focus_refs().is_some());
    assert!(!s.is_ref_visible(hidden));
    assert!(s.preview_hidden_objects().is_empty());
    s.set_edit_mode(false).unwrap();
    assert!(s.focus_refs().is_none());
    assert!(s.is_ref_visible(hidden));
    let doc =
        SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path d='M0 0L30 0'/></svg>")).unwrap();
    let mut s = Session::new(doc);
    s.set_edit_mode(true).unwrap();
    s.set_selection(Selection {
        edit_scope: allowed(&s),
        ..Default::default()
    })
    .unwrap();
    let seg = segment(&s, 0, 0, 0);
    select(&mut s, &[seg], Some(seg));
    vis(&mut s, Vis::ToggleFocus);
    s.begin_selected_segment_reshape().unwrap();
    s.preview_segment_reshape(0., 3.).unwrap();
    s.confirm().unwrap();
    assert!(s.is_ref_visible(handle(node(&s, 0, 0, 0), Side::Outgoing)));
    assert!(s.is_ref_visible(handle(node(&s, 0, 0, 1), Side::Incoming)));
}
#[test]
fn hide_unselected_preserves_kept_children_and_object_isolation() {
    let mut s = setup();
    let a = node(&s, 0, 0, 1);
    select(&mut s, &[a], Some(a));
    vis(&mut s, Vis::HideUnselected);
    assert!(s.is_ref_visible(a));
    assert!(s.is_ref_visible(handle(a, Side::Incoming)));
    assert!(s.is_ref_visible(handle(a, Side::Outgoing)));
    assert!(!s.is_ref_visible(node(&s, 0, 0, 0)));
    assert!(!s.is_ref_visible(sub(&s, 0, 1)));
    assert!(s.preview_hidden_objects().is_empty());
    vis(&mut s, Vis::Reveal);
    let manual = node(&s, 0, 0, 0);
    select(&mut s, &[manual], Some(manual));
    vis(&mut s, Vis::HideSelected);
    s.set_edit_mode(false).unwrap();
    let o = Ref::Object(s.document().objects()[0].id);
    select(&mut s, &[o], Some(o));
    vis(&mut s, Vis::ToggleFocus);
    assert_eq!(
        s.preview_hidden_objects(),
        BTreeSet::from([s.document().objects()[1].id])
    );
    vis(&mut s, Vis::ToggleFocus);
    assert!(s.preview_hidden_objects().is_empty());
    assert!(!s.is_ref_visible(manual));
    vis(&mut s, Vis::HideUnselected);
    assert_eq!(
        s.preview_hidden_objects(),
        BTreeSet::from([s.document().objects()[1].id])
    );
    assert!(s.is_ref_visible(o));
}
#[test]
fn hide_selection_survives_history_without_mutating_history_entries() {
    let mut s = setup();
    let a = node(&s, 0, 0, 1);
    select(&mut s, &[a], Some(a));
    let before = s.document().clone();
    s.begin_transform().unwrap();
    s.preview_transform(Transform::Move { x: 0., y: 2. })
        .unwrap();
    s.confirm().unwrap();
    let after = s.document().clone();
    let saved = s.save_snapshot().unwrap();
    s.mark_saved(&saved).unwrap();
    vis(&mut s, Vis::HideSelected);
    assert!(!s.is_dirty());
    assert_eq!(s.history_len(), 1);
    s.undo();
    assert_eq!(s.document(), &before);
    assert!(s.is_dirty());
    assert!(s.selection().selected.is_empty());
    s.redo();
    assert_eq!(s.document(), &after);
    assert!(!s.is_dirty());
    assert!(s.selection().selected.is_empty());
    vis(&mut s, Vis::Reveal);
    s.undo();
    assert_eq!(s.selection().selected, BTreeSet::from([a]));
    assert_eq!(s.history_len(), 1);
}
#[test]
fn hidden_nodes_not_influenced_and_hidden_components_not_snap_targets() {
    let mut s = Session::new(
        SvgDocument::parse(format!(
            "<svg xmlns='{SVG_NS}'><path d='M0 0L10 0L20 0'/></svg>"
        ))
        .unwrap(),
    );
    s.set_edit_mode(true).unwrap();
    s.set_selection(Selection {
        edit_scope: allowed(&s),
        ..Default::default()
    })
    .unwrap();
    let hidden = node(&s, 0, 0, 1);
    select(&mut s, &[hidden], Some(hidden));
    vis(&mut s, Vis::HideSelected);
    let seed = node(&s, 0, 0, 0);
    select(&mut s, &[seed], Some(seed));
    s.begin_transform().unwrap();
    s.preview_edit(
        Motion::Move { x: 0., y: 6. },
        &EditSettings {
            proportional: true,
            radius: 30.,
            falloff: Falloff::Linear,
            ..Default::default()
        },
    )
    .unwrap();
    let path = s.document().objects()[0].path.as_ref().unwrap();
    assert_eq!(
        path.subpaths[0].anchors[1].point,
        Point::new(10., 0.).unwrap()
    );
    assert!((path.subpaths[0].anchors[2].point.y - 2.).abs() < 1e-10);
    s.cancel();
    let mut s=Session::new(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path d='M0 0C10 0 20 0 30 0'/><path d='M14 3L14 20'/><path d='M16 3L16 20'/></svg>")).unwrap());
    s.set_edit_mode(true).unwrap();
    s.set_selection(Selection {
        edit_scope: allowed(&s),
        ..Default::default()
    })
    .unwrap();
    let hidden = sub(&s, 1, 0);
    select(&mut s, &[hidden], Some(hidden));
    vis(&mut s, Vis::HideSelected);
    let h = handle(node(&s, 0, 0, 0), Side::Outgoing);
    select(&mut s, &[h], Some(h));
    s.begin_transform().unwrap();
    s.preview_edit(
        Motion::Move { x: 2., y: 3. },
        &EditSettings {
            snap: true,
            grid: 0.,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(s.snap_feedback().unwrap().target, Some(node(&s, 2, 0, 0)));
    s.cancel();
}
#[test]
fn active_operation_rejects_visibility_and_stale_refs_are_pruned() {
    let mut s = setup();
    let a = node(&s, 0, 0, 0);
    select(&mut s, &[a], Some(a));
    s.begin_transform().unwrap();
    s.preview_transform(Transform::Move { x: 2., y: 0. })
        .unwrap();
    let preview = s.document().clone();
    assert!(s.apply_visibility(Vis::HideSelected, &allowed(&s)).is_err());
    assert_eq!(s.document(), &preview);
    assert!(s.hidden_refs().is_empty());
    s.cancel();
    s.set_edit_mode(false).unwrap();
    s.begin_draw(Point::new(0., 100.).unwrap(), false).unwrap();
    s.draw_append(Point::new(30., 100.).unwrap()).unwrap();
    s.finish_draw(false).unwrap();
    let object = *s.selection().selected.first().unwrap();
    vis(&mut s, Vis::HideSelected);
    assert!(s.hidden_refs().contains(&object));
    s.undo();
    assert!(!s.hidden_refs().contains(&object));
    s.redo();
    assert!(s.is_ref_visible(object));
    let fresh = Session::new(s.document().clone());
    assert!(fresh.hidden_refs().is_empty());
    assert!(fresh.focus_refs().is_none());
}
