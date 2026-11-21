use bezziator_core::*;
use bezziator_session::{editing::*, *};
use bezziator_svg::*;
use std::collections::BTreeSet;
fn setup(edit: bool) -> Session {
    let mut s=Session::new(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' xmlns:k='urn:keep' width='300' height='200'><g transform='translate(40 50) scale(-2 .5)' stroke='red' fill='none'><path id='a' k:note='unchanged' d='M0 0C10 -10 20 10 30 0C40 -10 50 10 60 0 M0 50L30 50'/><path d='M100 0C110 -10 120 10 130 0'/></g><metadata><k:payload>opaque</k:payload></metadata></svg>")).unwrap());
    s.set_edit_mode(edit).unwrap();
    if edit {
        s.set_selection(Selection {
            edit_scope: s.document().objects().iter().map(|o| o.id).collect(),
            ..Default::default()
        })
        .unwrap()
    }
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
fn refs(s: &Session) -> Vec<Ref> {
    s.document()
        .objects()
        .iter()
        .flat_map(|o| {
            o.path.as_ref().unwrap().subpaths.iter().flat_map(|sub| {
                let mut v = vec![Ref::Anchor(o.id, sub.anchors[0].id)];
                if sub.anchors.len() > 1 {
                    v.push(Ref::Anchor(o.id, sub.anchors.last().unwrap().id))
                }
                v
            })
        })
        .collect()
}
#[test]
fn object_duplicates_keep_context_cancel_ids_zero_commit_and_checkpoint() {
    let mut s = setup(false);
    let originals = s.document().objects().to_vec();
    select(
        &mut s,
        originals.iter().map(|o| Ref::Object(o.id)).collect(),
    );
    let before = s.document().clone();
    let selection = s.selection().clone();
    s.begin_duplicate().unwrap();
    assert_eq!(s.document().objects().len(), 4);
    let copied = s.selection().clone();
    s.preview_edit(Motion::Move { x: 8., y: -3. }, &EditSettings::default())
        .unwrap();
    s.cancel();
    assert_eq!(s.document(), &before);
    assert_eq!(s.selection(), &selection);
    s.begin_duplicate().unwrap();
    assert_eq!(s.selection(), &copied);
    s.preview_transform(Transform::Move { x: 0., y: 0. })
        .unwrap();
    assert!(s.confirm().unwrap());
    assert_eq!(s.history_len(), 1);
    for o in originals {
        let actual = s.document().object(o.id).unwrap();
        assert_eq!(actual.path, o.path);
        assert_eq!(actual.local_to_document, o.local_to_document)
    }
    let ticket = s.save_snapshot().unwrap();
    s.mark_saved(&ticket).unwrap();
    let reopened = SvgDocument::parse(ticket.source()).unwrap();
    assert_eq!(reopened.objects().len(), 4);
    assert!(ticket.source().contains("k:payload>opaque"));
    s.undo();
    assert_eq!(s.document(), &before);
    assert!(s.is_dirty());
    s.redo();
    assert_eq!(s.document().source(), ticket.source());
    assert!(!s.is_dirty());
}
#[test]
fn edit_pieces_across_objects_duplicate_all_once_and_move_only_new_geometry() {
    let mut s = setup(true);
    let a = s.document().objects()[0].clone();
    let b = s.document().objects()[1].clone();
    let p = a.path.as_ref().unwrap();
    let q = b.path.as_ref().unwrap();
    select(
        &mut s,
        vec![
            Ref::Segment(a.id, p.subpaths[0].segments[0].id),
            Ref::Anchor(a.id, p.subpaths[1].anchors[1].id),
            Ref::Subpath(b.id, q.subpaths[0].id),
        ],
    );
    let before = s.document().clone();
    s.begin_duplicate().unwrap();
    assert_eq!(s.selection().selected.len(), 5);
    assert_eq!(s.selection().edit_scope.len(), 4);
    let ids = s.selection().selected.clone();
    let points = ids
        .iter()
        .map(|r| {
            let Ref::Anchor(id, a) = r else { panic!() };
            let o = s.document().object(*id).unwrap();
            (
                *r,
                o.local_to_document
                    .point(o.path.as_ref().unwrap().anchor(*a).unwrap().point)
                    .unwrap(),
            )
        })
        .collect::<Vec<_>>();
    s.preview_transform(Transform::Move { x: 11., y: -7. })
        .unwrap();
    for (r, p) in points {
        let Ref::Anchor(id, a) = r else { panic!() };
        let o = s.document().object(id).unwrap();
        let q = o
            .local_to_document
            .point(o.path.as_ref().unwrap().anchor(a).unwrap().point)
            .unwrap();
        assert!((q.x - p.x - 11.).abs() < 1e-10 && (q.y - p.y + 7.).abs() < 1e-10)
    }
    for o in before.objects() {
        assert_eq!(s.document().object(o.id).unwrap().path, o.path)
    }
    s.confirm().unwrap();
    assert_eq!(s.history_len(), 1);
    s.undo();
    assert_eq!(s.document(), &before);
    s.redo();
    assert_eq!(s.selection().selected, ids);
}
#[test]
fn all_compound_endpoints_vector_lines_transforms_and_one_history() {
    let mut s = setup(true);
    let endpoints = refs(&s);
    select(&mut s, endpoints);
    let before = s.document().clone();
    let selection = s.selection().clone();
    s.begin_extrude_selected().unwrap();
    assert_eq!(s.selection().selected.len(), 6);
    assert_eq!(s.history_len(), 0);
    let positions = s
        .selection()
        .selected
        .iter()
        .map(|r| {
            let Ref::Anchor(id, a) = r else { panic!() };
            let o = s.document().object(*id).unwrap();
            (
                *r,
                o.local_to_document
                    .point(o.path.as_ref().unwrap().anchor(*a).unwrap().point)
                    .unwrap(),
            )
        })
        .collect::<Vec<_>>();
    s.preview_edit(Motion::Move { x: 10., y: -4. }, &EditSettings::default())
        .unwrap();
    for (r, p) in positions {
        let Ref::Anchor(id, a) = r else { panic!() };
        let o = s.document().object(id).unwrap();
        let p2 = o
            .local_to_document
            .point(o.path.as_ref().unwrap().anchor(a).unwrap().point)
            .unwrap();
        assert!((p2.x - p.x - 10.).abs() < 1e-10 && (p2.y - p.y + 4.).abs() < 1e-10);
    }
    for old in before.objects() {
        let actual = s.document().object(old.id).unwrap().path.as_ref().unwrap();
        for sub in &old.path.as_ref().unwrap().subpaths {
            for a in &sub.anchors {
                assert_eq!(actual.anchor(a.id).unwrap().point, a.point);
            }
            for edge in &sub.segments {
                assert_eq!(actual.segment(edge.id).unwrap(), edge);
            }
        }
    }
    s.confirm().unwrap();
    let ticket = s.save_snapshot().unwrap();
    s.mark_saved(&ticket).unwrap();
    let loaded = SvgDocument::parse(ticket.source()).unwrap();
    for o in s.document().objects() {
        assert_eq!(loaded.object(o.id).unwrap().path, o.path)
    }
    assert_eq!(s.history_len(), 1);
    s.undo();
    assert_eq!(s.document(), &before);
    assert_eq!(s.selection(), &selection);
    s.redo();
    assert!(!s.is_dirty());
}
#[test]
fn zero_extrusion_then_duplicate_zero_edge_keeps_authoritative_absent_host() {
    let mut s = setup(true);
    let o = &s.document().objects()[1];
    let sub = &o.path.as_ref().unwrap().subpaths[0];
    let id = o.id;
    let sid = sub.id;
    let end = sub.anchors.last().unwrap().id;
    select(&mut s, vec![Ref::Anchor(id, end)]);
    s.begin_extrude_selected().unwrap();
    s.preview_transform(Transform::Move { x: 0., y: 0. })
        .unwrap();
    s.confirm().unwrap();
    assert!(s.document().object(id).unwrap().nodetypes.codes.is_none());
    select(&mut s, vec![Ref::Subpath(id, sid)]);
    s.begin_duplicate().unwrap();
    s.preview_transform(Transform::Move { x: 5., y: 7. })
        .unwrap();
    s.confirm().unwrap();
    assert_eq!(s.history_len(), 2);
    let copy = s.selection().active.unwrap().object();
    assert!(s.document().object(copy).unwrap().has_authoritative_state());
    assert!(s.document().object(copy).unwrap().nodetypes.codes.is_none());
}
#[test]
fn singleton_once_and_errors_atomic_preserve_pending_redo() {
    let mut s = Session::new(
        SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path d='M10 20'/></svg>")).unwrap(),
    );
    s.set_edit_mode(true).unwrap();
    let o = &s.document().objects()[0];
    let id = o.id;
    let a = o.path.as_ref().unwrap().subpaths[0].anchors[0].id;
    s.set_selection(Selection {
        selected: BTreeSet::from([Ref::Anchor(id, a)]),
        active: Some(Ref::Anchor(id, a)),
        edit_scope: BTreeSet::from([id]),
    })
    .unwrap();
    let base = s.document().clone();
    s.begin_extrude_selected().unwrap();
    assert_eq!(
        s.document()
            .object(id)
            .unwrap()
            .path
            .as_ref()
            .unwrap()
            .subpaths[0]
            .anchors
            .len(),
        2
    );
    s.confirm().unwrap();
    s.undo();
    s.begin_extrude_selected().unwrap();
    s.preview_transform(Transform::Move { x: 2., y: 3. })
        .unwrap();
    s.cancel();
    assert_eq!(s.document(), &base);
    assert!(s.can_redo());
    s.redo();
    assert_eq!(s.history_len(), 1);
    s.begin_duplicate().unwrap();
    let copy = s.selection().active.unwrap().object();
    s.preview_transform(Transform::Move { x: 7., y: 9. })
        .unwrap();
    assert_eq!(
        s.document()
            .object(copy)
            .unwrap()
            .path
            .as_ref()
            .unwrap()
            .subpaths[0]
            .anchors
            .len(),
        1
    );
    s.confirm().unwrap();
    assert_eq!(s.history_len(), 2);
    let mut s = setup(true);
    let o = &s.document().objects()[0];
    let p = o.path.as_ref().unwrap();
    let id = o.id;
    let interior = p.subpaths[0].anchors[1].id;
    let first = p.subpaths[0].anchors[0].id;
    let source = s.document().clone();
    select(
        &mut s,
        vec![Ref::Anchor(id, first), Ref::Anchor(id, interior)],
    );
    assert!(s.begin_extrude_selected().is_err());
    assert_eq!(s.document(), &source);
    assert!(!s.operation_active());
    select(&mut s, vec![Ref::Handle(id, first, Side::Outgoing)]);
    assert!(s.begin_duplicate().is_err());
    select(
        &mut s,
        vec![
            Ref::Anchor(id, first),
            Ref::Handle(id, interior, Side::Outgoing),
        ],
    );
    assert!(s.begin_duplicate().is_err());
    assert_eq!(s.document(), &source);
    assert!(!s.operation_active());
}
#[test]
fn late_identity_payload_failure_never_publishes_first_copy() {
    let mut s=Session::new(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path d='M0 0L10 0'/><path d='M20 0L30 0'><metadata id='payload'>keep</metadata></path></svg>")).unwrap());
    let rs = s
        .document()
        .objects()
        .iter()
        .map(|o| Ref::Object(o.id))
        .collect();
    select(&mut s, rs);
    let source = s.document().clone();
    let selection = s.selection().clone();
    assert!(s.begin_duplicate().is_err());
    assert_eq!(s.document(), &source);
    assert_eq!(s.selection(), &selection);
    assert_eq!(s.history_len(), 0);
    assert!(!s.operation_active());
}
#[test]
fn endpoint_extrusion_accepts_covered_actual_handles_from_all_selection() {
    let mut s=Session::new(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path d='M0 0C10 -5 20 5 30 0 M0 20L30 20'/><path d='M60 0L90 0 M60 20C70 15 80 25 90 20'/></svg>")).unwrap());
    s.set_edit_mode(true).unwrap();
    let scope = s.document().objects().iter().map(|o| o.id).collect();
    let mut all = vec![];
    for o in s.document().objects() {
        let p = o.path.as_ref().unwrap();
        for sub in &p.subpaths {
            for a in &sub.anchors {
                all.push(Ref::Anchor(o.id, a.id));
                for side in [Side::Incoming, Side::Outgoing] {
                    if handles::handle(p, a.id, side).is_some() {
                        all.push(Ref::Handle(o.id, a.id, side));
                    }
                }
            }
        }
    }
    assert_eq!(all.len(), 12);
    s.set_selection(Selection {
        selected: all.into_iter().collect(),
        active: None,
        edit_scope: scope,
    })
    .unwrap();
    let original = s.document().clone();
    let selected = s.selection().clone();
    s.begin_extrude_selected().unwrap();
    assert_eq!(s.selection().selected.len(), 8);
    assert!(
        s.selection()
            .selected
            .iter()
            .all(|r| matches!(r, Ref::Anchor(..)))
    );
    s.confirm().unwrap();
    assert_eq!(s.history_len(), 1);
    s.undo();
    assert_eq!(s.document(), &original);
    assert_eq!(s.selection(), &selected);
    let a = &s.document().objects()[0];
    let b = &s.document().objects()[1];
    let handle = Ref::Handle(
        a.id,
        a.path.as_ref().unwrap().subpaths[0].anchors[0].id,
        Side::Outgoing,
    );
    let node = Ref::Anchor(b.id, b.path.as_ref().unwrap().subpaths[0].anchors[0].id);
    select(&mut s, vec![node, handle]);
    assert!(s.begin_extrude_selected().is_err());
    assert_eq!(s.document(), &original);
    assert!(!s.operation_active());
    assert!(s.can_redo());
}
