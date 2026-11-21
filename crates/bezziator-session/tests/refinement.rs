use bezziator_core::{curves::Curve, *};
use bezziator_session::*;
use bezziator_svg::*;
fn setup(body: &str) -> Session {
    let mut s=Session::new(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' xmlns:k='urn:keep' width='400' height='300'>{body}<metadata><k:opaque>unchanged</k:opaque></metadata></svg>")).unwrap());
    s.set_edit_mode(true).unwrap();
    s.set_selection(Selection {
        edit_scope: s.document().objects().iter().map(|o| o.id).collect(),
        ..Default::default()
    })
    .unwrap();
    s
}
fn select(s: &mut Session, refs: Vec<Ref>) {
    s.set_selection(Selection {
        active: refs.first().copied(),
        selected: refs.into_iter().collect(),
        edit_scope: s.selection().edit_scope.clone(),
    })
    .unwrap();
}
fn all(s: &mut Session) {
    let refs = s
        .document()
        .objects()
        .iter()
        .map(|o| Ref::Object(o.id))
        .collect();
    select(s, refs);
}
#[test]
fn exact_children_samples_closed_seam_and_stable_multiobject_count_revisits() {
    let mut s = setup(
        "<g transform='translate(100 30) scale(-1.5 .7)'><path k:note='keep' d='M0 0L30 0Q45 30 60 0C70 -20 80 -20 90 0Z'/><path d='M0 90C30 40 60 140 90 90'/></g>",
    );
    all(&mut s);
    let old = s.document().clone();
    let selection = s.selection().clone();
    s.begin_refinement(RefinementKind::Subdivide, 1, 1.)
        .unwrap();
    let first = s.document().clone();
    s.preview_refinement(64, 1.).unwrap();
    assert_eq!(s.refinement_feedback().unwrap().changed_nodes, 320);
    s.preview_refinement(1, 1.).unwrap();
    assert_eq!(s.document(), &first);
    s.preview_refinement(2, 1.).unwrap();
    let twice = s.document().clone();
    s.preview_refinement(64, 1.).unwrap();
    s.preview_refinement(2, 1.).unwrap();
    assert_eq!(s.document(), &twice);
    for o in old.objects() {
        let p = o.path.as_ref().unwrap();
        let q = s.document().object(o.id).unwrap().path.as_ref().unwrap();
        for (a, b) in p.subpaths.iter().zip(&q.subpaths) {
            assert_eq!(a.closed, b.closed);
            for (index, e) in a.segments.iter().enumerate() {
                assert_eq!(e.id, b.segments[index * 3].id);
                let original = Curve::from_segment(p, e, o.local_to_document).unwrap();
                for j in 0..3 {
                    let child =
                        Curve::from_segment(q, &b.segments[index * 3 + j], o.local_to_document)
                            .unwrap();
                    for t in [0., 0.25, 0.5, 1.] {
                        let x = child.at(t).unwrap();
                        let y = original.at((j as f64 + t) / 3.).unwrap();
                        assert!((x.x - y.x).hypot(x.y - y.y) < 1e-10);
                    }
                }
            }
        }
    }
    assert!(s.document().source().contains("k:note='keep'"));
    assert!(s.document().source().contains("<k:opaque>unchanged"));
    s.cancel();
    assert_eq!(s.document(), &old);
    assert_eq!(s.selection(), &selection);
    assert_eq!(s.history_len(), 0);
}
#[test]
fn focus_preserves_captured_endpoints_every_child_and_unrelated_selected_refs() {
    let mut s = setup("<path d='M0 0C10 20 20 20 30 0L60 0'/>");
    let o = &s.document().objects()[0];
    let id = o.id;
    let p = o.path.clone().unwrap();
    let sub = &p.subpaths[0];
    let edge = sub.segments[0].id;
    let end = Ref::Anchor(id, sub.anchors[1].id);
    select(&mut s, vec![Ref::Segment(id, edge)]);
    s.apply_visibility(VisibilityCommand::ToggleFocus, &[id].into_iter().collect())
        .unwrap();
    select(&mut s, vec![Ref::Segment(id, edge), end]);
    s.begin_refinement(RefinementKind::Subdivide, 3, 1.)
        .unwrap();
    let expected = s.selection().clone();
    assert!(expected.selected.contains(&end));
    s.confirm().unwrap();
    for r in &expected.selected {
        assert!(s.is_ref_visible(*r), "{r:?}");
        assert!(s.selection().selected.contains(r));
    }
    assert!(s.is_ref_visible(end));
    s.undo();
    s.redo();
    for r in &expected.selected {
        assert!(s.is_ref_visible(*r));
    }
    assert_eq!(s.selection(), &expected);
}
#[test]
fn object_mode_preserves_object_selection_and_whole_move() {
    let mut s = Session::new(
        SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path d='M0 0L30 0'/></svg>")).unwrap(),
    );
    let id = s.document().objects()[0].id;
    select(&mut s, vec![Ref::Object(id)]);
    s.apply_visibility(VisibilityCommand::ToggleFocus, &[id].into_iter().collect())
        .unwrap();
    s.begin_refinement(RefinementKind::Subdivide, 2, 1.)
        .unwrap();
    s.confirm().unwrap();
    assert!(!s.edit_mode());
    assert!(s.is_ref_visible(Ref::Object(id)));
    assert_eq!(
        s.selection().selected,
        [Ref::Object(id)].into_iter().collect()
    );
    let old = s.document().object(id).unwrap().path.clone().unwrap();
    s.begin_transform().unwrap();
    s.preview_transform(Transform::Move { x: 10., y: 5. })
        .unwrap();
    let o = s.document().object(id).unwrap();
    for a in &old.subpaths[0].anchors {
        let b = o.path.as_ref().unwrap().anchor(a.id).unwrap();
        let p = o.local_to_document.point(b.point).unwrap();
        assert_eq!((p.x, p.y), (a.point.x + 10., a.point.y + 5.));
    }
}
#[test]
fn subdivide_then_simplify_live_capture_zero_noop_undo_save_reparse() {
    let mut s = setup(
        "<path d='M0 0C10 0 20 0 30 0L60 0L60 30L0 30Z M100 0C110 0 120 0 130 0C140 0 150 0 160 0'/>",
    );
    all(&mut s);
    s.begin_refinement(RefinementKind::Subdivide, 2, 1.)
        .unwrap();
    s.confirm().unwrap();
    let oversampled = s.document().clone();
    let selection = s.selection().clone();
    s.begin_refinement(RefinementKind::Simplify, 1, 1.).unwrap();
    let small = s.document().clone();
    assert!(s.refinement_feedback().unwrap().changed_nodes > 0);
    assert!(s.refinement_feedback().unwrap().sampled_deviation <= 1.);
    s.preview_refinement(1, 0.).unwrap();
    assert_eq!(s.document(), &oversampled);
    s.preview_refinement(1, 1.).unwrap();
    assert_eq!(s.document(), &small);
    s.preview_refinement(1, f64::NAN).unwrap_err();
    assert_eq!(s.document(), &small);
    assert!(s.confirm().is_err());
    s.preview_refinement(1, 1.).unwrap();
    s.confirm().unwrap();
    assert_eq!(s.history_len(), 2);
    let save = s.save_snapshot().unwrap();
    s.mark_saved(&save).unwrap();
    let reopened = SvgDocument::parse(save.source()).unwrap();
    for o in s.document().objects() {
        assert_eq!(reopened.object(o.id).unwrap().path, o.path);
    }
    s.undo();
    assert_eq!(s.document(), &oversampled);
    assert_eq!(s.selection(), &selection);
    s.redo();
    assert_eq!(s.document(), &small);
    assert!(!s.is_dirty());
    s.begin_refinement(RefinementKind::Simplify, 1, 0.).unwrap();
    assert!(!s.confirm().unwrap());
    assert_eq!(s.history_len(), 2);
}
#[test]
fn invalid_targets_guards_and_late_failure_are_atomic() {
    let mut s = setup("<path d='M0 0L30 0'/><path d='M100 0A20 20 0 0 1 130 0'/>");
    all(&mut s);
    let old = s.document().clone();
    let selection = s.selection().clone();
    assert!(
        s.begin_refinement(RefinementKind::Subdivide, 1, 1.)
            .is_err()
    );
    assert_eq!(s.document(), &old);
    assert_eq!(s.selection(), &selection);
    assert!(!s.operation_active());
    let id = s.document().objects()[0].id;
    select(&mut s, vec![Ref::Object(id)]);
    s.begin_refinement(RefinementKind::Subdivide, 1, 1.)
        .unwrap();
    let good = s.document().clone();
    assert!(s.preview_refinement(0, 1.).is_err());
    assert_eq!(s.document(), &good);
    assert!(s.confirm().is_err());
    s.cancel();
    assert_eq!(s.document(), &old);
    let mut guarded = Session::new(
        SvgDocument::parse(format!(
            "<svg xmlns='{SVG_NS}'><style>path{{stroke:red}}</style><path d='M0 0L30 0'/></svg>"
        ))
        .unwrap(),
    );
    all(&mut guarded);
    assert!(guarded.check_refinement(RefinementKind::Subdivide).is_err());
}
#[test]
fn simplify_preserves_corners_endpoints_and_non_target_compound_raw_source() {
    let mut s =
        setup("<path d='M0 0L10 0L20 0L20 20L30 20 M100 100c5 10 10 10 15 0s10 -10 15 0'/>");
    let o = &s.document().objects()[0];
    let id = o.id;
    let old = o.path.clone().unwrap();
    select(&mut s, vec![Ref::Subpath(id, old.subpaths[0].id)]);
    s.begin_refinement(RefinementKind::Simplify, 1, 10.)
        .unwrap();
    let p = s.document().object(id).unwrap().path.as_ref().unwrap();
    assert_eq!(p.subpaths[0].anchors.len(), 4);
    for a in [0, 2, 3, 4] {
        assert_eq!(
            p.anchor(old.subpaths[0].anchors[a].id),
            Some(&old.subpaths[0].anchors[a])
        );
    }
    assert_eq!(p.subpaths[1], old.subpaths[1]);
    assert!(
        s.document()
            .source()
            .contains("c5 10 10 10 15 0 s10 -10 15 0"),
        "{}",
        s.document().source()
    );
}
#[test]
fn multiobject_curved_44_node_refit_uses_document_tolerance_and_stable_retained_ids() {
    let mut s = setup(
        "<g transform='translate(20 10) scale(1.2 .9)'><path d='M40 70C60 30 80 100 100 70C110 45 130 115 150 90L200 70 M40 230L100 200L160 230L100 280Z'/></g><path d='M320 70C340 30 360 110 380 70C390 45 410 125 430 100L490 70 M320 230L380 200L440 230L380 280Z'/>",
    );
    all(&mut s);
    s.begin_refinement(RefinementKind::Subdivide, 2, 1.)
        .unwrap();
    s.confirm().unwrap();
    let seed = s.document().clone();
    assert_eq!(
        seed.objects()
            .iter()
            .flat_map(|o| &o.path.as_ref().unwrap().subpaths)
            .map(|sub| sub.anchors.len())
            .sum::<usize>(),
        44
    );
    s.begin_refinement(RefinementKind::Simplify, 1, 1.).unwrap();
    let small = s.document().clone();
    let f = s.refinement_feedback().unwrap();
    assert!(f.changed_nodes > 0);
    assert!(f.sampled_deviation <= 1.);
    for o in seed.objects() {
        let p = o.path.as_ref().unwrap();
        let q = small.object(o.id).unwrap().path.as_ref().unwrap();
        assert_eq!(
            small.object(o.id).unwrap().local_to_document,
            o.local_to_document
        );
        for (a, b) in p.subpaths.iter().zip(&q.subpaths) {
            assert_eq!(a.anchors[0].id, b.anchors[0].id);
            if !a.closed {
                assert_eq!(a.anchors.last(), b.anchors.last());
            }
            for node in &b.anchors {
                assert_eq!(p.anchor(node.id).unwrap().point, node.point);
            }
        }
    }
    s.preview_refinement(1, 2.).unwrap();
    s.preview_refinement(1, 1.).unwrap();
    assert_eq!(s.document(), &small);
    s.cancel();
    assert_eq!(s.document(), &seed);
}
