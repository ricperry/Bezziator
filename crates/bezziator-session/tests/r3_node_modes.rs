// SPDX-License-Identifier: GPL-3.0-or-later
use bezziator_core::*;
use bezziator_session::*;
use bezziator_svg::*;
use std::collections::BTreeSet;
fn svg(d: &str, codes: &str) -> Session {
    Session::new(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' xmlns:s='{SODIPODI_NS}'><path d='{d}' s:nodetypes='{codes}'/></svg>")).unwrap())
}
fn object(s: &mut Session) {
    let id = s.document().objects()[0].id;
    s.set_selection(Selection {
        selected: BTreeSet::from([Ref::Object(id)]),
        active: Some(Ref::Object(id)),
        ..Default::default()
    })
    .unwrap();
}
#[test]
fn foreign_auto_free_is_flag_only_one_entry_noop_undo_and_stale_plan() {
    let mut s = svg("M0 0 C20 0 30 20 50 20 C70 20 80 0 100 0", "cac");
    object(&mut s);
    let original = s.document().clone();
    let ids = s.selection().clone();
    let d = s.document().objects()[0].commands.clone();
    assert!(
        s.document()
            .check_editable(s.document().objects()[0].id, true)
            .is_err()
    );
    let plan = s.prepare_node_modes(NodeModeRecovery::Free).unwrap();
    assert!(plan.changed());
    assert_eq!(plan.report.curve_deviation_bound, 0.);
    assert_eq!(s.document(), &original);
    assert_eq!(s.history_len(), 0);
    assert!(s.commit_node_modes(plan).unwrap());
    assert_eq!(
        s.document().objects()[0].nodetypes.codes.as_deref(),
        Some("ccc")
    );
    assert_eq!(s.document().objects()[0].commands, d);
    assert_eq!(s.selection(), &ids);
    assert!(s.document().objects()[0].has_authoritative_state());
    assert!(
        !s.prepare_node_modes(NodeModeRecovery::Free)
            .unwrap()
            .changed()
    );
    assert_eq!(s.history_len(), 1);
    s.undo();
    assert_eq!(s.document(), &original);
    let plan = s.prepare_node_modes(NodeModeRecovery::Free).unwrap();
    let selection = s.selection().clone();
    s.set_selection(selection).unwrap();
    assert!(s.commit_node_modes(plan).is_err());
    assert_eq!(s.document(), &original);
}
#[test]
fn rounded_pair_normalization_fixed_outgoing_and_batch_bound() {
    let mut s = svg(
        "M0 0 C20 0 124.94358 9.9487129 180 60 C235.05642 110.05129 280 0 300 0",
        "czc",
    );
    let o = s.document().objects()[0].clone();
    let a = o.path.as_ref().unwrap().subpaths[0].anchors[1].id;
    let fixed = handles::handle(o.path.as_ref().unwrap(), a, Side::Outgoing).unwrap();
    s.set_edit_mode(true).unwrap();
    s.set_selection(Selection {
        selected: BTreeSet::from([Ref::Handle(o.id, a, Side::Outgoing)]),
        active: Some(Ref::Handle(o.id, a, Side::Outgoing)),
        edit_scope: BTreeSet::from([o.id]),
    })
    .unwrap();
    let original = s.document().clone();
    let plan = s.prepare_node_modes(NodeModeRecovery::Normalize).unwrap();
    assert!(plan.report.max_control_displacement > 2.8e-6);
    assert!(plan.report.curve_deviation_bound > 2.8e-6 * 4. / 9.);
    let report = plan.report.clone();
    assert!(s.commit_node_modes(plan).unwrap());
    let p = s.document().object(o.id).unwrap().path.as_ref().unwrap();
    assert_eq!(handles::handle(p, a, Side::Outgoing), Some(fixed));
    assert!(p.anchor(a).unwrap().symmetrical);
    let moved = handles::handle(p, a, Side::Incoming).unwrap();
    assert!((moved.y - 9.94871).abs() < 1e-12);
    assert!((moved.y - 9.9487129).abs() <= report.max_control_displacement);
    s.undo();
    assert_eq!(s.document(), &original);
}
#[test]
fn subset_conversion_preserves_other_foreign_intent_and_late_failure() {
    let mut s = svg(
        "M0 0 C10 0 20 1 30 1 C40 1 50 2 60 2 C70 2 80 0 90 0",
        "caac",
    );
    let o = s.document().objects()[0].clone();
    let a = o.path.as_ref().unwrap().subpaths[0].anchors[1].id;
    s.set_edit_mode(true).unwrap();
    s.set_selection(Selection {
        selected: BTreeSet::from([Ref::Anchor(o.id, a)]),
        active: None,
        edit_scope: BTreeSet::from([o.id]),
    })
    .unwrap();
    let before = s.document().clone();
    let plan = s.prepare_node_modes(NodeModeRecovery::Free).unwrap();
    assert_eq!(plan.report.remaining_foreign, 1);
    s.commit_node_modes(plan).unwrap();
    let o = &s.document().objects()[0];
    assert_eq!(o.nodetypes.codes.as_deref(), Some("ccac"));
    assert!(!o.has_authoritative_state());
    assert_eq!(o.path, before.objects()[0].path);
    assert!(s.document().check_editable(o.id, true).is_err());
    s.undo();
    assert_eq!(s.document(), &before);
    assert!(s.prepare_node_modes(NodeModeRecovery::Normalize).is_err());
    assert_eq!(s.document(), &before);
}
#[test]
fn affected_constraint_frontier_preserves_unselected_pairs_and_generated_neighbors() {
    use std::collections::BTreeMap;
    let d=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path d='M0 0 C20 0 80 0 100 0 C120 0 180 20 200 0 C220 30 280 0 300 0'/></svg>")).unwrap();
    let mut p = d.objects()[0].path.clone().unwrap();
    let ids = p.subpaths[0]
        .anchors
        .iter()
        .map(|a| a.id)
        .collect::<Vec<_>>();
    p.subpaths[0].anchors[2].incoming = HandleMode::Aligned;
    p.subpaths[0].anchors[2].outgoing = HandleMode::Aligned;
    let untouched = (
        handles::handle(&p, ids[2], Side::Incoming),
        handles::handle(&p, ids[2], Side::Outgoing),
    );
    let mut q = p.clone();
    q.subpaths[0].anchors[0].point = Point::new(10., 5.).unwrap();
    let f = handles::constraint_frontier(&p, &q);
    assert_eq!(f, BTreeSet::from([ids[0]]));
    handles::regenerate_affected(&mut q, &BTreeMap::new(), &f).unwrap();
    assert_eq!(
        untouched,
        (
            handles::handle(&q, ids[2], Side::Incoming),
            handles::handle(&q, ids[2], Side::Outgoing)
        )
    );
    p.subpaths[0].anchors[1].incoming = HandleMode::Automatic;
    p.subpaths[0].anchors[1].outgoing = HandleMode::Vector;
    let mut q = p.clone();
    q.subpaths[0].anchors[0].point = Point::new(10., 5.).unwrap();
    let f = handles::constraint_frontier(&p, &q);
    assert_eq!(f, BTreeSet::from([ids[0], ids[1]]));
    let mut oracle = q.clone();
    handles::regenerate(&mut oracle, &BTreeMap::new()).unwrap();
    handles::regenerate_affected(&mut q, &BTreeMap::new(), &f).unwrap();
    for side in [Side::Incoming, Side::Outgoing] {
        assert_eq!(
            handles::handle(&q, ids[1], side),
            handles::handle(&oracle, ids[1], side)
        );
    }
    // Integration: a sole edited outgoing side drives, even with no active ref.
    let mut s = Session::new(d);
    let o = s.document().objects()[0].id;
    let a = ids[2];
    for side in [Side::Incoming, Side::Outgoing] {
        let before = handles::handle(
            s.document().object(o).unwrap().path.as_ref().unwrap(),
            a,
            Side::Outgoing,
        );
        s.set_selection(Selection {
            selected: BTreeSet::from([Ref::Handle(o, a, side)]),
            active: None,
            edit_scope: BTreeSet::from([o]),
        })
        .unwrap();
        s.set_handle_mode(HandleMode::Aligned, false).unwrap();
        if side == Side::Outgoing {
            assert_eq!(
                before,
                handles::handle(
                    s.document().object(o).unwrap().path.as_ref().unwrap(),
                    a,
                    Side::Outgoing
                )
            );
        }
    }
}
#[test]
fn closed_host_seam_move_and_compound_untouched_subpath() {
    let mut s = svg(
        "m0 0 c10 0 20 10 20 20 c-10 10 -30 10 -40 0 c0 -20 10 -20 20 -20 z M100 0L110 0L110 10Z",
        "cccccccc",
    );
    let o = s.document().objects()[0].clone();
    assert!(o.nodetypes.invalid.is_none());
    let p = o.path.as_ref().unwrap();
    let seam = p.subpaths[0].anchors[0].id;
    let untouched = p.subpaths[1].clone();
    s.set_edit_mode(true).unwrap();
    s.set_selection(Selection {
        selected: BTreeSet::from([Ref::Anchor(o.id, seam)]),
        active: Some(Ref::Anchor(o.id, seam)),
        edit_scope: BTreeSet::from([o.id]),
    })
    .unwrap();
    let before = s.document().clone();
    s.begin_transform().unwrap();
    s.preview_transform(Transform::Move { x: 2., y: 3. })
        .unwrap();
    let actual = s.document().object(o.id).unwrap().path.as_ref().unwrap();
    assert_eq!(actual.subpaths[0].segments.last().unwrap().end, seam);
    assert_eq!(actual.subpaths[0].anchors.len(), 3);
    assert_eq!(actual.subpaths[1], untouched);
    assert!(s.document().source().contains("M100 0L110 0L110 10Z"));
    s.cancel();
    assert_eq!(s.document(), &before);
    s.begin_transform().unwrap();
    s.preview_transform(Transform::Move { x: 2., y: 3. })
        .unwrap();
    s.confirm().unwrap();
    assert_eq!(s.history_len(), 1);
    s.undo();
    assert_eq!(s.document(), &before);
    s.redo();
    assert_eq!(
        s.document()
            .object(o.id)
            .unwrap()
            .path
            .as_ref()
            .unwrap()
            .subpaths[1],
        untouched
    );
}
#[test]
fn adjacent_normalizations_bound_both_controls_and_late_target_failure_is_atomic() {
    let mut s = svg(
        "M0 0 C10 0 20 0.001 30 0 C40 0 50 0.001 60 0 C70 0 80 0 90 0",
        "czzc",
    );
    let o = &s.document().objects()[0];
    let id = o.id;
    let a = o.path.as_ref().unwrap().subpaths[0].anchors[1].id;
    let b = o.path.as_ref().unwrap().subpaths[0].anchors[2].id;
    s.set_edit_mode(true).unwrap();
    s.set_selection(Selection {
        selected: BTreeSet::from([Ref::Anchor(id, a), Ref::Handle(id, b, Side::Outgoing)]),
        active: Some(Ref::Handle(id, b, Side::Outgoing)),
        edit_scope: BTreeSet::from([id]),
    })
    .unwrap();
    let before = s.document().clone();
    let plan = s.prepare_node_modes(NodeModeRecovery::Normalize).unwrap();
    assert_eq!(plan.report.changes.len(), 2);
    assert!(plan.report.curve_deviation_bound >= 0.002 * 4. / 9.);
    s.commit_node_modes(plan).unwrap();
    s.undo();
    assert_eq!(s.document(), &before);
    let raw = format!(
        "<svg xmlns='{SVG_NS}' xmlns:n='{SODIPODI_NS}'><path n:nodetypes='czc' d='M0 0 C10 0 20 0.001 30 0 C40 0 50 0 60 0'/><path n:nodetypes='cac' d='M100 0 C110 0 120 0 130 0 C140 0 150 0 160 0'/></svg>"
    );
    let mut s = Session::new(SvgDocument::parse(raw).unwrap());
    let refs = s
        .document()
        .objects()
        .iter()
        .map(|o| Ref::Object(o.id))
        .collect();
    s.set_selection(Selection {
        selected: refs,
        ..Default::default()
    })
    .unwrap();
    let before = s.document().clone();
    assert!(s.prepare_node_modes(NodeModeRecovery::Normalize).is_err());
    assert_eq!(s.document(), &before);
    assert_eq!(s.history_len(), 0);
}

#[test]
fn line_materialization_recomputes_generated_control_owner_at_other_endpoint() {
    use std::collections::BTreeMap;
    let d = SvgDocument::parse(format!(
        "<svg xmlns='{SVG_NS}'><path d='M0 0 L90 0 L90 90'/></svg>"
    ))
    .unwrap();
    let o = &d.objects()[0];
    let mut p = o.path.clone().unwrap();
    let middle = p.subpaths[0].anchors[1].id;
    let last = p.subpaths[0].anchors[2].id;
    p.subpaths[0].anchors[1].outgoing = HandleMode::Automatic;
    let id = o.id;
    let d = d.author_geometry(id, &p).unwrap();
    let mut oracle = p.clone();
    let targets = BTreeMap::from([(last, BTreeSet::from([Side::Incoming]))]);
    handles::materialize_lines(&mut oracle, &targets).unwrap();
    handles::regenerate_affected(
        &mut oracle,
        &BTreeMap::new(),
        &BTreeSet::from([middle, last]),
    )
    .unwrap();
    let expected = handles::handle(&oracle, middle, Side::Outgoing).unwrap();
    let mut s = Session::new(d);
    s.set_selection(Selection {
        selected: BTreeSet::from([Ref::Handle(id, last, Side::Incoming)]),
        active: None,
        edit_scope: BTreeSet::from([id]),
    })
    .unwrap();
    s.set_handle_mode(HandleMode::Free, false).unwrap();
    assert_eq!(
        handles::handle(
            s.document().object(id).unwrap().path.as_ref().unwrap(),
            middle,
            Side::Outgoing
        ),
        Some(expected)
    );
}
#[test]
fn large_indexed_noop_and_sparse_foreign_subset_keep_other_slots() {
    let count = 12000;
    let mut d = "M0 0".to_string();
    for i in 1..count {
        d.push_str(&format!("L{i} 1"));
    }
    let mut s = svg(&d, &"c".repeat(count));
    object(&mut s);
    let before = s.document().clone();
    let p = s.prepare_node_modes(NodeModeRecovery::Free).unwrap();
    assert!(!p.changed());
    assert_eq!(p.report.changes.len(), 0);
    assert_eq!(s.document(), &before);
    let mut codes = "c".repeat(count).into_bytes();
    codes[1] = b'a';
    codes[count - 2] = b'a';
    let mut s = svg(&d, std::str::from_utf8(&codes).unwrap());
    let o = &s.document().objects()[0];
    let id = o.id;
    let a = o.path.as_ref().unwrap().subpaths[0].anchors[1].id;
    s.set_edit_mode(true).unwrap();
    s.set_selection(Selection {
        selected: BTreeSet::from([Ref::Anchor(id, a)]),
        active: None,
        edit_scope: BTreeSet::from([id]),
    })
    .unwrap();
    let source = s.document().source().to_string();
    let p = s.prepare_node_modes(NodeModeRecovery::Free).unwrap();
    assert_eq!(p.report.changes.len(), 1);
    assert_eq!(p.report.remaining_foreign, 1);
    s.commit_node_modes(p).unwrap();
    let o = &s.document().objects()[0];
    assert_eq!(
        o.nodetypes.codes.as_ref().unwrap().as_bytes()[count - 2],
        b'a'
    );
    assert!(!o.has_authoritative_state());
    assert_eq!(o.nodetypes.slots.len(), count);
    s.undo();
    assert_eq!(s.document().source(), source);
}
