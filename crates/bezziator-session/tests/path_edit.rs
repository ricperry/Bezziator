use bezziator_core::*;
use bezziator_session::*;
use bezziator_svg::*;
fn setup(body: &str) -> Session {
    let mut s=Session::new(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' xmlns:k='urn:keep' width='400' height='300'>{body}<metadata><k:opaque>untouched</k:opaque></metadata></svg>")).unwrap());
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
        active: refs.last().copied(),
        selected: refs.into_iter().collect(),
        edit_scope: s.selection().edit_scope.clone(),
    })
    .unwrap()
}
fn path(s: &Session) -> (ObjectId, Path) {
    let o = &s.document().objects()[0];
    (o.id, o.path.clone().unwrap())
}
#[test]
fn delete_all_selected_edges_in_closed_compound_retains_singletons_and_other_source() {
    let mut s = setup(
        "<path id='a' k:data='yes' d='M0 0L30 0L30 30L0 30Z m80 0l30 0'/><path d='M200 0L230 0'/>",
    );
    let (id, p) = path(&s);
    let baseline = s.document().clone();
    let other = s.document().objects()[1].clone();
    let sub = &p.subpaths[0];
    select(
        &mut s,
        vec![
            Ref::Segment(id, sub.segments[0].id),
            Ref::Segment(id, sub.segments[2].id),
            Ref::Segment(id, p.subpaths[1].segments[0].id),
        ],
    );
    assert!(
        s.apply_path_edit(PathEdit::DeleteSegments, 0.)
            .unwrap()
            .changed
    );
    let q = s.document().object(id).unwrap().path.as_ref().unwrap();
    assert_eq!(q.subpaths.len(), 4);
    assert_eq!(q.subpaths.iter().map(|s| s.anchors.len()).sum::<usize>(), 6);
    assert_eq!(
        q.subpaths.iter().map(|s| s.segments.len()).sum::<usize>(),
        2
    );
    assert!(q.subpaths.iter().all(|s| !s.closed));
    assert_eq!(s.document().object(other.id).unwrap().path, other.path);
    assert!(s.document().source().contains("k:data='yes'"));
    assert_eq!(s.history_len(), 1);
    let saved = s.save_snapshot().unwrap();
    s.mark_saved(&saved).unwrap();
    s.undo();
    assert_eq!(s.document(), &baseline);
    s.redo();
    assert_eq!(s.document().source(), saved.source());
    assert!(!s.is_dirty());
}
#[test]
fn node_delete_fits_whole_removed_run_in_document_space_and_preserves_outer_directions() {
    let mut s = setup(
        "<g transform='translate(150 20) scale(-2 .5)'><path d='M0 0C10 20 20 20 30 0C40 -20 50 -20 60 0C70 20 80 20 90 0'/></g>",
    );
    let (id, p) = path(&s);
    let old = &p.subpaths[0];
    select(
        &mut s,
        vec![
            Ref::Anchor(id, old.anchors[1].id),
            Ref::Anchor(id, old.anchors[2].id),
        ],
    );
    let report = s.apply_path_edit(PathEdit::DeleteNodes, 30.).unwrap();
    assert!(report.changed);
    assert_eq!(report.fitted_spans, 1);
    assert!(report.sampled_deviation <= 30.);
    let q = s.document().object(id).unwrap().path.as_ref().unwrap();
    assert_eq!(
        q.subpaths[0]
            .anchors
            .iter()
            .map(|a| (a.id, a.point))
            .collect::<Vec<_>>(),
        vec![
            (old.anchors[0].id, old.anchors[0].point),
            (old.anchors[3].id, old.anchors[3].point)
        ]
    );
    let SegmentKind::Cubic { first, second } = q.subpaths[0].segments[0].kind else {
        panic!()
    };
    assert!(
        ((first.x - old.anchors[0].point.x) * 20. - (first.y - old.anchors[0].point.y) * 10.).abs()
            < 1e-7
    );
    assert!(
        ((second.x - old.anchors[3].point.x) * 20. - (second.y - old.anchors[3].point.y) * -10.)
            .abs()
            < 1e-7
    );
}
#[test]
fn collinear_node_removal_exact_and_mixed_edge_node_targets_survive_splits() {
    let mut s = setup("<path d='M0 0L10 0L20 0L30 0L40 0'/>");
    let (id, p) = path(&s);
    let sub = &p.subpaths[0];
    select(
        &mut s,
        vec![
            Ref::Segment(id, sub.segments[0].id),
            Ref::Anchor(id, sub.anchors[2].id),
        ],
    );
    let r = s.apply_path_edit(PathEdit::DeleteSelection, 0.).unwrap();
    assert_eq!(r.sampled_deviation, 0.);
    let q = s.document().object(id).unwrap().path.as_ref().unwrap();
    assert_eq!(q.subpaths.len(), 2);
    assert_eq!(q.subpaths[0].anchors.len(), 1);
    assert_eq!(q.subpaths[1].anchors.len(), 3);
    assert!(q.anchor(sub.anchors[2].id).is_none());
    assert!(
        q.subpaths
            .iter()
            .flat_map(|s| &s.segments)
            .all(|s| matches!(s.kind, SegmentKind::Line))
    );
}
#[test]
fn failed_fit_late_guard_and_invalid_targets_leave_source_selection_redo_atomic() {
    let mut s = setup("<path d='M0 0L30 0L60 0'/><path d='M100 0L130 50L160 0'/>");
    let (id, p) = path(&s);
    let second = s.document().objects()[1].clone();
    select(
        &mut s,
        vec![
            Ref::Anchor(id, p.subpaths[0].anchors[1].id),
            Ref::Anchor(
                second.id,
                second.path.as_ref().unwrap().subpaths[0].anchors[1].id,
            ),
        ],
    );
    let before = s.document().clone();
    let sel = s.selection().clone();
    assert!(s.apply_path_edit(PathEdit::DeleteNodes, 0.0001).is_err());
    assert_eq!(s.document(), &before);
    assert_eq!(s.selection(), &sel);
    assert_eq!(s.history_len(), 0);
    assert!(s.apply_path_edit(PathEdit::DeleteNodes, f64::NAN).is_err());
    s.begin_transform().unwrap();
    assert!(s.apply_path_edit(PathEdit::DeleteNodes, 0.).is_err());
    s.cancel();
}
#[test]
fn collapse_handles_manual_modes_sym_dependency_free_opposite_and_repeat_noop() {
    let mut s = setup("<path d='M0 0C10 20 20 20 30 0C40 -20 50 -20 60 0'/>");
    let (id, p) = path(&s);
    let mid = p.subpaths[0].anchors[1].id;
    let opposite = handles::handle(&p, mid, Side::Outgoing).unwrap();
    select(&mut s, vec![Ref::Handle(id, mid, Side::Incoming)]);
    assert!(
        s.apply_path_edit(PathEdit::CollapseHandles, 0.)
            .unwrap()
            .changed
    );
    let q = s.document().object(id).unwrap().path.as_ref().unwrap();
    assert_eq!(
        handles::handle(q, mid, Side::Incoming),
        Some(q.anchor(mid).unwrap().point)
    );
    assert_eq!(handles::handle(q, mid, Side::Outgoing), Some(opposite));
    let source = s.document().source().to_owned();
    assert!(
        !s.apply_path_edit(PathEdit::CollapseHandles, 0.)
            .unwrap()
            .changed
    );
    assert_eq!(s.document().source(), source);
    assert_eq!(s.history_len(), 1);
    s.undo();
    s.set_handle_mode(HandleMode::Aligned, true).unwrap();
    assert!(
        s.apply_path_edit(PathEdit::CollapseHandles, 0.)
            .unwrap()
            .changed
    );
    let q = s.document().object(id).unwrap().path.as_ref().unwrap();
    assert_eq!(
        handles::handle(q, mid, Side::Outgoing),
        Some(q.anchor(mid).unwrap().point)
    );
}
#[test]
fn open_close_keeps_every_edge_and_shared_seam_ids_without_growth() {
    let mut s = setup("<path d='M0 0C10 -10 20 -10 30 0L30 30Z m70 0l20 0'/>");
    let (id, p) = path(&s);
    let sub = &p.subpaths[0];
    select(&mut s, vec![Ref::Subpath(id, sub.id)]);
    s.apply_path_edit(PathEdit::Open, 0.).unwrap();
    let q = s.document().object(id).unwrap().path.as_ref().unwrap();
    assert!(!q.subpaths[0].closed);
    assert_eq!(q.subpaths[0].segments.len(), sub.segments.len());
    assert_eq!(q.subpaths[0].anchors.len(), sub.anchors.len() + 1);
    assert_eq!(q.subpaths[1], p.subpaths[1]);
    assert!(matches!(
        q.subpaths[0].segments.last().unwrap().kind,
        SegmentKind::Line
    ));
    s.apply_path_edit(PathEdit::Close, 0.).unwrap();
    let q = s.document().object(id).unwrap().path.as_ref().unwrap();
    assert!(q.subpaths[0].closed);
    assert_eq!(q.subpaths[0].anchors.len(), sub.anchors.len());
    assert_eq!(
        q.subpaths[0]
            .segments
            .iter()
            .map(|e| e.id)
            .collect::<Vec<_>>(),
        sub.segments.iter().map(|e| e.id).collect::<Vec<_>>()
    );
    assert!(!s.apply_path_edit(PathEdit::Close, 0.).unwrap().changed);
    s.undo();
    s.undo();
    assert_eq!(s.document().objects()[0].path, Some(p));
}
#[test]
fn close_two_node_cubic_preserves_used_controls_and_private_modes() {
    let mut s = setup("<path d='M0 0C10 20 20 20 30 0'/>");
    let (id, p) = path(&s);
    select(&mut s, vec![Ref::Anchor(id, p.subpaths[0].anchors[0].id)]);
    s.apply_path_edit(PathEdit::Close, 0.).unwrap();
    let o = s.document().object(id).unwrap();
    let q = o.path.as_ref().unwrap();
    assert_eq!(q.subpaths[0].segments[0], p.subpaths[0].segments[0]);
    assert!(matches!(q.subpaths[0].segments[1].kind, SegmentKind::Line));
    assert!(o.has_authoritative_state());
    let reopened = SvgDocument::parse(s.document().source()).unwrap();
    assert_eq!(reopened.object(id).unwrap().path, Some(q.clone()));
}
#[test]
fn reverse_all_selected_subpaths_swaps_handles_arc_sweep_and_closed_seam_with_undo() {
    let mut s = setup(
        "<path d='M0 0C10 10 20 10 30 0Q40 -10 50 0A10 15 20 0 1 70 0 M100 0L130 0L130 30Z'/>",
    );
    let (id, p) = path(&s);
    select(
        &mut s,
        vec![
            Ref::Object(id),
            Ref::Handle(id, p.subpaths[0].anchors[0].id, Side::Outgoing),
        ],
    );
    let before = s.selection().clone();
    s.apply_path_edit(PathEdit::Reverse, 0.).unwrap();
    let q = s.document().object(id).unwrap().path.as_ref().unwrap();
    assert_eq!(
        q.subpaths[0].anchors.first().unwrap().id,
        p.subpaths[0].anchors.last().unwrap().id
    );
    assert_eq!(q.subpaths[1].anchors[0].id, p.subpaths[1].anchors[0].id);
    assert!(matches!(
        q.subpaths[0].segments[0].kind,
        SegmentKind::Arc { sweep: false, .. }
    ));
    assert!(s.selection().selected.contains(&Ref::Handle(
        id,
        p.subpaths[0].anchors[0].id,
        Side::Incoming
    )));
    s.undo();
    assert_eq!(s.selection(), &before);
    assert_eq!(s.document().objects()[0].path, Some(p.clone()));
    s.redo();
    assert!(s.selection().selected.contains(&Ref::Handle(
        id,
        p.subpaths[0].anchors[0].id,
        Side::Incoming
    )));
}
#[test]
fn reverse_remaps_manual_hidden_handle_physically_through_undo_redo() {
    let mut s = setup("<path d='M0 0C10 20 20 20 30 0C40 -20 50 -20 60 0'/>");
    let (id, p) = path(&s);
    let a = p.subpaths[0].anchors[1].id;
    let incoming = Ref::Handle(id, a, Side::Incoming);
    let outgoing = Ref::Handle(id, a, Side::Outgoing);
    select(&mut s, vec![incoming]);
    s.apply_visibility(VisibilityCommand::HideSelected, &[id].into_iter().collect())
        .unwrap();
    select(&mut s, vec![Ref::Subpath(id, p.subpaths[0].id)]);
    s.apply_path_edit(PathEdit::Reverse, 0.).unwrap();
    assert!(!s.is_ref_visible(outgoing));
    assert!(s.is_ref_visible(incoming));
    s.undo();
    assert!(!s.is_ref_visible(incoming));
    assert!(s.is_ref_visible(outgoing));
    s.redo();
    assert!(!s.is_ref_visible(outgoing));
}
#[test]
fn remove_objects_checks_incoming_refs_and_retains_anonymous_tail_ids() {
    let mut s =
        setup("<path id='remove' d='M0 0L10 0'/><path d='M20 0L30 0'/><path d='M40 0L50 0'/>");
    let before = s.document().objects().to_vec();
    select(&mut s, vec![Ref::Object(before[0].id)]);
    s.apply_path_edit(PathEdit::DeletePaths, 0.).unwrap();
    assert_eq!(s.document().objects().len(), 2);
    for o in &before[1..] {
        assert_eq!(s.document().object(o.id).unwrap().path, o.path)
    }
    s.undo();
    assert_eq!(s.document().objects(), before);
    let mut s = setup(
        "<path id='referenced' d='M0 0L10 0'/><text><textPath href='#referenced'>keep</textPath></text>",
    );
    let id = s.document().objects()[0].id;
    select(&mut s, vec![Ref::Object(id)]);
    let before = s.document().clone();
    assert!(
        s.apply_path_edit(PathEdit::DeletePaths, 0.)
            .unwrap_err()
            .0
            .contains("references")
    );
    assert_eq!(s.document(), &before);
}
#[test]
fn close_coincident_incompatible_aligned_rays_keeps_both_ids_and_curve_controls() {
    let doc = SvgDocument::parse(format!(
        "<svg xmlns='{SVG_NS}'><path d='M0 0C10 0 20 0 30 0C30 20 0 20 0 0'/></svg>"
    ))
    .unwrap();
    let id = doc.objects()[0].id;
    let mut p = doc.objects()[0].path.clone().unwrap();
    p.subpaths[0].anchors[0].outgoing = HandleMode::Aligned;
    p.subpaths[0].anchors.last_mut().unwrap().incoming = HandleMode::Aligned;
    let doc = doc.author_geometry(id, &p).unwrap();
    let mut s = Session::new(doc);
    s.set_edit_mode(true).unwrap();
    s.set_selection(Selection {
        selected: [Ref::Object(id)].into_iter().collect(),
        edit_scope: [id].into_iter().collect(),
        ..Default::default()
    })
    .unwrap();
    s.apply_path_edit(PathEdit::Close, 0.).unwrap();
    let q = s.document().object(id).unwrap().path.as_ref().unwrap();
    assert_eq!(q.subpaths[0].anchors.len(), 3);
    assert_eq!(q.subpaths[0].segments[..2], p.subpaths[0].segments);
    assert!(matches!(q.subpaths[0].segments[2].kind, SegmentKind::Line));
}
#[test]
fn mixed_final_handle_collapse_is_checked_against_fitted_span_not_the_pre_collapse_curve() {
    let mut s = setup("<path d='M0 0C0 10 15 15 30 15C45 15 60 10 60 0'/>");
    let (id, p) = path(&s);
    let mid = p.subpaths[0].anchors[1].id;
    let start = p.subpaths[0].anchors[0].id;
    select(&mut s, vec![Ref::Anchor(id, mid)]);
    assert!(
        s.apply_path_edit(PathEdit::DeleteNodes, 0.1)
            .unwrap()
            .changed
    );
    s.undo();
    select(
        &mut s,
        vec![Ref::Anchor(id, mid), Ref::Handle(id, start, Side::Outgoing)],
    );
    let before = s.document().clone();
    let selection = s.selection().clone();
    assert!(s.apply_path_edit(PathEdit::DeleteSelection, 0.1).is_err());
    assert_eq!(s.document(), &before);
    assert_eq!(s.selection(), &selection);
    // The independent Handle-only command still permits deliberate collapse without a node-fit claim.
    select(&mut s, vec![Ref::Handle(id, start, Side::Outgoing)]);
    assert!(
        s.apply_path_edit(PathEdit::DeleteSelection, 0.1)
            .unwrap()
            .changed
    );
}
#[test]
fn collapse_auto_and_vector_retains_native_manual_transitions_and_zero_noop_modes() {
    let mut s = setup("<path d='M0 0C10 10 20 10 30 0C40 -10 50 -10 60 0'/>");
    let (id, p) = path(&s);
    let a = p.subpaths[0].anchors[1].id;
    select(&mut s, vec![Ref::Anchor(id, a)]);
    s.set_handle_mode(HandleMode::Automatic, false).unwrap();
    select(&mut s, vec![Ref::Handle(id, a, Side::Incoming)]);
    s.apply_path_edit(PathEdit::CollapseHandles, 0.).unwrap();
    let q = s.document().object(id).unwrap().path.as_ref().unwrap();
    assert_eq!(q.anchor(a).unwrap().incoming, HandleMode::Aligned);
    assert_eq!(q.anchor(a).unwrap().outgoing, HandleMode::Aligned);
    select(&mut s, vec![Ref::Handle(id, a, Side::Outgoing)]);
    s.set_handle_mode(HandleMode::Vector, false).unwrap();
    s.apply_path_edit(PathEdit::CollapseHandles, 0.).unwrap();
    assert_eq!(
        s.document()
            .object(id)
            .unwrap()
            .path
            .as_ref()
            .unwrap()
            .anchor(a)
            .unwrap()
            .outgoing,
        HandleMode::Free
    );
    let d = SvgDocument::parse(format!(
        "<svg xmlns='{SVG_NS}'><path d='M0 0C0 0 0 0 10 0'/></svg>"
    ))
    .unwrap();
    let id = d.objects()[0].id;
    let mut p = d.objects()[0].path.clone().unwrap();
    for a in &mut p.subpaths[0].anchors {
        a.incoming = HandleMode::Automatic;
        a.outgoing = HandleMode::Automatic
    }
    let d = d.author_geometry(id, &p).unwrap();
    let mut s = Session::new(d);
    s.set_edit_mode(true).unwrap();
    s.set_selection(Selection {
        selected: [Ref::Anchor(id, p.subpaths[0].anchors[0].id)]
            .into_iter()
            .collect(),
        edit_scope: [id].into_iter().collect(),
        ..Default::default()
    })
    .unwrap();
    let before = s.document().clone();
    assert!(
        !s.apply_path_edit(PathEdit::CollapseHandles, 0.)
            .unwrap()
            .changed
    );
    assert_eq!(s.document(), &before);
    assert_eq!(s.history_len(), 0);
}
#[test]
fn reverse_focus_handle_side_and_singleton_retention_after_all_edges_deleted() {
    let mut s = setup("<path d='M0 0C10 10 20 10 30 0L30 30Z'/>");
    let (id, p) = path(&s);
    let handle = Ref::Handle(id, p.subpaths[0].anchors[0].id, Side::Outgoing);
    select(&mut s, vec![handle]);
    s.apply_visibility(VisibilityCommand::ToggleFocus, &[id].into_iter().collect())
        .unwrap();
    select(&mut s, vec![Ref::Object(id)]);
    s.apply_path_edit(PathEdit::Reverse, 0.).unwrap();
    let reverse = Ref::Handle(id, p.subpaths[0].anchors[0].id, Side::Incoming);
    assert!(s.focus_refs().unwrap().contains(&reverse));
    s.undo();
    assert!(s.focus_refs().unwrap().contains(&handle));
    s.apply_visibility(VisibilityCommand::ToggleFocus, &[id].into_iter().collect())
        .unwrap();
    select(
        &mut s,
        p.subpaths[0]
            .segments
            .iter()
            .map(|e| Ref::Segment(id, e.id))
            .collect(),
    );
    s.apply_path_edit(PathEdit::DeleteSegments, 0.).unwrap();
    let q = s.document().object(id).unwrap().path.as_ref().unwrap();
    assert_eq!(q.subpaths.len(), 3);
    assert!(
        q.subpaths
            .iter()
            .all(|s| s.anchors.len() == 1 && s.segments.is_empty() && !s.closed)
    );
}
#[test]
fn opening_and_welding_shared_seam_keeps_selected_active_physical_incoming_control() {
    let doc =
        SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='200' height='200'/>")).unwrap();
    let mut ids = doc.allocator().clone();
    let (id, p) = primitives::primitive(
        primitives::Primitive::Circle,
        Point::new(100., 100.).unwrap(),
        80.,
        &mut ids,
    )
    .unwrap();
    let doc = doc.append_authored_path(id, &p).unwrap();
    let first = p.subpaths[0].anchors[0].id;
    let mut s = Session::new(doc);
    s.set_edit_mode(true).unwrap();
    s.set_selection(Selection {
        selected: [Ref::Handle(id, first, Side::Incoming)]
            .into_iter()
            .collect(),
        active: Some(Ref::Handle(id, first, Side::Incoming)),
        edit_scope: [id].into_iter().collect(),
    })
    .unwrap();
    let point = handles::handle(&p, first, Side::Incoming).unwrap();
    s.apply_path_edit(PathEdit::Open, 0.).unwrap();
    let q = s.document().object(id).unwrap().path.as_ref().unwrap();
    let last = q.subpaths[0].anchors.last().unwrap().id;
    let reference = Ref::Handle(id, last, Side::Incoming);
    assert_eq!(s.selection().active, Some(reference));
    assert!(s.selection().selected.contains(&reference));
    assert_eq!(handles::handle(q, last, Side::Incoming), Some(point));
    s.apply_path_edit(PathEdit::Close, 0.).unwrap();
    assert_eq!(
        s.selection().active,
        Some(Ref::Handle(id, first, Side::Incoming))
    );
    assert!(
        s.selection()
            .selected
            .contains(&Ref::Handle(id, first, Side::Incoming))
    );
    s.undo();
    assert_eq!(s.selection().active, Some(reference));
    s.redo();
    assert_eq!(
        s.selection().active,
        Some(Ref::Handle(id, first, Side::Incoming))
    );
}
#[test]
fn zero_scale_whole_path_delete_needs_no_inverse_even_with_dominated_child_refs() {
    for action in [PathEdit::DeleteSelection, PathEdit::DeletePaths] {
        let doc=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path transform='scale(0)' d='M0 0C10 20 20 20 30 0'/><path d='M50 0L70 0'/></svg>")).unwrap();
        let before = doc.clone();
        let id = doc.objects()[0].id;
        let a = doc.objects()[0].path.as_ref().unwrap().subpaths[0].anchors[0].id;
        let mut s = Session::new(doc);
        s.set_edit_mode(true).unwrap();
        s.set_selection(Selection {
            selected: [Ref::Object(id), Ref::Handle(id, a, Side::Outgoing)]
                .into_iter()
                .collect(),
            active: Some(Ref::Object(id)),
            edit_scope: [id].into_iter().collect(),
        })
        .unwrap();
        assert!(s.apply_path_edit(action, 0.).unwrap().changed);
        assert_eq!(s.document().objects().len(), 1);
        s.undo();
        assert_eq!(s.document(), &before);
    }
}
