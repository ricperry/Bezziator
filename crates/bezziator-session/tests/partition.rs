use bezziator_core::{curves::Curve, *};
use bezziator_session::{editing::*, *};
use bezziator_svg::*;
fn setup(body: &str) -> Session {
    let mut s=Session::new(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' xmlns:k='urn:keep' width='500' height='300'>{body}<metadata><k:opaque>unchanged</k:opaque></metadata></svg>")).unwrap());
    s.set_edit_mode(true).unwrap();
    s.set_selection(Selection {
        edit_scope: s
            .document()
            .objects()
            .iter()
            .filter(|o| o.path.is_some())
            .map(|o| o.id)
            .collect(),
        ..Default::default()
    })
    .unwrap();
    s
}
fn select(s: &mut Session, refs: Vec<Ref>) {
    let active = refs.last().copied();
    s.set_selection(Selection {
        selected: refs.into_iter().collect(),
        active,
        edit_scope: s.selection().edit_scope.clone(),
    })
    .unwrap()
}
fn edges_same(before: &SvgDocument, after: &SvgDocument) {
    for o in before.objects() {
        if let Some(path) = &o.path {
            for edge in path.subpaths.iter().flat_map(|s| &s.segments) {
                let a = Curve::from_segment(path, edge, o.local_to_document).unwrap();
                let (owner, edge) = after
                    .objects()
                    .iter()
                    .find_map(|q| {
                        q.path
                            .as_ref()
                            .and_then(|p| p.segment(edge.id).map(|e| (q, e)))
                    })
                    .unwrap();
                let b = Curve::from_segment(
                    owner.path.as_ref().unwrap(),
                    edge,
                    owner.local_to_document,
                )
                .unwrap();
                for t in [0., 0.25, 0.5, 0.75, 1.] {
                    let p = a.at(t).unwrap();
                    let q = b.at(t).unwrap();
                    assert!((p.x - q.x).abs().max((p.y - q.y).abs()) < 1e-10);
                }
            }
        }
    }
}
#[test]
fn all_selected_node_cuts_across_transformed_open_closed_paths_preserve_every_edge_and_undo() {
    let mut s = setup(
        "<g transform='translate(20 40) scale(-1.2 .7)' fill='none' stroke='blue'><path id='one' k:note='keep' d='M0 0C10 -10 20 -10 30 0L60 0L90 0 M0 60L30 60L60 60L90 60Z'/><path d='M150 0L180 0L210 0L240 0 M150 60L180 60L210 60L240 60Z'/></g>",
    );
    let old = s.document().clone();
    let refs = old
        .objects()
        .iter()
        .flat_map(|o| {
            o.path.as_ref().unwrap().subpaths.iter().flat_map(|sub| {
                [
                    Ref::Anchor(o.id, sub.anchors[1].id),
                    Ref::Anchor(o.id, sub.anchors[3].id),
                ]
            })
        })
        .collect();
    select(&mut s, refs);
    let selection = s.selection().clone();
    assert!(s.apply_partition(PartitionAction::SplitNodes).unwrap());
    assert_eq!(
        s.document()
            .objects()
            .iter()
            .flat_map(|o| &o.path.as_ref().unwrap().subpaths)
            .map(|s| s.anchors.len())
            .sum::<usize>(),
        22
    );
    assert!(
        s.document()
            .objects()
            .iter()
            .flat_map(|o| &o.path.as_ref().unwrap().subpaths)
            .all(|s| !s.closed)
    );
    edges_same(&old, s.document());
    assert_eq!(s.history_len(), 1);
    assert!(s.document().source().contains("k:note='keep'"));
    let save = s.save_snapshot().unwrap();
    s.mark_saved(&save).unwrap();
    assert_eq!(
        SvgDocument::parse(save.source()).unwrap().objects(),
        s.document().objects()
    );
    s.undo();
    assert_eq!(s.document(), &old);
    assert_eq!(s.selection(), &selection);
    s.redo();
    assert_eq!(s.document().source(), save.source());
    assert!(!s.is_dirty());
}
#[test]
fn endpoints_split_noop_and_rip_rejects_but_literal_closing_line_can_rip() {
    let mut s = setup("<path d='M0 0L30 0'/>");
    let o = s.document().objects()[0].clone();
    select(
        &mut s,
        o.path.as_ref().unwrap().subpaths[0]
            .anchors
            .iter()
            .map(|a| Ref::Anchor(o.id, a.id))
            .collect(),
    );
    let before = s.document().clone();
    let selection = s.selection().clone();
    assert!(!s.apply_partition(PartitionAction::SplitNodes).unwrap());
    assert!(s.apply_partition(PartitionAction::RipNodes).is_err());
    assert_eq!(s.document(), &before);
    assert_eq!(s.selection(), &selection);
    assert_eq!(s.history_len(), 0);
    let mut s = setup("<path d='M0 0L30 0L30 30Z'/>");
    let o = s.document().objects()[0].clone();
    let a = o.path.as_ref().unwrap().subpaths[0].anchors[2].id;
    let before = s.document().clone();
    select(&mut s, vec![Ref::Anchor(o.id, a)]);
    s.apply_partition(PartitionAction::RipNodes).unwrap();
    assert!(s.construction_move_active());
    s.preview_edit(Motion::Move { x: 10., y: -5. }, &EditSettings::default())
        .unwrap();
    assert_eq!(
        s.document().objects()[0]
            .path
            .as_ref()
            .unwrap()
            .anchor(a)
            .unwrap()
            .point,
        o.path.as_ref().unwrap().anchor(a).unwrap().point
    );
    s.cancel();
    assert_eq!(s.document(), &before);
}
#[test]
fn rip_captured_seed_fixed_side_cancel_zero_one_commit_and_constraints_guard() {
    let mut s = setup("<path d='M0 0C10 10 20 10 30 0C40 -10 50 -10 60 0'/>");
    let o = s.document().objects()[0].clone();
    let mid = o.path.as_ref().unwrap().subpaths[0].anchors[1].id;
    select(&mut s, vec![Ref::Anchor(o.id, mid)]);
    let original = s.document().clone();
    let selected = s.selection().clone();
    s.apply_partition(PartitionAction::RipNodes).unwrap();
    let split = s.document().source().to_owned();
    assert_eq!(s.selection().selected.len(), 1);
    let Ref::Anchor(_, new) = *s.selection().selected.first().unwrap() else {
        panic!()
    };
    assert_ne!(new, mid);
    let mut settings = EditSettings {
        proportional: true,
        ..Default::default()
    };
    s.preview_edit(Motion::Move { x: 10., y: 5. }, &settings)
        .unwrap();
    let moved = s.document().source().to_owned();
    s.preview_edit(Motion::Move { x: 10., y: 5. }, &settings)
        .unwrap();
    assert_eq!(s.document().source(), moved);
    assert_eq!(
        s.document()
            .object(o.id)
            .unwrap()
            .path
            .as_ref()
            .unwrap()
            .anchor(mid),
        o.path.as_ref().unwrap().anchor(mid)
    );
    settings.anchor_move_constraint = AnchorMoveConstraint::LocalNormal;
    assert!(
        s.preview_edit(Motion::Move { x: 10., y: 5. }, &settings)
            .is_err()
    );
    assert!(s.confirm().is_err());
    s.cancel();
    assert_eq!(s.document(), &original);
    assert_eq!(s.selection(), &selected);
    s.apply_partition(PartitionAction::RipNodes).unwrap();
    assert_eq!(s.document().source(), split);
    s.preview_edit(Motion::Move { x: 0., y: 0. }, &EditSettings::default())
        .unwrap();
    assert!(s.confirm().unwrap());
    assert_eq!(s.history_len(), 1);
    s.undo();
    assert_eq!(s.document(), &original);
    s.redo();
    assert_eq!(s.document().source(), split);
}
#[test]
fn split_and_rip_focus_preserve_old_exclusions_and_hidden_physical_sides_in_preview() {
    for rip in [false, true] {
        for subpath_focus in [false, true] {
            let mut s = setup("<path d='M0 0C10 10 20 10 30 0C40 -10 50 -10 60 0L90 0'/>");
            let o = s.document().objects()[0].clone();
            let p = o.path.as_ref().unwrap();
            let a = p.subpaths[0].anchors[1].id;
            let c = p.subpaths[0].anchors[2].id;
            let oldout = Ref::Handle(o.id, a, Side::Outgoing);
            let allowed = [o.id].into_iter().collect();
            select(&mut s, vec![oldout]);
            s.apply_visibility(VisibilityCommand::HideSelected, &allowed)
                .unwrap();
            select(
                &mut s,
                vec![if subpath_focus {
                    Ref::Subpath(o.id, p.subpaths[0].id)
                } else {
                    Ref::Anchor(o.id, a)
                }],
            );
            s.apply_visibility(VisibilityCommand::ToggleFocus, &allowed)
                .unwrap();
            select(&mut s, vec![Ref::Anchor(o.id, a)]);
            s.apply_partition(if rip {
                PartitionAction::RipNodes
            } else {
                PartitionAction::SplitNodes
            })
            .unwrap();
            let q = s.document().object(o.id).unwrap().path.as_ref().unwrap();
            let fresh = q.subpaths[1].anchors[0].id;
            let moved = Ref::Handle(o.id, fresh, Side::Outgoing);
            assert!(!s.is_ref_visible(moved));
            assert!(s.visibility_exclusions().contains(&moved));
            assert_eq!(s.is_ref_visible(Ref::Anchor(o.id, c)), subpath_focus);
            if rip {
                s.cancel();
                assert!(!s.is_ref_visible(oldout));
                continue;
            }
            s.undo();
            assert!(!s.is_ref_visible(oldout));
            s.redo();
            assert!(!s.is_ref_visible(moved));
            assert_eq!(s.is_ref_visible(Ref::Anchor(o.id, c)), subpath_focus);
        }
    }
    // No handle remap exists on an all-Line path; focus still follows old leaves.
    let mut s = setup("<path d='M0 0L30 0L60 0'/>");
    let o = s.document().objects()[0].clone();
    let p = o.path.as_ref().unwrap();
    let b = p.subpaths[0].anchors[1].id;
    let c = p.subpaths[0].anchors[2].id;
    select(&mut s, vec![Ref::Subpath(o.id, p.subpaths[0].id)]);
    s.apply_visibility(
        VisibilityCommand::ToggleFocus,
        &[o.id].into_iter().collect(),
    )
    .unwrap();
    select(&mut s, vec![Ref::Anchor(o.id, b)]);
    s.apply_partition(PartitionAction::SplitNodes).unwrap();
    assert!(s.is_ref_visible(Ref::Anchor(o.id, c)));
    s.undo();
    s.redo();
    assert!(s.is_ref_visible(Ref::Anchor(o.id, c)));
}
#[test]
fn separate_multiple_disconnected_runs_and_closed_seam_preserves_all_old_edges_and_source_context()
{
    let mut s = setup(
        "<g transform='translate(20 40) scale(-1.2 .7)' fill='none' stroke='blue'><path id='one' k:note='keep' d='M0 0C10 -10 20 -10 30 0L60 0L90 0 M0 60L30 60L60 60L90 60Z'/><path d='M150 0L180 0L210 0L240 0 M150 60L180 60L210 60L240 60Z'/></g>",
    );
    let before = s.document().clone();
    let refs = before
        .objects()
        .iter()
        .flat_map(|o| {
            let p = o.path.as_ref().unwrap();
            vec![
                Ref::Segment(o.id, p.subpaths[0].segments[0].id),
                Ref::Segment(o.id, p.subpaths[0].segments[2].id),
                Ref::Segment(o.id, p.subpaths[1].segments[3].id),
            ]
        })
        .collect();
    select(&mut s, refs);
    let selection = s.selection().clone();
    assert!(
        s.apply_partition(PartitionAction::SeparateSelected)
            .unwrap()
    );
    assert_eq!(s.document().objects().len(), 4);
    assert_eq!(s.selection().edit_scope.len(), 4);
    edges_same(&before, s.document());
    let edges = s
        .document()
        .objects()
        .iter()
        .flat_map(|o| &o.path.as_ref().unwrap().subpaths)
        .map(|s| s.segments.len())
        .sum::<usize>();
    assert_eq!(edges, 14);
    assert!(s.document().source().contains("k:note='keep'"));
    let save = s.save_snapshot().unwrap();
    s.mark_saved(&save).unwrap();
    assert_eq!(
        SvgDocument::parse(save.source()).unwrap().objects(),
        s.document().objects()
    );
    s.undo();
    assert_eq!(s.document(), &before);
    assert_eq!(s.selection(), &selection);
    s.redo();
    assert_eq!(s.document().source(), save.source());
    assert!(!s.is_dirty());
}
#[test]
fn separate_attached_singleton_keeps_both_incident_edges_and_whole_path_is_noop() {
    let mut s = setup("<path d='M0 0C10 10 20 10 30 0C40 -10 50 -10 60 0'/>");
    let o = s.document().objects()[0].clone();
    let p = o.path.as_ref().unwrap();
    let a = p.subpaths[0].anchors[1].id;
    select(&mut s, vec![Ref::Anchor(o.id, a)]);
    let before = s.document().clone();
    s.apply_partition(PartitionAction::SeparateSelected)
        .unwrap();
    assert_eq!(s.document().objects().len(), 2);
    let source = s.document().object(o.id).unwrap().path.as_ref().unwrap();
    assert_eq!(source.subpaths[0].segments.len(), 2);
    assert_eq!(source.subpaths[0].anchors.len(), 3);
    assert!(source.anchor(a).is_none());
    let new = &s.document().objects()[1];
    assert_eq!(new.path.as_ref().unwrap().subpaths[0].anchors[0].id, a);
    assert!(new.path.as_ref().unwrap().subpaths[0].segments.is_empty());
    edges_same(&before, s.document());
    s.undo();
    select(&mut s, vec![Ref::Subpath(o.id, p.subpaths[0].id)]);
    let before = s.document().clone();
    let h = s.history_len();
    assert!(
        !s.apply_partition(PartitionAction::SeparateSelected)
            .unwrap()
    );
    assert_eq!(s.document(), &before);
    assert_eq!(s.history_len(), h);
}
#[test]
fn separate_shared_hidden_anchor_stays_hidden_on_both_twins_with_undo_redo() {
    let mut s = setup("<path d='M0 0C10 10 20 10 30 0C40 -10 50 -10 60 0'/>");
    let o = s.document().objects()[0].clone();
    let p = o.path.as_ref().unwrap();
    let a = p.subpaths[0].anchors[1].id;
    let allowed = [o.id].into_iter().collect();
    select(&mut s, vec![Ref::Anchor(o.id, a)]);
    s.apply_visibility(VisibilityCommand::HideSelected, &allowed)
        .unwrap();
    select(
        &mut s,
        vec![Ref::Segment(o.id, p.subpaths[0].segments[1].id)],
    );
    s.apply_partition(PartitionAction::SeparateSelected)
        .unwrap();
    let source = s.document().object(o.id).unwrap().path.as_ref().unwrap();
    let twin = source.subpaths[0].anchors[1].id;
    let output = s.document().objects()[1].id;
    assert_ne!(twin, a);
    assert!(!s.is_ref_visible(Ref::Anchor(o.id, twin)));
    assert!(!s.is_ref_visible(Ref::Anchor(output, a)));
    assert!(!s.is_ref_visible(Ref::Handle(o.id, twin, Side::Incoming)));
    assert!(!s.is_ref_visible(Ref::Handle(output, a, Side::Outgoing)));
    s.undo();
    assert!(!s.is_ref_visible(Ref::Anchor(o.id, a)));
    s.redo();
    assert!(!s.is_ref_visible(Ref::Anchor(o.id, twin)));
    assert!(!s.is_ref_visible(Ref::Anchor(output, a)));
}
#[test]
fn late_separate_failure_and_unsupported_rip_are_atomic_but_split_preserves_quadratic() {
    let mut s = setup(
        "<path id='a' d='M0 0L20 0L40 0'/><path id='b' d='M100 0L120 0L140 0'/><text><textPath href='#b'>reference</textPath></text>",
    );
    let before = s.document().clone();
    let refs = before
        .objects()
        .iter()
        .map(|o| Ref::Segment(o.id, o.path.as_ref().unwrap().subpaths[0].segments[0].id))
        .collect();
    select(&mut s, refs);
    let selection = s.selection().clone();
    assert!(
        s.apply_partition(PartitionAction::SeparateSelected)
            .is_err()
    );
    assert_eq!(s.document(), &before);
    assert_eq!(s.selection(), &selection);
    assert_eq!(s.history_len(), 0);
    assert!(!s.operation_active());
    assert!(s.apply_partition(PartitionAction::SplitNodes).is_err());
    let mut s = setup("<path d='M0 0L20 0Q30 20 40 0'/>");
    let o = s.document().objects()[0].clone();
    let a = o.path.as_ref().unwrap().subpaths[0].anchors[1].id;
    let before = s.document().clone();
    select(&mut s, vec![Ref::Anchor(o.id, a)]);
    assert!(s.apply_partition(PartitionAction::RipNodes).is_err());
    assert_eq!(s.document(), &before);
    s.apply_partition(PartitionAction::SplitNodes).unwrap();
    edges_same(&before, s.document());
    s.undo();
    assert_eq!(s.document(), &before);
}
