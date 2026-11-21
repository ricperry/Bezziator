// SPDX-License-Identifier: GPL-3.0-or-later
use bezziator_core::*;
use bezziator_session::{PatternTarget, RefKind, SelectionCommand as Cmd, Session, Transform};
use bezziator_svg::*;
use std::collections::BTreeSet;
fn setup() -> Session {
    let mut s=Session::new(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' xmlns:k='urn:keep'><metadata><k:payload>unchanged</k:payload></metadata><path d='M0 0C0 0 8 0 10 0L20 0C22 0 28 0 30 0 M0 50L10 50C20 50 30 50 40 50'/><path d='M100 0C110 0 120 0 130 0C140 0 150 0 160 0'/><path style='display:none' d='M200 0L210 0'/><path xmlns:i='http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd' i:insensitive='true' d='M220 0L230 0'/></svg>")).unwrap());
    s.set_edit_mode(true).unwrap();
    s.set_selection(Selection {
        edit_scope: s
            .document()
            .objects()
            .iter()
            .filter(|o| o.visible && !o.locked)
            .map(|o| o.id)
            .collect(),
        ..Default::default()
    })
    .unwrap();
    s
}
fn allowed(s: &Session) -> BTreeSet<ObjectId> {
    s.document().objects().iter().map(|o| o.id).collect()
}
fn node(s: &Session, o: usize, sub: usize, a: usize) -> Ref {
    let o = &s.document().objects()[o];
    Ref::Anchor(o.id, o.path.as_ref().unwrap().subpaths[sub].anchors[a].id)
}
fn side(r: Ref, side: Side) -> Ref {
    let Ref::Anchor(id, a) = r else { panic!() };
    Ref::Handle(id, a, side)
}
fn select(s: &mut Session, selected: &[Ref], active: Option<Ref>) {
    s.set_selection(Selection {
        selected: selected.iter().copied().collect(),
        active,
        edit_scope: s.selection().edit_scope.clone(),
    })
    .unwrap()
}
fn apply(s: &mut Session, c: Cmd) -> bool {
    s.apply_selection_command(c, &allowed(s)).unwrap()
}
fn pattern(s: &mut Session, target: PatternTarget, every: usize, starting_at: usize) {
    apply(
        s,
        Cmd::Pattern {
            target,
            every,
            starting_at,
        },
    );
}
#[test]
fn patterns_restart_per_subpath_and_actual_handle_phase() {
    let mut s = setup();
    pattern(&mut s, PatternTarget::Nodes, 2, 1);
    assert_eq!(s.selection().selected.len(), 6);
    let first = node(&s, 0, 0, 0);
    assert_eq!(s.selection().active, Some(first));
    pattern(&mut s, PatternTarget::Nodes, 2, 2);
    assert_eq!(s.selection().selected.len(), 4);
    pattern(&mut s, PatternTarget::Nodes, 3, 2);
    assert_eq!(s.selection().selected.len(), 3);
    let expected = s.selection().clone();
    pattern(&mut s, PatternTarget::Nodes, 3, 5);
    assert_eq!(s.selection(), &expected);
    pattern(&mut s, PatternTarget::Incoming, 1, 1);
    assert_eq!(s.selection().selected.len(), 5);
    assert!(
        s.selection()
            .selected
            .iter()
            .all(|r| RefKind::of(*r) == RefKind::Incoming)
    );
    pattern(&mut s, PatternTarget::Outgoing, 2, 1);
    assert_eq!(s.selection().selected.len(), 3);
    assert!(
        s.selection()
            .selected
            .contains(&side(first, Side::Outgoing))
    );
    pattern(&mut s, PatternTarget::Outgoing, 2, 2);
    assert_eq!(s.selection().selected.len(), 2);
    assert!(
        s.selection()
            .selected
            .contains(&side(node(&s, 0, 1, 1), Side::Outgoing))
    );
    assert!(
        !s.selection()
            .selected
            .contains(&side(node(&s, 0, 1, 0), Side::Outgoing))
    );
    let before = s.selection().clone();
    assert!(
        s.apply_selection_command(
            Cmd::Pattern {
                target: PatternTarget::Nodes,
                every: 0,
                starting_at: 1
            },
            &allowed(&s)
        )
        .is_err()
    );
    assert_eq!(s.selection(), &before);
    assert!(
        s.apply_selection_command(
            Cmd::Pattern {
                target: PatternTarget::Nodes,
                every: 2,
                starting_at: 0
            },
            &allowed(&s)
        )
        .is_err()
    );
}
#[test]
fn independent_active_same_kind_sides_and_missing_active() {
    let mut s = setup();
    let a = node(&s, 0, 0, 0);
    let active = side(node(&s, 1, 0, 1), Side::Outgoing);
    select(&mut s, &[a], Some(active));
    apply(&mut s, Cmd::SameKind);
    assert_eq!(s.selection().selected.len(), 5);
    assert_eq!(s.selection().active, Some(active));
    assert!(
        s.selection()
            .selected
            .iter()
            .all(|r| RefKind::of(*r) == RefKind::Outgoing)
    );
    select(&mut s, &[a], None);
    let before = s.selection().clone();
    assert!(
        s.apply_selection_command(Cmd::SameKind, &allowed(&s))
            .is_err()
    );
    assert_eq!(s.selection(), &before);
}
#[test]
fn invert_preserves_other_kinds_and_checks_universe() {
    let mut s = setup();
    let a = node(&s, 0, 0, 0);
    let b = node(&s, 0, 0, 1);
    let o = &s.document().objects()[0];
    let segment = Ref::Segment(o.id, o.path.as_ref().unwrap().subpaths[0].segments[0].id);
    select(&mut s, &[a, segment], Some(a));
    apply(
        &mut s,
        Cmd::Invert {
            universe: vec![a, b, b],
        },
    );
    assert_eq!(s.selection().selected, BTreeSet::from([b, segment]));
    assert_eq!(s.selection().active, Some(b));
    let active = side(a, Side::Outgoing);
    select(&mut s, &[a], Some(active));
    apply(
        &mut s,
        Cmd::Invert {
            universe: vec![a, b],
        },
    );
    assert_eq!(s.selection().active, Some(active));
    let before = s.selection().clone();
    assert!(
        s.apply_selection_command(
            Cmd::Invert {
                universe: vec![side(b, Side::Outgoing)]
            },
            &allowed(&s)
        )
        .is_err()
    );
    assert_eq!(s.selection(), &before);
}
#[test]
fn linked_stays_one_subpath_kind_and_subtraction_falls_back_eligible() {
    let mut s = setup();
    let a = node(&s, 0, 0, 0);
    let other = node(&s, 0, 1, 0);
    select(&mut s, &[other], None);
    apply(
        &mut s,
        Cmd::Linked {
            pointed: a,
            subtract: false,
        },
    );
    assert_eq!(s.selection().selected.len(), 5);
    assert_eq!(s.selection().active, Some(a));
    apply(
        &mut s,
        Cmd::Linked {
            pointed: a,
            subtract: true,
        },
    );
    assert_eq!(s.selection().selected, BTreeSet::from([other]));
    assert_eq!(s.selection().active, Some(other));
    let incoming = side(node(&s, 0, 0, 1), Side::Incoming);
    apply(
        &mut s,
        Cmd::Linked {
            pointed: incoming,
            subtract: false,
        },
    );
    assert_eq!(s.selection().selected.len(), 3);
    assert!(
        !s.selection()
            .selected
            .contains(&side(node(&s, 0, 1, 2), Side::Incoming))
    );
    let sub = Ref::Subpath(
        s.document().objects()[0].id,
        s.document().objects()[0].path.as_ref().unwrap().subpaths[1].id,
    );
    select(&mut s, &[], None);
    apply(
        &mut s,
        Cmd::Linked {
            pointed: sub,
            subtract: false,
        },
    );
    assert_eq!(s.selection().selected, BTreeSet::from([sub]));
    // Hidden selection preserved outside invert's universe must not become fallback active.
    let hidden = node(&s, 2, 0, 0);
    select(&mut s, &[a, hidden], Some(a));
    apply(
        &mut s,
        Cmd::Linked {
            pointed: a,
            subtract: true,
        },
    );
    assert_eq!(s.selection().selected, BTreeSet::from([hidden]));
    assert_eq!(s.selection().active, None);
}
fn custom_closed() -> Session {
    let points = [(0., 0.), (10., 0.), (10., 10.), (0., 10.)];
    let ids = [90, 30, 70, 20];
    let path = Path {
        subpaths: vec![Subpath {
            id: SubpathId(101),
            closed: true,
            anchors: ids
                .into_iter()
                .zip(points)
                .map(|(id, (x, y))| Anchor {
                    id: AnchorId(id),
                    point: Point::new(x, y).unwrap(),
                    incoming: HandleMode::Free,
                    outgoing: HandleMode::Free,
                    symmetrical: false,
                })
                .collect(),
            segments: (0..4)
                .map(|i| Segment {
                    id: SegmentId(110 + i as u128),
                    start: AnchorId(ids[i]),
                    end: AnchorId(ids[(i + 1) % 4]),
                    kind: SegmentKind::Line,
                })
                .collect(),
        }],
    };
    let doc = SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'/>"))
        .unwrap()
        .append_authored_path(ObjectId(100), &path)
        .unwrap();
    let mut s = Session::new(doc);
    s.set_edit_mode(true).unwrap();
    s.set_selection(Selection {
        edit_scope: BTreeSet::from([ObjectId(100)]),
        ..Default::default()
    })
    .unwrap();
    s
}
#[test]
fn source_order_closed_route_tie_seam_and_patterns() {
    let mut s = custom_closed();
    let a = node(&s, 0, 0, 0);
    let b = node(&s, 0, 0, 2);
    select(&mut s, &[a], Some(a));
    apply(&mut s, Cmd::RouteTo { target: b });
    assert_eq!(
        s.selection().selected,
        BTreeSet::from([a, node(&s, 0, 0, 1), b])
    );
    assert_eq!(s.selection().active, Some(b));
    select(&mut s, &[a], Some(a));
    let last = node(&s, 0, 0, 3);
    apply(&mut s, Cmd::RouteTo { target: last });
    assert_eq!(s.selection().selected, BTreeSet::from([a, last]));
    pattern(&mut s, PatternTarget::Nodes, 2, 1);
    assert_eq!(s.selection().selected, BTreeSet::from([a, b]));
    assert_eq!(s.selection().active, Some(a));
    pattern(&mut s, PatternTarget::Outgoing, 1, 1);
    assert!(s.selection().selected.is_empty());
    assert_eq!(s.selection().active, None);
}
#[test]
fn route_chaining_across_components_and_exact_two_command() {
    let mut s = setup();
    let a = node(&s, 0, 0, 0);
    let b = node(&s, 0, 0, 3);
    let unrelated = side(node(&s, 1, 0, 0), Side::Outgoing);
    select(&mut s, &[a, b, unrelated], Some(a));
    apply(&mut s, Cmd::ShortestRoute);
    assert_eq!(s.selection().selected.len(), 5);
    assert_eq!(s.selection().active, Some(b));
    let other = node(&s, 0, 1, 2);
    apply(&mut s, Cmd::RouteTo { target: other });
    assert_eq!(s.selection().active, Some(other));
    assert!(!s.selection().selected.contains(&node(&s, 0, 1, 1)));
    let start = node(&s, 0, 1, 0);
    apply(&mut s, Cmd::RouteTo { target: start });
    assert!(s.selection().selected.contains(&node(&s, 0, 1, 1)));
    let extra = node(&s, 0, 0, 1);
    select(&mut s, &[a, b, extra], Some(a));
    assert!(
        s.apply_selection_command(Cmd::ShortestRoute, &allowed(&s))
            .is_err()
    );
    select(&mut s, &[a, other], Some(a));
    assert!(
        s.apply_selection_command(Cmd::ShortestRoute, &allowed(&s))
            .is_err()
    );
    select(&mut s, &[a, b], Some(unrelated));
    assert!(
        s.apply_selection_command(Cmd::ShortestRoute, &allowed(&s))
            .is_err()
    );
}
#[test]
fn host_visibility_scope_and_object_opaque_selection() {
    let mut s = setup();
    let allowed = BTreeSet::from([
        s.document().objects()[0].id,
        s.document().objects()[2].id,
        s.document().objects()[3].id,
    ]);
    s.apply_selection_command(
        Cmd::Pattern {
            target: PatternTarget::Nodes,
            every: 1,
            starting_at: 1,
        },
        &allowed,
    )
    .unwrap();
    assert_eq!(s.selection().selected.len(), 7);
    let mut sel = s.selection().clone();
    sel.edit_scope.clear();
    s.set_selection(sel).unwrap();
    s.apply_selection_command(
        Cmd::Pattern {
            target: PatternTarget::Nodes,
            every: 1,
            starting_at: 1,
        },
        &allowed,
    )
    .unwrap();
    assert!(s.selection().selected.is_empty());
    assert_eq!(s.selection().active, None);
    let mut s = Session::new(
        SvgDocument::parse(format!(
            "<svg xmlns='{SVG_NS}'><path d='M0 0R10 10'/><path d='M0 0L10 10'/></svg>"
        ))
        .unwrap(),
    );
    let r = Ref::Object(s.document().objects()[0].id);
    apply(
        &mut s,
        Cmd::Linked {
            pointed: r,
            subtract: false,
        },
    );
    assert_eq!(s.selection().selected, BTreeSet::from([r]));
    apply(&mut s, Cmd::SameKind);
    assert_eq!(s.selection().selected.len(), 2);
}
#[test]
fn selection_never_changes_history_checkpoint_redo_or_active_preview() {
    let mut s = setup();
    let a = node(&s, 0, 0, 0);
    select(&mut s, &[a], Some(a));
    let initial = s.document().clone();
    s.begin_transform().unwrap();
    s.preview_transform(Transform::Move { x: 2., y: 3. })
        .unwrap();
    let preview = s.document().clone();
    let selected = s.selection().clone();
    let command = Cmd::Pattern {
        target: PatternTarget::Nodes,
        every: 2,
        starting_at: 1,
    };
    assert!(s.check_selection_command(&command, &allowed(&s)).is_ok());
    assert!(
        s.apply_selection_command(command.clone(), &allowed(&s))
            .is_err()
    );
    assert_eq!(s.document(), &preview);
    assert_eq!(s.selection(), &selected);
    s.confirm().unwrap();
    let after = s.document().clone();
    s.undo();
    assert_eq!(s.document(), &initial);
    assert!(!s.is_dirty());
    let revision = s.revision();
    apply(&mut s, command);
    assert_eq!(s.document(), &initial);
    assert_eq!(s.revision(), revision);
    assert_eq!(s.history_len(), 1);
    assert!(s.can_redo());
    assert!(!s.is_dirty());
    s.redo();
    assert_eq!(s.document(), &after);
    assert!(s.is_dirty());
    let saved = s.save_snapshot().unwrap();
    s.mark_saved(&saved).unwrap();
    pattern(&mut s, PatternTarget::Outgoing, 1, 1);
    assert!(!s.is_dirty());
    assert_eq!(s.document(), &after);
    assert_eq!(s.history_len(), 1);
    assert!(
        s.document()
            .source()
            .contains("<k:payload>unchanged</k:payload>")
    );
}

#[test]
fn selection_does_not_require_foreign_mode_adoption() {
    let doc=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' xmlns:s='{SODIPODI_NS}'><path s:nodetypes='aca' d='M0 0C10 0 20 0 30 0C40 0 50 0 60 0'/></svg>")).unwrap();
    let mut s = Session::new(doc);
    s.set_edit_mode(true).unwrap();
    s.set_selection(Selection {
        edit_scope: BTreeSet::from([s.document().objects()[0].id]),
        ..Default::default()
    })
    .unwrap();
    let before = s.document().clone();
    pattern(&mut s, PatternTarget::Nodes, 1, 1);
    assert_eq!(s.selection().selected.len(), 3);
    pattern(&mut s, PatternTarget::Incoming, 1, 1);
    assert_eq!(s.selection().selected.len(), 2);
    assert_eq!(s.document(), &before);
    assert_eq!(s.history_len(), 0);
}
#[test]
fn explicit_all_kinds_replaces_filter_without_history_or_scope_leak() {
    let mut s = setup();
    let source = s.document().source().to_string();
    let scope = s.selection().edit_scope.clone();
    let revision = s.revision();
    for (kind, count) in [
        (RefKind::Anchor, 10),
        (RefKind::Incoming, 5),
        (RefKind::Outgoing, 5),
        (RefKind::Segment, 7),
        (RefKind::Subpath, 3),
    ] {
        apply(&mut s, Cmd::AllKinds { kinds: vec![kind] });
        assert_eq!(s.selection().selected.len(), count);
        assert!(
            s.selection()
                .selected
                .iter()
                .all(|r| RefKind::of(*r) == kind && scope.contains(&r.object()))
        );
    }
    apply(
        &mut s,
        Cmd::AllKinds {
            kinds: vec![RefKind::Incoming, RefKind::Outgoing],
        },
    );
    assert_eq!(s.selection().selected.len(), 10);
    assert_eq!(s.document().source(), source);
    assert_eq!(s.revision(), revision);
    assert_eq!(s.history_len(), 0);
    let selection = s.selection().clone();
    assert!(
        s.apply_selection_command(Cmd::AllKinds { kinds: vec![] }, &allowed(&s))
            .is_err()
    );
    assert_eq!(s.selection(), &selection);
}
