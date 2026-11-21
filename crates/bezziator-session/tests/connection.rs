use bezziator_core::*;
use bezziator_session::*;
use bezziator_svg::*;
fn session(body: &str) -> Session {
    let mut s=Session::new(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' xmlns:k='urn:keep' width='500' height='300'>{body}<metadata><k:opaque>preserved</k:opaque></metadata></svg>")).unwrap());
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
fn select(s: &mut Session, refs: Vec<Ref>, active: Option<Ref>) {
    s.set_selection(Selection {
        selected: refs.into_iter().collect(),
        active,
        edit_scope: s.selection().edit_scope.clone(),
    })
    .unwrap()
}
fn close(a: Point<Document>, b: Point<Document>) {
    assert!(
        (a.x - b.x).abs().max((a.y - b.y).abs()) < 1e-9,
        "{a:?} != {b:?}"
    )
}
#[test]
fn transformed_compound_join_preserves_document_points_controls_other_subpaths_and_checkpoint() {
    let mut s = session(
        "<g fill='none' stroke='blue'><path id='a' data-keep='yes' transform='translate(20 10) scale(1.2 .9)' d='M0 0C10 -20 20 -20 30 0 M0 70L20 70L20 90Z'/><path id='b' data-keep='yes' transform='translate(250 30) scale(.9 1.1)' d='M0 0C10 20 20 20 30 0 M0 70L20 70L20 90Z'/></g>",
    );
    let a = s.document().objects()[0].clone();
    let b = s.document().objects()[1].clone();
    let ap = a.path.as_ref().unwrap();
    let bp = b.path.as_ref().unwrap();
    let aa = ap.subpaths[0].anchors[0].id;
    let ba = bp.subpaths[0].anchors[0].id;
    select(
        &mut s,
        vec![
            Ref::Anchor(a.id, aa),
            Ref::Handle(a.id, aa, Side::Outgoing),
            Ref::Anchor(b.id, ba),
        ],
        Some(Ref::Anchor(a.id, aa)),
    );
    let before = s.document().clone();
    let before_selection = s.selection().clone();
    assert!(
        s.apply_connection(ConnectionAction::ConnectEndpoints, 0.)
            .unwrap()
    );
    assert_eq!(s.history_len(), 1);
    let merged = s.document().object(a.id).unwrap();
    let p = merged.path.as_ref().unwrap();
    assert_eq!(p.subpaths[0].anchors.len(), 4);
    assert_eq!(p.subpaths[0].segments.len(), 3);
    assert_eq!(p.subpaths[1], ap.subpaths[1]);
    assert_eq!(
        s.document()
            .object(b.id)
            .unwrap()
            .path
            .as_ref()
            .unwrap()
            .subpaths,
        vec![bp.subpaths[1].clone()]
    );
    for old in [&a, &b] {
        let sub = &old.path.as_ref().unwrap().subpaths[0];
        for anchor in &sub.anchors {
            close(
                old.local_to_document.point(anchor.point).unwrap(),
                merged
                    .local_to_document
                    .point(p.anchor(anchor.id).unwrap().point)
                    .unwrap(),
            );
            for side in [Side::Incoming, Side::Outgoing] {
                if let Some(point) = handles::handle(old.path.as_ref().unwrap(), anchor.id, side) {
                    let side = if old.id == a.id {
                        if side == Side::Incoming {
                            Side::Outgoing
                        } else {
                            Side::Incoming
                        }
                    } else {
                        side
                    };
                    close(
                        old.local_to_document.point(point).unwrap(),
                        merged
                            .local_to_document
                            .point(handles::handle(p, anchor.id, side).unwrap())
                            .unwrap(),
                    );
                }
            }
        }
    }
    assert!(matches!(s.selection().active,Some(Ref::Segment(id,_))if id==a.id));
    assert!(s.document().source().contains("data-keep='yes'"));
    assert!(
        s.document()
            .source()
            .contains("<k:opaque>preserved</k:opaque>")
    );
    let save = s.save_snapshot().unwrap();
    s.mark_saved(&save).unwrap();
    let reopened = SvgDocument::parse(save.source()).unwrap();
    assert_eq!(reopened.objects(), s.document().objects());
    s.undo();
    assert_eq!(s.document(), &before);
    assert_eq!(s.selection(), &before_selection);
    assert!(s.is_dirty());
    s.redo();
    assert_eq!(s.document().source(), save.source());
    assert!(!s.is_dirty());
}
#[test]
fn same_object_subpath_join_and_self_close_use_all_edges_no_weld() {
    let mut s = session("<path d='M0 0L10 0 M40 0L50 0 M80 0L90 0'/>");
    let o = s.document().objects()[0].clone();
    let p = o.path.as_ref().unwrap();
    select(
        &mut s,
        vec![
            Ref::Anchor(o.id, p.subpaths[0].anchors[1].id),
            Ref::Anchor(o.id, p.subpaths[1].anchors[0].id),
        ],
        None,
    );
    s.apply_connection(ConnectionAction::ConnectEndpoints, 0.)
        .unwrap();
    let q = s.document().object(o.id).unwrap().path.as_ref().unwrap();
    assert_eq!(q.subpaths.len(), 2);
    assert_eq!(q.subpaths[0].anchors.len(), 4);
    assert_eq!(q.subpaths[0].segments.len(), 3);
    assert_eq!(q.subpaths[1], p.subpaths[2]);
    let first = q.subpaths[0].anchors[0].id;
    let last = q.subpaths[0].anchors[3].id;
    select(
        &mut s,
        vec![Ref::Anchor(o.id, first), Ref::Anchor(o.id, last)],
        None,
    );
    s.apply_connection(ConnectionAction::ConnectEndpoints, 0.)
        .unwrap();
    let q = s.document().object(o.id).unwrap().path.as_ref().unwrap();
    assert!(q.subpaths[0].closed);
    assert_eq!(q.subpaths[0].anchors.len(), 4);
    assert_eq!(q.subpaths[0].segments.len(), 4);
}
#[test]
fn recipient_selected_active_and_ambiguous_endpoint_requests_are_atomic() {
    let mut s = session(
        "<path id='a' d='M0 0L10 0'/><path id='b' d='M40 0L50 0'/><path id='c' d='M80 0L90 0'/>",
    );
    let objects = s.document().objects().to_vec();
    let refs = objects
        .iter()
        .map(|o| Ref::Anchor(o.id, o.path.as_ref().unwrap().subpaths[0].anchors[0].id))
        .collect::<Vec<_>>();
    select(&mut s, refs.clone(), Some(refs[2]));
    let before = s.document().clone();
    assert!(
        s.apply_connection(ConnectionAction::ConnectEndpoints, 0.)
            .is_err()
    );
    assert_eq!(s.document(), &before);
    select(&mut s, refs[..2].to_vec(), Some(refs[1]));
    s.apply_connection(ConnectionAction::ConnectEndpoints, 0.)
        .unwrap();
    assert!(s.document().object(objects[0].id).is_err());
    assert!(s.document().object(objects[1].id).is_ok());
    assert_eq!(s.document().objects().len(), 2);
}
#[test]
fn mean_merges_nonadjacent_nodes_all_objects_and_subpaths_with_active_last_survivor() {
    let mut s = session(
        "<path transform='translate(100 20) scale(-2 .5)' d='M0 0C5 10 15 10 20 0C25 -10 35 -10 40 0C45 10 55 10 60 0 M0 60L20 60L40 60L60 60Z'/><path d='M200 0L220 0L240 0L260 0 M200 60L220 60L240 60L260 60'/>",
    );
    let old = s.document().objects().to_vec();
    let mut refs = vec![];
    for o in &old {
        for sub in &o.path.as_ref().unwrap().subpaths {
            refs.extend([
                Ref::Anchor(o.id, sub.anchors[0].id),
                Ref::Anchor(o.id, sub.anchors[2].id),
            ]);
        }
    }
    let active = refs[1];
    select(&mut s, refs, Some(active));
    let before = s.document().clone();
    s.apply_connection(ConnectionAction::MeanMerge, 0.).unwrap();
    assert_eq!(s.selection().selected.len(), 4);
    assert_eq!(s.selection().active, Some(active));
    assert_eq!(s.history_len(), 1);
    for o in &old {
        let q = s.document().object(o.id).unwrap().path.as_ref().unwrap();
        for (sub, result) in o.path.as_ref().unwrap().subpaths.iter().zip(&q.subpaths) {
            assert_eq!(result.anchors.len(), 3);
            let expected = Point::new(
                (sub.anchors[0].point.x + sub.anchors[2].point.x) / 2.,
                (sub.anchors[0].point.y + sub.anchors[2].point.y) / 2.,
            )
            .unwrap();
            assert_eq!(result.anchors[0].point, expected);
            assert_eq!(result.anchors[0].incoming, HandleMode::Free);
            assert_eq!(result.anchors[0].outgoing, HandleMode::Free);
            assert_eq!(result.closed, sub.closed);
            assert_eq!(result.anchors[1], sub.anchors[1]);
            assert_eq!(result.anchors[2], sub.anchors[3]);
        }
    }
    let saved = s.save_snapshot().unwrap();
    s.mark_saved(&saved).unwrap();
    s.undo();
    assert_eq!(s.document(), &before);
    s.redo();
    assert_eq!(s.document().source(), saved.source());
    assert!(!s.is_dirty());
    assert!(!s.apply_connection(ConnectionAction::MeanMerge, 0.).is_ok());
}
#[test]
fn all_nodes_mean_yields_singleton_and_dissolve_uses_existing_refit_engine() {
    let mut s = session("<path d='M0 0L10 0L20 0Z'/>");
    let o = s.document().objects()[0].clone();
    let p = o.path.as_ref().unwrap();
    select(
        &mut s,
        p.subpaths[0]
            .anchors
            .iter()
            .map(|a| Ref::Anchor(o.id, a.id))
            .collect(),
        None,
    );
    s.apply_connection(ConnectionAction::MeanMerge, 0.).unwrap();
    let q = s.document().object(o.id).unwrap().path.as_ref().unwrap();
    assert_eq!(q.subpaths[0].anchors.len(), 1);
    assert_eq!(q.subpaths[0].anchors[0].point, Point::new(10., 0.).unwrap());
    assert!(!q.subpaths[0].closed);
    assert!(q.subpaths[0].segments.is_empty());
    let mut s = session("<path d='M0 0L10 0L20 0'/>");
    let o = s.document().objects()[0].clone();
    let a = o.path.as_ref().unwrap().subpaths[0].anchors[1].id;
    select(&mut s, vec![Ref::Anchor(o.id, a)], None);
    s.apply_connection(ConnectionAction::DissolveNodes, 0.)
        .unwrap();
    assert_eq!(
        s.document()
            .object(o.id)
            .unwrap()
            .path
            .as_ref()
            .unwrap()
            .subpaths[0]
            .anchors
            .len(),
        2
    );
}
#[test]
fn join_hidden_physical_handles_and_focus_survive_relocation_and_undo_redo() {
    let mut s = session("<path d='M0 0C10 10 20 10 30 0'/><path d='M70 0C80 10 90 10 100 0'/>");
    let a = s.document().objects()[0].clone();
    let b = s.document().objects()[1].clone();
    let aa = a.path.as_ref().unwrap().subpaths[0].anchors[0].id;
    let ba = b.path.as_ref().unwrap().subpaths[0].anchors[0].id;
    let hidden = Ref::Handle(b.id, ba, Side::Outgoing);
    let allowed = [a.id, b.id].into_iter().collect();
    select(&mut s, vec![hidden], Some(hidden));
    s.apply_visibility(VisibilityCommand::HideSelected, &allowed)
        .unwrap();
    select(
        &mut s,
        vec![
            Ref::Subpath(a.id, a.path.as_ref().unwrap().subpaths[0].id),
            Ref::Subpath(b.id, b.path.as_ref().unwrap().subpaths[0].id),
        ],
        None,
    );
    s.apply_visibility(VisibilityCommand::ToggleFocus, &allowed)
        .unwrap();
    select(
        &mut s,
        vec![Ref::Anchor(a.id, aa), Ref::Anchor(b.id, ba)],
        Some(Ref::Anchor(a.id, aa)),
    );
    s.apply_connection(ConnectionAction::ConnectEndpoints, 0.)
        .unwrap();
    let relocated = Ref::Handle(a.id, ba, Side::Outgoing);
    assert!(!s.is_ref_visible(relocated));
    assert!(s.focus_refs().is_some());
    s.undo();
    assert!(!s.is_ref_visible(hidden));
    assert!(s.focus_refs().is_some());
    s.redo();
    assert!(!s.is_ref_visible(relocated));
    assert!(s.focus_refs().is_some());
}
#[test]
fn nonuniform_donor_automatic_controls_are_frozen_without_moving_used_geometry() {
    let mut s = session(
        "<path transform='translate(20 10) scale(1.2 .9)' d='M0 0C10 -10 20 -10 30 0'/><path transform='translate(200 30) scale(.9 1.1)' d='M0 0C10 20 20 20 30 0C40 -10 50 10 60 10'/>",
    );
    let a = s.document().objects()[0].clone();
    let b = s.document().objects()[1].clone();
    let mid = b.path.as_ref().unwrap().subpaths[0].anchors[1].id;
    select(
        &mut s,
        vec![Ref::Anchor(b.id, mid)],
        Some(Ref::Anchor(b.id, mid)),
    );
    s.set_handle_mode(HandleMode::Automatic, false).unwrap();
    let b = s.document().object(b.id).unwrap().clone();
    let before = s.document().clone();
    let aa = a.path.as_ref().unwrap().subpaths[0]
        .anchors
        .last()
        .unwrap()
        .id;
    let ba = b.path.as_ref().unwrap().subpaths[0].anchors[0].id;
    select(
        &mut s,
        vec![Ref::Anchor(a.id, aa), Ref::Anchor(b.id, ba)],
        Some(Ref::Anchor(a.id, aa)),
    );
    s.apply_connection(ConnectionAction::ConnectEndpoints, 0.)
        .unwrap();
    let merged = s.document().object(a.id).unwrap();
    let q = merged.path.as_ref().unwrap();
    assert_eq!(q.anchor(mid).unwrap().incoming, HandleMode::Aligned);
    assert_eq!(q.anchor(mid).unwrap().outgoing, HandleMode::Aligned);
    for side in [Side::Incoming, Side::Outgoing] {
        close(
            b.local_to_document
                .point(handles::handle(b.path.as_ref().unwrap(), mid, side).unwrap())
                .unwrap(),
            merged
                .local_to_document
                .point(handles::handle(q, mid, side).unwrap())
                .unwrap(),
        );
    }
    s.undo();
    assert_eq!(s.document(), &before);
}
