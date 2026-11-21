use bezziator_core::*;
use bezziator_session::*;
use bezziator_svg::*;
fn setup(body: &str, edit: bool) -> Session {
    let mut s=Session::new(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' xmlns:k='urn:keep' width='500' height='400'>{body}<metadata><k:opaque>unchanged</k:opaque></metadata></svg>")).unwrap());
    if edit {
        s.set_edit_mode(true).unwrap();
        s.set_selection(Selection {
            edit_scope: s.document().objects().iter().map(|o| o.id).collect(),
            ..Default::default()
        })
        .unwrap();
    }
    s
}
fn select(s: &mut Session, refs: Vec<Ref>, active: Option<Ref>) {
    s.set_selection(Selection {
        selected: refs.into_iter().collect(),
        active,
        edit_scope: s.selection().edit_scope.clone(),
    })
    .unwrap();
}
fn settings(kind: UtilityKind, axis: UtilityAxis) -> UtilitySettings {
    UtilitySettings {
        kind,
        axis,
        reference: UtilityReference::Bounds,
        strength: 1.,
    }
}
fn document_point(s: &Session, r: Ref) -> Point<Document> {
    let o = s.document().object(r.object()).unwrap();
    let p = o.path.as_ref().unwrap();
    let a = match r {
        Ref::Anchor(_, a) => p.anchor(a).unwrap().point,
        Ref::Handle(_, a, side) => bezziator_core::handles::handle(p, a, side).unwrap(),
        _ => panic!("point target"),
    };
    o.local_to_document.point(a).unwrap()
}
#[test]
fn object_spacing_and_align_reference_revisits_cancel_one_history_and_checkpoint() {
    let mut s = setup(
        "<path id='a' d='M0 0L20 0' k:note='keep'/><g transform='translate(100 30) scale(-2 .5)'><path id='b' d='M0 0L20 0'/></g><path id='c' d='M200 50L220 50'/>",
        false,
    );
    let ids = s
        .document()
        .objects()
        .iter()
        .map(|o| o.id)
        .collect::<Vec<_>>();
    let selected = ids.iter().map(|id| Ref::Object(*id)).collect();
    select(&mut s, selected, Some(Ref::Object(ids[2])));
    let before = s.document().clone();
    let selection = s.selection().clone();
    let cfg = settings(UtilityKind::Space, UtilityAxis::X);
    s.begin_utility(cfg, 77).unwrap();
    assert_eq!(s.utility_feedback().unwrap().items, 3);
    assert_eq!(s.utility_feedback().unwrap().moved, 1);
    let spaced = s.document().clone();
    s.cancel();
    assert_eq!(s.document(), &before);
    assert_eq!(s.selection(), &selection);
    let mut cfg = settings(UtilityKind::Align, UtilityAxis::Y);
    s.begin_utility(cfg, 99).unwrap();
    let bounds = s.document().clone();
    cfg.reference = UtilityReference::Active;
    s.preview_utility(cfg).unwrap();
    assert_eq!(
        s.document().object(ids[2]).unwrap().own_transform,
        before.object(ids[2]).unwrap().own_transform
    );
    cfg.reference = UtilityReference::Bounds;
    s.preview_utility(cfg).unwrap();
    assert_eq!(s.document(), &bounds);
    s.cancel();
    s.begin_utility(settings(UtilityKind::Space, UtilityAxis::X), 88)
        .unwrap();
    assert_eq!(s.document(), &spaced);
    s.confirm().unwrap();
    assert_eq!(s.history_len(), 1);
    let saved = s.save_snapshot().unwrap();
    s.mark_saved(&saved).unwrap();
    s.undo();
    assert_eq!(s.document(), &before);
    s.redo();
    assert_eq!(s.document(), &spaced);
    assert!(!s.is_dirty());
    assert!(s.document().source().contains("k:note='keep'"));
    assert!(s.document().source().contains("<k:opaque>unchanged"));
}
#[test]
fn mixed_ref_ownership_dedups_subpath_run_nodes_and_handle_across_reflected_objects() {
    let mut s = setup(
        "<g transform='translate(200 30) scale(-1.2 .7)'><path d='M0 0L20 0L40 0 M0 100C10 80 20 80 30 100L60 100L90 100'/></g><path d='M300 200C310 180 320 180 330 200'/>",
        true,
    );
    let a = &s.document().objects()[0];
    let id = a.id;
    let p = a.path.clone().unwrap();
    let b = &s.document().objects()[1];
    let other = b.id;
    let q = b.path.clone().unwrap();
    let node = Ref::Anchor(other, q.subpaths[0].anchors[0].id);
    let handle = Ref::Handle(other, q.subpaths[0].anchors[1].id, Side::Incoming);
    let refs = vec![
        Ref::Subpath(id, p.subpaths[0].id),
        Ref::Anchor(id, p.subpaths[0].anchors[0].id),
        Ref::Segment(id, p.subpaths[0].segments[0].id),
        Ref::Segment(id, p.subpaths[1].segments[0].id),
        Ref::Segment(id, p.subpaths[1].segments[1].id),
        Ref::Anchor(id, p.subpaths[1].anchors[1].id),
        node,
        handle,
    ];
    select(&mut s, refs, Some(handle));
    let before = s.document().clone();
    s.begin_utility(settings(UtilityKind::Align, UtilityAxis::Y), 11)
        .unwrap();
    assert_eq!(s.utility_feedback().unwrap().items, 4);
    assert_eq!(
        s.document()
            .object(id)
            .unwrap()
            .path
            .as_ref()
            .unwrap()
            .subpaths[1]
            .anchors[3],
        p.subpaths[1].anchors[3]
    );
    assert_eq!(
        s.document()
            .object(other)
            .unwrap()
            .path
            .as_ref()
            .unwrap()
            .anchor(q.subpaths[0].anchors[1].id),
        Some(&q.subpaths[0].anchors[1])
    );
    s.cancel();
    assert_eq!(s.document(), &before);
}
#[test]
fn rigid_segment_controls_survive_auto_boundary_next_to_unselected_free_neighbor() {
    let plain = SvgDocument::parse(format!(
        "<svg xmlns='{SVG_NS}'><path d='M0 0C10 0 20 0 30 0C40 0 50 0 60 0'/></svg>"
    ))
    .unwrap();
    let id = plain.objects()[0].id;
    let mut p = plain.objects()[0].path.clone().unwrap();
    p.subpaths[0].anchors[0].incoming = HandleMode::Automatic;
    p.subpaths[0].anchors[0].outgoing = HandleMode::Automatic;
    p.subpaths[0].anchors[1].incoming = HandleMode::Automatic;
    let doc = plain.author_geometry(id, &p).unwrap();
    let mut s = Session::new(doc);
    s.set_edit_mode(true).unwrap();
    let edge = p.subpaths[0].segments[0].id;
    let c = p.subpaths[0].anchors[2].id;
    s.set_selection(Selection {
        selected: [Ref::Segment(id, edge)].into_iter().collect(),
        active: Some(Ref::Anchor(id, c)),
        edit_scope: [id].into_iter().collect(),
    })
    .unwrap();
    let mut cfg = settings(UtilityKind::Align, UtilityAxis::X);
    cfg.reference = UtilityReference::Active;
    s.begin_utility(cfg, 0).unwrap();
    let q = s.document().object(id).unwrap().path.as_ref().unwrap();
    let SegmentKind::Cubic { first, second } = q.segment(edge).unwrap().kind else {
        panic!()
    };
    assert_eq!((first.x, second.x), (55., 65.));
    assert_eq!(q.anchor(c), p.anchor(c));
    assert_eq!(
        bezziator_core::handles::handle(q, c, Side::Incoming),
        bezziator_core::handles::handle(&p, c, Side::Incoming)
    );
    assert_eq!(q.subpaths[0].anchors[1].incoming, HandleMode::Aligned);
    assert_eq!(q.subpaths[0].anchors[1].outgoing, HandleMode::Free);
}
#[test]
fn captured_random_handles_strength_revisits_modes_noop_and_undo_preserve_source() {
    let mut s = setup("<path d='M0 0C10 -20 20 20 30 0C40 -20 50 20 60 0'/>", true);
    let o = &s.document().objects()[0];
    let id = o.id;
    let p = o.path.clone().unwrap();
    let refs = p.subpaths[0]
        .segments
        .iter()
        .flat_map(|e| {
            [
                Ref::Handle(id, e.start, Side::Outgoing),
                Ref::Handle(id, e.end, Side::Incoming),
            ]
        })
        .collect::<Vec<_>>();
    select(&mut s, refs.clone(), refs.last().copied());
    let before = s.document().clone();
    let mut cfg = settings(UtilityKind::Random, UtilityAxis::Y);
    cfg.strength = 0.;
    s.begin_utility(cfg, 1234).unwrap();
    assert_eq!(s.document(), &before);
    cfg.strength = 1.;
    s.preview_utility(cfg).unwrap();
    let random = s.document().clone();
    assert_ne!(random, before);
    for a in &p.subpaths[0].anchors {
        assert_eq!(
            s.document()
                .object(id)
                .unwrap()
                .path
                .as_ref()
                .unwrap()
                .anchor(a.id),
            Some(a)
        );
    }
    cfg.strength = 0.;
    s.preview_utility(cfg).unwrap();
    assert_eq!(s.document(), &before);
    cfg.strength = 1.;
    s.preview_utility(cfg).unwrap();
    assert_eq!(s.document(), &random);
    s.cancel();
    assert_eq!(s.document(), &before);
    cfg.strength = 0.;
    s.begin_utility(cfg, 77).unwrap();
    assert!(!s.confirm().unwrap());
    assert_eq!(s.history_len(), 0);
    cfg.strength = 1.;
    s.begin_utility(cfg, 1234).unwrap();
    s.confirm().unwrap();
    s.undo();
    assert_eq!(s.document(), &before);
    s.redo();
    assert_eq!(s.document(), &random);
}
#[test]
fn fractional_and_large_translated_alignment_not_origin_scaled_noop() {
    for (x, y) in [(10000., 10000.1), (1e12, 1e12 + 20.)] {
        let mut s = setup(&format!("<path d='M{x} 0L{y} 0'/>"), true);
        let o = &s.document().objects()[0];
        let id = o.id;
        let p = o.path.clone().unwrap();
        let refs = p.subpaths[0]
            .anchors
            .iter()
            .map(|a| Ref::Anchor(id, a.id))
            .collect::<Vec<_>>();
        select(&mut s, refs.clone(), Some(refs[1]));
        let mut cfg = settings(UtilityKind::Align, UtilityAxis::X);
        cfg.reference = UtilityReference::Active;
        cfg.strength = 0.5;
        s.begin_utility(cfg, 0).unwrap();
        let actual = document_point(&s, refs[0]);
        assert_eq!(actual.x, x + (y - x) * 0.5);
        s.confirm().unwrap();
        assert_eq!(s.history_len(), 1);
    }
}
#[test]
fn invalid_active_revisit_and_pair_conflict_retain_preview_and_block_confirm() {
    let mut s = setup("<path d='M0 0L30 10'/><path d='M100 0L130 0'/>", true);
    let a = &s.document().objects()[0];
    let id = a.id;
    let p = a.path.clone().unwrap();
    let b = &s.document().objects()[1];
    let other = b.id;
    let active = Ref::Anchor(other, b.path.as_ref().unwrap().subpaths[0].anchors[0].id);
    s.set_selection(Selection {
        selected: p.subpaths[0]
            .anchors
            .iter()
            .map(|a| Ref::Anchor(id, a.id))
            .collect(),
        active: Some(active),
        edit_scope: [id].into_iter().collect(),
    })
    .unwrap();
    let mut cfg = settings(UtilityKind::Align, UtilityAxis::X);
    s.begin_utility(cfg, 0).unwrap();
    let valid = s.document().clone();
    cfg.reference = UtilityReference::Active;
    assert!(s.preview_utility(cfg).is_err());
    assert_eq!(s.document(), &valid);
    assert!(s.confirm().is_err());
    cfg.reference = UtilityReference::Bounds;
    s.preview_utility(cfg).unwrap();
    s.cancel();
    let plain = SvgDocument::parse(format!(
        "<svg xmlns='{SVG_NS}'><path d='M0 0C10 0 20 -10 30 0C40 10 50 0 60 0'/></svg>"
    ))
    .unwrap();
    let id = plain.objects()[0].id;
    let mut p = plain.objects()[0].path.clone().unwrap();
    p.subpaths[0].anchors[1].incoming = HandleMode::Aligned;
    p.subpaths[0].anchors[1].outgoing = HandleMode::Aligned;
    p.subpaths[0].anchors[1].symmetrical = true;
    let mut s = Session::new(plain.author_geometry(id, &p).unwrap());
    s.set_edit_mode(true).unwrap();
    let a = p.subpaths[0].anchors[1].id;
    s.set_selection(Selection {
        selected: [
            Ref::Handle(id, a, Side::Incoming),
            Ref::Handle(id, a, Side::Outgoing),
        ]
        .into_iter()
        .collect(),
        active: None,
        edit_scope: [id].into_iter().collect(),
    })
    .unwrap();
    let original = s.document().clone();
    let mut cfg = settings(UtilityKind::Random, UtilityAxis::Y);
    cfg.strength = 0.;
    s.begin_utility(cfg, 9).unwrap();
    cfg.strength = 1.;
    assert!(s.preview_utility(cfg).is_err());
    assert_eq!(s.document(), &original);
    assert!(s.confirm().is_err());
    s.cancel();
}
#[test]
fn copy_intended_nonfirst_whole_owner_local_data_and_opaque_source_without_history() {
    let source = format!(
        "<svg xmlns='{SVG_NS}' xmlns:k='urn:keep'><style>path{{stroke:red}}</style><path id='first' d='M0 0L20 0'/><g transform='translate(100 20)' fill='blue'><path id='second' k:opaque='x&amp;y' d='m10 10l20 0 m50 50l10 0'><k:child/></path></g><path id='third' d='M300 0L330 0'/></svg>"
    );
    let mut s = Session::new(SvgDocument::parse(source.clone()).unwrap());
    let ids = s
        .document()
        .objects()
        .iter()
        .map(|o| o.id)
        .collect::<Vec<_>>();
    select(&mut s, vec![Ref::Object(ids[1])], Some(Ref::Object(ids[0])));
    let d = s.copy_selected_path(PathText::LocalData).unwrap();
    assert_eq!(d, "m10 10l20 0 m50 50l10 0");
    let element = s.copy_selected_path(PathText::Element).unwrap();
    assert!(element.starts_with("<path id='second'"));
    assert!(element.contains("k:opaque='x&amp;y'"));
    assert!(element.contains("<k:child/>"));
    assert!(!element.contains("id='first'"));
    select(
        &mut s,
        vec![Ref::Object(ids[0]), Ref::Object(ids[1])],
        Some(Ref::Object(ids[2])),
    );
    assert!(s.copy_selected_path(PathText::LocalData).is_err());
    select(
        &mut s,
        vec![Ref::Object(ids[0]), Ref::Object(ids[1])],
        Some(Ref::Object(ids[1])),
    );
    assert_eq!(s.copy_selected_path(PathText::LocalData).unwrap(), d);
    assert_eq!(s.document().source(), source);
    assert_eq!(s.history_len(), 0);
    assert!(!s.is_dirty());
}

#[test]
fn moved_vector_becomes_free_and_unselected_free_opposite_stays_fixed() {
    let plain = SvgDocument::parse(format!(
        "<svg xmlns='{SVG_NS}'><path d='M0 0C10 0 20 -10 30 0C40 10 50 0 60 0'/></svg>"
    ))
    .unwrap();
    let id = plain.objects()[0].id;
    let mut p = plain.objects()[0].path.clone().unwrap();
    p.subpaths[0].anchors[1].incoming = HandleMode::Vector;
    let a = p.subpaths[0].anchors[1].id;
    let mut s = Session::new(plain.author_geometry(id, &p).unwrap());
    s.set_edit_mode(true).unwrap();
    s.set_selection(Selection {
        selected: [Ref::Handle(id, a, Side::Incoming)].into_iter().collect(),
        active: Some(Ref::Handle(id, a, Side::Outgoing)),
        edit_scope: [id].into_iter().collect(),
    })
    .unwrap();
    let mut cfg = settings(UtilityKind::Align, UtilityAxis::Y);
    cfg.reference = UtilityReference::Active;
    s.begin_utility(cfg, 0).unwrap();
    let q = s.document().object(id).unwrap().path.as_ref().unwrap();
    assert_eq!(q.anchor(a).unwrap().incoming, HandleMode::Free);
    assert_eq!(q.anchor(a).unwrap().outgoing, HandleMode::Free);
    assert_eq!(
        bezziator_core::handles::handle(q, a, Side::Outgoing),
        bezziator_core::handles::handle(&p, a, Side::Outgoing)
    );
    assert_eq!(
        bezziator_core::handles::handle(q, a, Side::Incoming)
            .unwrap()
            .y,
        10.
    );
}
