// SPDX-License-Identifier: GPL-3.0-or-later
use bezziator_core::*;
use bezziator_session::*;
use bezziator_svg::*;
use std::collections::BTreeSet;
const FLAG: &str = include_str!("../../../fixtures/r3b2/host-flag-native-saved.svg");
const AUTO: &str = include_str!("../../../fixtures/r3b2/host-auto-native-saved.svg");
fn selected(input: &str) -> Session {
    let mut s = Session::new(SvgDocument::parse(input).unwrap());
    let id = s.document().objects()[0].id;
    s.set_selection(Selection {
        selected: BTreeSet::from([Ref::Object(id)]),
        active: Some(Ref::Object(id)),
        ..Default::default()
    })
    .unwrap();
    s
}
#[test]
fn actual_host_flag_adoption_is_immutable_one_entry_exact_cancel_undo_redo_and_edit() {
    let mut s = selected(FLAG);
    let before = s.document().clone();
    let selection = s.selection().clone();
    let p = s.prepare_adopt_host_state().unwrap();
    assert!(p.changed());
    assert_eq!(p.report.paths, 1);
    assert_eq!(p.report.nodes, 3);
    assert_eq!(p.report.authoritative_paths, 1);
    assert_eq!(s.document(), &before);
    assert_eq!(s.history_len(), 0);
    drop(p);
    assert_eq!(s.document(), &before);
    let p = s.prepare_adopt_host_state().unwrap();
    assert!(s.commit_adopt_host_state(p).unwrap());
    let after = s.document().clone();
    assert_eq!(s.history_len(), 1);
    assert_eq!(s.selection(), &selection);
    assert!(after.objects()[0].has_authoritative_state());
    assert_eq!(after.objects()[0].nodetypes.codes.as_deref(), Some("csc"));
    assert_eq!(after.objects()[0].path, before.objects()[0].path);
    assert!(!s.prepare_adopt_host_state().unwrap().changed());
    s.undo();
    assert_eq!(s.document(), &before);
    assert_eq!(s.selection(), &selection);
    s.redo();
    assert_eq!(s.document(), &after);
    let id = s.document().objects()[0].id;
    let a = s.document().objects()[0].path.as_ref().unwrap().subpaths[0].anchors[1].id;
    s.set_edit_mode(true).unwrap();
    s.set_selection(Selection {
        selected: BTreeSet::from([Ref::Anchor(id, a)]),
        active: Some(Ref::Anchor(id, a)),
        edit_scope: BTreeSet::from([id]),
    })
    .unwrap();
    s.begin_transform().unwrap();
    s.preview_transform(Transform::Move { x: 2., y: 3. })
        .unwrap();
    s.cancel();
    assert_eq!(s.document(), &after);
    s.begin_transform().unwrap();
    s.preview_transform(Transform::Move { x: 2., y: 3. })
        .unwrap();
    s.confirm().unwrap();
    assert_eq!(s.history_len(), 2);
    s.undo();
    assert_eq!(s.document(), &after);
}
#[test]
fn plans_reject_foreign_session_selection_mode_revision_and_live_operation() {
    let mut s = selected(FLAG);
    let p = s.prepare_adopt_host_state().unwrap();
    let mut other = selected(FLAG);
    assert!(other.commit_adopt_host_state(p).is_err());
    let p = s.prepare_adopt_host_state().unwrap();
    let sel = s.selection().clone();
    s.set_selection(sel).unwrap();
    assert!(s.commit_adopt_host_state(p).is_err());
    let p = s.prepare_adopt_host_state().unwrap();
    s.set_edit_mode(true).unwrap();
    assert!(s.commit_adopt_host_state(p).is_err());
    s.set_edit_mode(false).unwrap();
    let p = s.prepare_adopt_host_state().unwrap();
    s.begin_transform().unwrap();
    assert!(s.commit_adopt_host_state(p).is_err());
    s.cancel();
    let stale = s.prepare_adopt_host_state().unwrap();
    let current = s.prepare_adopt_host_state().unwrap();
    s.commit_adopt_host_state(current).unwrap();
    s.undo();
    assert!(s.commit_adopt_host_state(stale).is_err());
    assert_eq!(s.document().source(), FLAG);
    assert!(!s.is_dirty());
}
#[test]
fn foreign_archive_only_then_free_and_two_undos_restore_exact_original() {
    let mut s = selected(AUTO);
    let before = s.document().clone();
    let plan = s.prepare_adopt_host_state().unwrap();
    assert_eq!(plan.report.authoritative_paths, 0);
    assert_eq!(plan.report.remaining_foreign, 1);
    s.commit_adopt_host_state(plan).unwrap();
    let archived = s.document().clone();
    assert_eq!(
        archived.objects()[0].private_state,
        PrivateStateStatus::Absent
    );
    assert!(
        archived
            .check_editable(archived.objects()[0].id, true)
            .is_err()
    );
    let free = s.prepare_node_modes(NodeModeRecovery::Free).unwrap();
    s.commit_node_modes(free).unwrap();
    assert!(s.document().objects()[0].has_authoritative_state());
    assert_eq!(s.history_len(), 2);
    s.undo();
    assert_eq!(s.document(), &archived);
    s.undo();
    assert_eq!(s.document(), &before);
    s.redo();
    assert_eq!(s.document(), &archived);
}
#[test]
fn multi_path_late_schema_failure_is_atomic_and_valid_batch_keeps_current_ids() {
    let d = SvgDocument::parse(FLAG).unwrap();
    let o = &d.objects()[0];
    let raw = &d.source()[d.nodes()[o.node].range.clone()];
    let raw = raw.replace("id=\"open\"", "id=\"other\"");
    let first = d.source()[d.nodes()[o.node].range.clone()].to_string();
    let source = format!(
        "<svg xmlns='{SVG_NS}' xmlns:sodipodi='{SODIPODI_NS}' xmlns:bzstate0='urn:bezziator:document:1'>{first}{raw}</svg>"
    );
    let mut s = selected(&source);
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
    let p = s.prepare_adopt_host_state().unwrap();
    assert_eq!(p.report.paths, 2);
    s.commit_adopt_host_state(p).unwrap();
    for (a, b) in s.document().objects().iter().zip(before.objects()) {
        assert_eq!(a.id, b.id);
        assert_eq!(a.path, b.path);
    }
    s.undo();
    assert_eq!(s.document(), &before);
    let mut bad = source.clone();
    let at = bad.rfind("&quot;in&quot;:&quot;free&quot;").unwrap();
    bad.replace_range(
        at..at + "&quot;in&quot;:&quot;free&quot;".len(),
        "&quot;in&quot;:&quot;invalid&quot;",
    );
    let mut s = selected(&bad);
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
    assert!(s.prepare_adopt_host_state().is_err());
    assert_eq!(s.document(), &before);
    assert_eq!(s.history_len(), 0);
    assert!(!s.operation_active());
}
