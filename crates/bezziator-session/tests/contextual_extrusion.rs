use bezziator_core::*;
use bezziator_session::{Session, editing::*};
use bezziator_svg::*;

fn session(source: &str, edit: bool) -> Session {
    let mut s = Session::new(SvgDocument::parse(source.to_owned()).unwrap());
    s.set_edit_mode(edit).unwrap();
    if edit {
        s.set_selection(Selection {
            edit_scope: s.document().objects().iter().map(|o| o.id).collect(),
            ..Default::default()
        })
        .unwrap();
    }
    s
}
fn select(s: &mut Session, refs: Vec<Ref>) {
    s.set_selection(Selection {
        active: refs.last().copied(),
        selected: refs.into_iter().collect(),
        edit_scope: s.selection().edit_scope.clone(),
    })
    .unwrap();
}
fn moving_points(s: &Session) -> Vec<(Ref, Point<Document>)> {
    s.selection()
        .selected
        .iter()
        .map(|r| {
            let Ref::Anchor(id, a) = *r else {
                panic!("moving target must be an anchor")
            };
            let o = s.document().object(id).unwrap();
            (
                *r,
                o.local_to_document
                    .point(o.path.as_ref().unwrap().anchor(a).unwrap().point)
                    .unwrap(),
            )
        })
        .collect()
}
fn assert_moved(s: &Session, points: &[(Ref, Point<Document>)], x: f64, y: f64) {
    for (r, p) in points {
        let Ref::Anchor(id, a) = *r else { panic!() };
        let o = s.document().object(id).unwrap();
        let q = o
            .local_to_document
            .point(o.path.as_ref().unwrap().anchor(a).unwrap().point)
            .unwrap();
        assert!((q.x - p.x - x).abs() < 1e-10);
        assert!((q.y - p.y - y).abs() < 1e-10);
    }
}
fn original_curves_stay(original: &SvgDocument, after: &SvgDocument) {
    for o in original.objects() {
        let p = o.path.as_ref().unwrap();
        let q = after.object(o.id).unwrap().path.as_ref().unwrap();
        for sub in &p.subpaths {
            for a in &sub.anchors {
                assert_eq!(q.anchor(a.id).unwrap().point, a.point);
            }
            for edge in &sub.segments {
                assert_eq!(q.segment(edge.id), Some(edge));
            }
        }
    }
}
#[test]
fn closed_edge_extrudes_a_strip_and_cancel_restores_all_targets_and_allocator() {
    let mut s = session(
        &format!(
            "<svg xmlns='{SVG_NS}'><g transform='translate(50 30) scale(-2 .5)'><path d='M0 0L20 0L20 20L0 20Z'/></g></svg>"
        ),
        true,
    );
    let o = &s.document().objects()[0];
    let id = o.id;
    let edge = o.path.as_ref().unwrap().subpaths[0].segments[0].id;
    select(&mut s, vec![Ref::Segment(id, edge)]);
    let original = s.document().clone();
    let selection = s.selection().clone();
    s.check_extrude_context().unwrap();
    s.begin_extrude_context().unwrap();
    assert!(s.construction_move_active());
    assert_eq!(s.document().objects().len(), 2);
    assert_eq!(s.selection().selected.len(), 2);
    let seed = s.document().clone();
    let moving = s.selection().clone();
    let points = moving_points(&s);
    s.preview_edit(
        Motion::Move { x: 12., y: -9. },
        &EditSettings {
            proportional: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_moved(&s, &points, 12., -9.);
    original_curves_stay(&original, s.document());
    s.cancel();
    assert_eq!(s.document(), &original);
    assert_eq!(s.selection(), &selection);
    assert!(!s.is_dirty());
    s.begin_extrude_context().unwrap();
    assert_eq!(s.document(), &seed);
    assert_eq!(s.selection(), &moving);
    s.preview_edit(Motion::Move { x: 12., y: -9. }, &EditSettings::default())
        .unwrap();
    s.confirm().unwrap();
    assert_eq!(s.history_len(), 1);
    s.undo();
    assert_eq!(s.document(), &original);
    assert_eq!(s.selection(), &selection);
}
#[test]
fn whole_object_paths_cover_every_contour_and_preserve_object_mode_on_commit_cancel_undo() {
    let mut s = session(
        &format!(
            "<svg xmlns='{SVG_NS}' xmlns:k='urn:keep'><g transform='scale(-2 .5)' fill-rule='evenodd'><path k:note='retained' d='M0 0L20 0L20 20L0 20Z M5 5L5 10L10 10Z'/><path d='M40 0L50 0L60 10'/></g><metadata><k:data>keep</k:data></metadata></svg>"
        ),
        false,
    );
    let refs = s
        .document()
        .objects()
        .iter()
        .map(|o| Ref::Object(o.id))
        .collect();
    select(&mut s, refs);
    let original = s.document().clone();
    let selection = s.selection().clone();
    s.begin_extrude_context().unwrap();
    assert_eq!(s.document().objects().len(), 4);
    assert_eq!(s.selection().selected.len(), 10);
    let created = s.document().clone();
    let moving = s.selection().clone();
    let points = moving_points(&s);
    s.preview_edit(Motion::Move { x: 7., y: 11. }, &EditSettings::default())
        .unwrap();
    assert_moved(&s, &points, 7., 11.);
    original_curves_stay(&original, s.document());
    s.cancel();
    assert!(!s.edit_mode());
    assert_eq!(s.document(), &original);
    assert_eq!(s.selection(), &selection);
    s.begin_extrude_context().unwrap();
    assert_eq!(s.document(), &created);
    assert_eq!(s.selection(), &moving);
    s.preview_edit(Motion::Move { x: 7., y: 11. }, &EditSettings::default())
        .unwrap();
    s.confirm().unwrap();
    assert!(!s.edit_mode());
    assert_eq!(s.selection().selected.len(), 2);
    assert!(
        s.selection()
            .selected
            .iter()
            .all(|r| matches!(r, Ref::Object(_)))
    );
    assert_eq!(s.selection().edit_scope, selection.edit_scope);
    assert_eq!(s.history_len(), 1);
    let saved = s.save_snapshot().unwrap();
    let reopened = SvgDocument::parse(saved.source()).unwrap();
    for o in s.document().objects() {
        assert_eq!(reopened.object(o.id).unwrap().path, o.path);
    }
    assert!(saved.source().contains("k:note='retained'"));
    assert!(saved.source().contains("<k:data>keep</k:data>"));
    s.undo();
    assert!(!s.edit_mode());
    assert_eq!(s.document(), &original);
    assert_eq!(s.selection(), &selection);
    s.redo();
    assert!(!s.edit_mode());
    assert_eq!(s.selection().selected.len(), 2);
}
#[test]
fn mixed_runs_endpoint_handle_owner_and_isolated_node_all_extrude_atomically_once() {
    let mut s = session(
        &format!(
            "<svg xmlns='{SVG_NS}'><path d='M0 0L20 0L20 20L0 20Z'/><path d='M40 0C45 -5 55 -5 60 0'/><path d='M80 0L90 0L100 0'/></svg>"
        ),
        true,
    );
    let objects = s.document().objects().to_vec();
    let a = objects[0].path.as_ref().unwrap();
    let b = objects[1].path.as_ref().unwrap();
    let c = objects[2].path.as_ref().unwrap();
    let active = Ref::Handle(objects[1].id, b.subpaths[0].anchors[0].id, Side::Outgoing);
    select(
        &mut s,
        vec![
            Ref::Segment(objects[0].id, a.subpaths[0].segments[0].id),
            Ref::Anchor(objects[0].id, a.subpaths[0].anchors[0].id), // covered by edge
            Ref::Anchor(objects[0].id, a.subpaths[0].anchors[3].id),
            Ref::Anchor(objects[2].id, c.subpaths[0].anchors[1].id),
            active,
        ],
    );
    let original = s.document().clone();
    let selection = s.selection().clone();
    s.begin_extrude_context().unwrap();
    // Anchors 0 and 3 explicitly induce the closing edge as well as selected edge0:
    // one 3-node run, one isolated interior node, and one endpoint owner.
    assert_eq!(s.selection().selected.len(), 5);
    assert_eq!(s.document().objects().len(), 5);
    let Ref::Anchor(active_object, _) = s.selection().active.unwrap() else {
        panic!()
    };
    assert_eq!(active_object, objects[1].id);
    let points = moving_points(&s);
    s.preview_edit(Motion::Move { x: 0., y: 15. }, &EditSettings::default())
        .unwrap();
    assert_moved(&s, &points, 0., 15.);
    original_curves_stay(&original, s.document());
    s.cancel();
    assert_eq!(s.document(), &original);
    assert_eq!(s.selection(), &selection);
    assert_eq!(s.history_len(), 0);
}
#[test]
fn closed_handle_owner_grows_one_line_and_whole_subpath_deduplicates_covered_targets() {
    let mut s = session(
        &format!("<svg xmlns='{SVG_NS}'><path d='M0 0C10 -10 20 -10 30 0L30 30L0 30Z'/></svg>"),
        true,
    );
    let o = &s.document().objects()[0];
    let id = o.id;
    let sub = o.path.as_ref().unwrap().subpaths[0].clone();
    select(
        &mut s,
        vec![Ref::Handle(id, sub.anchors[0].id, Side::Outgoing)],
    );
    let original = s.document().clone();
    s.begin_extrude_context().unwrap();
    assert_eq!(s.selection().selected.len(), 1);
    let added = s.document().objects().iter().find(|o| o.id != id).unwrap();
    assert_eq!(added.path.as_ref().unwrap().subpaths[0].anchors.len(), 2);
    s.cancel();
    select(
        &mut s,
        vec![
            Ref::Subpath(id, sub.id),
            Ref::Segment(id, sub.segments[0].id),
            Ref::Handle(id, sub.anchors[0].id, Side::Outgoing),
        ],
    );
    s.begin_extrude_context().unwrap();
    assert_eq!(s.selection().selected.len(), 4);
    let added = s.document().objects().iter().find(|o| o.id != id).unwrap();
    assert_eq!(added.path.as_ref().unwrap().subpaths.len(), 2);
    s.preview_edit(Motion::Move { x: 0., y: 0. }, &EditSettings::default())
        .unwrap();
    s.confirm().unwrap();
    assert_eq!(s.history_len(), 1);
    s.undo();
    assert_eq!(s.document(), &original);
}
#[test]
fn later_unsupported_or_identity_payload_failure_cannot_publish_partial_extrusion() {
    for tail in [
        "<path d='M40 0Q50 10 60 0'/>",
        "<path d='M40 0L60 0'><desc id='identity'>keep</desc></path>",
    ] {
        let mut s = session(
            &format!("<svg xmlns='{SVG_NS}'><path d='M0 0L20 0'/>{tail}</svg>"),
            false,
        );
        let refs = s
            .document()
            .objects()
            .iter()
            .map(|o| Ref::Object(o.id))
            .collect();
        select(&mut s, refs);
        let original = s.document().clone();
        let selection = s.selection().clone();
        assert!(s.begin_extrude_context().is_err());
        assert_eq!(s.document(), &original);
        assert_eq!(s.selection(), &selection);
        assert!(!s.edit_mode());
        assert!(!s.operation_active());
        assert_eq!(s.history_len(), 0);
    }
}

#[test]
fn stationary_object_extrusion_and_move_stay_neutral_with_grid_snap() {
    let svg = format!(
        "<svg xmlns='{SVG_NS}' width='200' height='200'><path d='M13 13L73 13L73 73L13 73Z'/></svg>"
    );
    for extrude in [false, true] {
        let mut s = session(&svg, false);
        let id = s.document().objects()[0].id;
        select(&mut s, vec![Ref::Object(id)]);
        let before = s.document().clone();
        if extrude {
            s.begin_extrude_context().unwrap();
        } else {
            s.begin_transform().unwrap();
        }
        let neutral = s.document().clone();
        let settings = EditSettings {
            snap: true,
            ..Default::default()
        };
        for _ in 0..3 {
            let ctx = s
                .preview_edit(Motion::Move { x: 0., y: 0. }, &settings)
                .unwrap();
            assert!(s.snap_feedback().is_none());
            assert_eq!(ctx.resolved, Some(Motion::Move { x: 0., y: 0. }));
            assert_eq!(s.document(), &neutral);
        }
        s.preview_edit(Motion::Move { x: 8., y: 0. }, &settings)
            .unwrap();
        s.preview_edit(Motion::Move { x: 0., y: 0. }, &settings)
            .unwrap();
        assert_eq!(s.document(), &neutral);
        s.cancel();
        assert_eq!(s.document(), &before);
        assert_eq!(s.history_len(), 0);
    }
}
