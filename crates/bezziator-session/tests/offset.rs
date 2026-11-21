use bezziator_core::*;
use bezziator_session::*;
use bezziator_svg::*;
fn setup(body: &str, edit: bool) -> Session {
    let mut s=Session::new(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' xmlns:k='urn:keep' width='500' height='400'>{body}<metadata><k:opaque>unchanged</k:opaque></metadata><rect width='2' height='2'/></svg>")).unwrap());
    if edit {
        s.set_edit_mode(true).unwrap();
    }
    let scope = if edit {
        s.document()
            .objects()
            .iter()
            .filter(|o| o.path.is_some())
            .map(|o| o.id)
            .collect()
    } else {
        Default::default()
    };
    s.set_selection(Selection {
        edit_scope: scope,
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
fn multiobject_curved_compound_and_open_offsets_live_ids_zero_cancel_save_and_history() {
    let mut s = setup(
        "<g transform='translate(220 20) scale(-1.2 .8)' fill='none' stroke='blue'><path id='a' k:note='keep' d='M0 0C0 -55 100 -55 100 0C100 55 0 55 0 0Z M35 -10L35 10L65 10L65 -10Z'/><path id='b' d='M0 120C20 80 80 160 100 120'/></g>",
        false,
    );
    all(&mut s);
    let before = s.document().clone();
    let selected = s.selection().clone();
    s.begin_offset(0., 0.01, false).unwrap();
    let zero = s.document().clone();
    assert_eq!(zero.objects().len(), 4);
    s.preview_offset(3., 0.25, false).unwrap();
    let positive = s.document().clone();
    let refs = s.selection().clone();
    assert!(s.refinement_feedback().unwrap().sampled_deviation <= 0.25);
    s.preview_offset(-2., 0.25, false).unwrap();
    s.preview_offset(0., 0.01, false).unwrap();
    assert_eq!(s.document(), &zero);
    s.preview_offset(3., 0.25, false).unwrap();
    assert_eq!(s.document(), &positive);
    assert_eq!(s.selection(), &refs);
    for o in before.objects() {
        let actual = s.document().object(o.id).unwrap();
        assert_eq!(actual.path, o.path);
        assert_eq!(actual.local_to_document, o.local_to_document);
        assert!(
            s.document()
                .source()
                .contains(&before.source()[before.nodes()[o.node].range.clone()])
        );
    }
    assert!(s.document().source().contains("k:note='keep'"));
    assert!(
        s.document()
            .source()
            .contains("<k:opaque>unchanged</k:opaque>")
    );
    s.cancel();
    assert_eq!(s.document(), &before);
    assert_eq!(s.selection(), &selected);
    assert_eq!(s.history_len(), 0);
    s.begin_offset(0., 0.01, false).unwrap();
    assert!(s.confirm().unwrap());
    assert_eq!(s.history_len(), 1);
    let save = s.save_snapshot().unwrap();
    s.mark_saved(&save).unwrap();
    let reopen = SvgDocument::parse(save.source()).unwrap();
    for o in s.document().objects() {
        if o.has_authoritative_state() {
            assert_eq!(reopen.object(o.id).unwrap().path, o.path);
        }
    }
    s.undo();
    assert_eq!(s.document(), &before);
    assert_eq!(s.selection(), &selected);
    s.redo();
    assert_eq!(s.document().source(), save.source());
    assert!(!s.is_dirty());
}
#[test]
fn closed_single_node_handle_fallback_and_explicit_runs_are_per_owner() {
    let mut s = setup(
        "<path d='M0 0C0 -30 60 -30 60 0L60 60L0 60Z M100 0L140 0L140 40L100 40Z'/><path d='M200 0C210 -20 230 20 240 0L260 0'/>",
        true,
    );
    let a = &s.document().objects()[0];
    let id = a.id;
    let p = a.path.clone().unwrap();
    let b = &s.document().objects()[1];
    let other = b.id;
    let edge = b.path.as_ref().unwrap().subpaths[0].segments[0].id;
    select(
        &mut s,
        vec![
            Ref::Handle(id, p.subpaths[0].anchors[0].id, Side::Outgoing),
            Ref::Anchor(id, p.subpaths[1].anchors[2].id),
            Ref::Segment(other, edge),
        ],
    );
    s.check_offset().unwrap();
    s.begin_offset(2., 0.02, false).unwrap();
    let outputs = s
        .selection()
        .edit_scope
        .difference(&[id, other].into_iter().collect())
        .copied()
        .collect::<Vec<_>>();
    assert_eq!(outputs.len(), 2);
    let copied = outputs
        .iter()
        .map(|id| s.document().object(*id).unwrap().path.as_ref().unwrap())
        .collect::<Vec<_>>();
    assert!(
        copied
            .iter()
            .any(|p| p.subpaths.len() == 2 && p.subpaths.iter().all(|sub| sub.closed))
    );
    assert!(
        copied
            .iter()
            .any(|p| p.subpaths.len() == 1 && !p.subpaths[0].closed)
    );
    s.cancel();
    select(&mut s, vec![Ref::Segment(id, p.subpaths[0].segments[0].id)]);
    s.begin_offset(0., 0.01, false).unwrap();
    let output = s.selection().selected.first().unwrap().object();
    assert!(
        !s.document()
            .object(output)
            .unwrap()
            .path
            .as_ref()
            .unwrap()
            .subpaths[0]
            .closed
    );
}
#[test]
fn optional_cleanup_is_live_and_original_geometry_and_focus_stay_exact() {
    let mut s = setup(
        "<path fill='gray' d='M0 0H160V60H100L85 140H75L60 60H0Z'/>",
        true,
    );
    let id = s.document().objects()[0].id;
    let sub = s.document().objects()[0].path.as_ref().unwrap().subpaths[0].id;
    select(&mut s, vec![Ref::Subpath(id, sub)]);
    s.apply_visibility(VisibilityCommand::ToggleFocus, &[id].into_iter().collect())
        .unwrap();
    select(&mut s, vec![Ref::Object(id)]);
    let original = s.document().object(id).unwrap().clone();
    s.begin_offset(-15., 0.01, false).unwrap();
    let raw = s.document().clone();
    s.preview_offset(-15., 0.01, true).unwrap();
    assert!(s.refinement_feedback().unwrap().removed_loops > 0);
    let clean = s.document().clone();
    s.preview_offset(-15., 0.01, false).unwrap();
    assert_eq!(s.document(), &raw);
    s.preview_offset(-15., 0.01, true).unwrap();
    assert_eq!(s.document(), &clean);
    assert_eq!(s.document().object(id).unwrap(), &original);
    let refs = s.selection().clone();
    s.confirm().unwrap();
    for r in &refs.selected {
        assert!(s.is_ref_visible(*r));
    }
    s.undo();
    s.redo();
    assert_eq!(s.document(), &clean);
    assert_eq!(s.selection(), &refs);
}
#[test]
fn all_target_failure_keeps_last_finite_preview_and_blocks_confirm() {
    let mut s = setup(
        "<path d='M0 0L100 0L100 100L0 100Z M40 40L40 60L60 60L60 40Z'/><path d='M200 0L240 0'/>",
        false,
    );
    all(&mut s);
    let original = s.document().clone();
    s.begin_offset(0., 0.01, false).unwrap();
    let valid = s.document().clone();
    assert!(s.preview_offset(-25., 0.01, true).is_err());
    assert_eq!(s.document(), &valid);
    assert!(s.confirm().is_err());
    assert!(s.preview_offset(f64::NAN, 0.01, false).is_err());
    assert_eq!(s.document(), &valid);
    assert!(s.preview_offset(1., 0., false).is_err());
    s.preview_offset(1., 0.01, false).unwrap();
    s.cancel();
    assert_eq!(s.document(), &original);
    assert_eq!(s.history_len(), 0);
    let mut s = setup(
        "<path d='M0 0L30 0'/><path d='M100 0Q120 20 140 0'/>",
        false,
    );
    all(&mut s);
    let before = s.document().clone();
    assert!(s.begin_offset(1., 0.01, false).is_err());
    assert!(!s.operation_active());
    assert_eq!(s.document(), &before);
}

#[test]
fn repeated_offset_request_reuses_preview_and_failed_request_retains_exact_state() {
    let mut s = setup("<path d='M0 0L100 0L100 100L0 100Z'/>", false);
    all(&mut s);
    s.begin_offset(0., 0.25, false).unwrap();
    let neutral = s.document().clone();
    let pointer = s.document() as *const SvgDocument;
    s.preview_offset(0., 0.25, false).unwrap();
    assert_eq!(s.document() as *const SvgDocument, pointer);
    s.preview_offset(2., 0.25, false).unwrap();
    let positive = s.document().clone();
    let pointer = s.document() as *const SvgDocument;
    let selected = s.selection().clone();
    s.preview_offset(2., 0.25, false).unwrap();
    assert_eq!(s.document() as *const SvgDocument, pointer);
    s.invalidate_preview(Error("Incomplete numeric exponent".into()));
    assert!(!s.refinement_feedback().unwrap().valid);
    s.preview_offset(2., 0.25, false).unwrap();
    assert!(s.refinement_feedback().unwrap().valid);
    assert_eq!(s.document() as *const SvgDocument, pointer);
    let error = s.preview_offset(1., 0., false).unwrap_err();
    assert_eq!(s.preview_offset(1., 0., false).unwrap_err(), error);
    assert_eq!(s.document(), &positive);
    assert!(s.confirm().is_err());
    s.preview_offset(2., 0.25, false).unwrap();
    assert_eq!(s.selection(), &selected);
    s.preview_offset(0., 0.25, false).unwrap();
    assert_eq!(s.document(), &neutral);
    assert!(s.confirm().unwrap());
    assert_eq!(s.history_len(), 1);
    s.undo();
    assert_eq!(s.document().objects().len(), 1);
}

#[test]
fn many_short_straight_segments_offset_without_slide_sampling_expansion() {
    let mut d = String::new();
    for i in 0..512 {
        let t = std::f64::consts::TAU * i as f64 / 512.;
        let r = 100. + 3. * (7. * t).sin();
        d.push_str(&format!(
            "{}{} {}",
            if i == 0 { "M" } else { "L" },
            150. + r * t.cos(),
            150. + r * t.sin()
        ));
    }
    d.push('Z');
    for edit in [false, true] {
        let mut s = setup(&format!("<path d='{d}'/>"), edit);
        let id = s.document().objects()[0].id;
        let sub = s
            .document()
            .object(id)
            .unwrap()
            .path
            .as_ref()
            .unwrap()
            .subpaths[0]
            .id;
        select(
            &mut s,
            vec![if edit {
                Ref::Subpath(id, sub)
            } else {
                Ref::Object(id)
            }],
        );
        let original = s.document().clone();
        s.begin_offset(0., 0.25, false).unwrap();
        let zero = s.document().clone();
        s.preview_offset(1., 0.25, false).unwrap();
        let positive = s.document().clone();
        s.preview_offset(-1., 0.25, false).unwrap();
        s.preview_offset(1., 0.25, false).unwrap();
        assert_eq!(s.document(), &positive);
        assert_eq!(s.document().object(id), original.object(id));
        s.preview_offset(0., 0.25, false).unwrap();
        assert_eq!(s.document(), &zero);
        s.cancel();
        assert_eq!(s.document(), &original);
        assert_eq!(s.history_len(), 0);
    }
}

#[test]
fn many_short_cubic_wave_offsets_in_both_modes_and_revisits_commit_once() {
    let svg = include_str!("../../../fixtures/editing/inset-wave-128.svg");
    for edit in [false, true] {
        let doc = SvgDocument::parse(svg).unwrap();
        let id = doc.objects()[0].id;
        let sub = doc.objects()[0].path.as_ref().unwrap().subpaths[0].id;
        let mut s = Session::new(doc);
        s.set_edit_mode(edit).unwrap();
        s.set_selection(Selection {
            selected: [if edit {
                Ref::Subpath(id, sub)
            } else {
                Ref::Object(id)
            }]
            .into_iter()
            .collect(),
            edit_scope: if edit {
                [id].into_iter().collect()
            } else {
                Default::default()
            },
            ..Default::default()
        })
        .unwrap();
        let before = s.document().clone();
        let selected = s.selection().clone();
        s.begin_offset(0., 0.25, false).unwrap();
        let zero = s.document().clone();
        s.preview_offset(10., 0.25, false).unwrap();
        assert!(s.refinement_feedback().unwrap().sampled_deviation <= 0.25);
        let positive = s.document().clone();
        let refs = s.selection().clone();
        s.preview_offset(-5., 0.25, false).unwrap();
        s.preview_offset(0., 0.25, false).unwrap();
        assert_eq!(s.document(), &zero);
        s.preview_offset(10., 0.25, false).unwrap();
        assert_eq!(s.document(), &positive);
        assert_eq!(s.selection(), &refs);
        assert_eq!(s.document().object(id), before.object(id));
        assert!(s.confirm().unwrap());
        assert_eq!(s.history_len(), 1);
        s.undo();
        assert_eq!(s.document(), &before);
        assert_eq!(s.selection(), &selected);
        s.redo();
        assert_eq!(s.document(), &positive);
        let saved = s.save_snapshot().unwrap();
        let reopened = SvgDocument::parse(saved.source()).unwrap();
        for o in s.document().objects() {
            assert_eq!(reopened.object(o.id).unwrap().path, o.path);
        }
    }
}

#[test]
fn whole_curve_compound_previews_keep_four_spans_per_contour_and_atomic_lifecycle() {
    let body = "<g transform='translate(220 180) scale(-1.2 1.2)'><path id='curves' fill-rule='evenodd' d='M100 0C100 55.228474983 55.228474983 100 0 100C-55.228474983 100 -100 55.228474983 -100 0C-100 -55.228474983 -55.228474983 -100 0 -100C55.228474983 -100 100 -55.228474983 100 0Z M30 0C30 16.568542495 16.568542495 30 0 30C-16.568542495 30 -30 16.568542495 -30 0C-30 -16.568542495 -16.568542495 -30 0 -30C16.568542495 -30 30 -16.568542495 30 0Z'/></g>";
    for edit in [false, true] {
        let mut s = setup(body, edit);
        all(&mut s);
        let before = s.document().clone();
        let selected = s.selection().clone();
        let owner = before.objects()[0].id;
        s.begin_offset(0., 0.25, false).unwrap();
        let zero = s.document().clone();
        s.preview_offset(10., 0.25, false).unwrap();
        let positive = s.document().clone();
        let refs = s.selection().clone();
        let copied = positive.objects().iter().find(|o| o.id != owner).unwrap();
        assert_eq!(
            copied.local_to_document,
            before.objects()[0].local_to_document
        );
        for sub in &copied.path.as_ref().unwrap().subpaths {
            assert_eq!(sub.segments.len(), 4);
            assert_eq!(sub.anchors.len(), 4);
            assert!(sub.closed);
        }
        assert!(s.preview_offset(40., 0.25, true).is_err());
        assert_eq!(s.document(), &positive);
        assert!(s.confirm().is_err());
        assert!(s.save_snapshot().is_err());
        s.preview_offset(-5., 0.25, false).unwrap();
        s.preview_offset(0., 0.25, false).unwrap();
        assert_eq!(s.document(), &zero);
        s.preview_offset(10., 0.25, false).unwrap();
        assert_eq!(s.document(), &positive);
        assert_eq!(s.selection(), &refs);
        assert_eq!(s.document().object(owner), before.object(owner));
        s.cancel();
        assert_eq!(s.document(), &before);
        assert_eq!(s.selection(), &selected);
        assert_eq!(s.history_len(), 0);
        s.begin_offset(10., 0.25, false).unwrap();
        assert!(s.confirm().unwrap());
        assert_eq!(s.history_len(), 1);
        let saved = s.save_snapshot().unwrap();
        let reopened = SvgDocument::parse(saved.source()).unwrap();
        for o in s.document().objects() {
            assert_eq!(reopened.object(o.id).unwrap().path, o.path);
        }
        s.undo();
        assert_eq!(s.document(), &before);
        s.redo();
        assert_eq!(s.document().source(), saved.source());
    }
}

#[test]
fn dissolve_curved_crossings_is_live_stable_and_atomic_in_object_and_edit_modes() {
    let body = "<path id='rounded' k:note='keep' d='M329 411C541 357 826 344 832 522C838 699 771 897 562 869C354 840 250 839 228 696C207 553 118 465 329 411Z'/>";
    for edit in [false, true] {
        let mut s = setup(body, edit);
        let owner = s.document().objects()[0].id;
        let sub = s.document().objects()[0].path.as_ref().unwrap().subpaths[0].id;
        select(
            &mut s,
            vec![if edit {
                Ref::Subpath(owner, sub)
            } else {
                Ref::Object(owner)
            }],
        );
        let before = s.document().clone();
        let selected = s.selection().clone();
        s.begin_offset(-8., 0.25, false).unwrap();
        s.preview_offset(-80., 0.25, false).unwrap();
        let raw = s.document().clone();
        let raw_refs = s.selection().clone();
        assert_eq!(s.refinement_feedback().unwrap().removed_loops, 0);
        assert!(s.preview_offset(f64::NAN, 0.25, false).is_err());
        assert_eq!(s.document(), &raw);
        assert!(s.confirm().is_err());
        assert!(s.save_snapshot().is_err());
        s.preview_offset(-80., 0.25, true).unwrap();
        let dissolved = s.document().clone();
        let refs = s.selection().clone();
        assert!(s.refinement_feedback().unwrap().removed_loops > 0);
        assert!(s.refinement_feedback().unwrap().sampled_deviation <= 0.25);
        let copy = dissolved.objects().iter().find(|o| o.id != owner).unwrap();
        let sub = &copy.path.as_ref().unwrap().subpaths[0];
        assert!(sub.closed);
        assert!(sub.anchors.iter().all(|a| a.incoming == HandleMode::Free
            && a.outgoing == HandleMode::Free
            && !a.symmetrical));
        assert_eq!(dissolved.object(owner), before.object(owner));
        assert!(dissolved.source().contains("k:note='keep'"));
        assert!(
            dissolved
                .source()
                .contains("<k:opaque>unchanged</k:opaque>")
        );
        s.preview_offset(-60., 0.25, true).unwrap();
        s.preview_offset(-80., 0.25, true).unwrap();
        assert_eq!(s.document(), &dissolved);
        assert_eq!(s.selection(), &refs);
        s.preview_offset(-80., 0.25, false).unwrap();
        assert_eq!(s.document(), &raw);
        assert_eq!(s.selection(), &raw_refs);
        s.preview_offset(-80., 0.25, true).unwrap();
        assert_eq!(s.document(), &dissolved);
        s.preview_offset(0., 0.25, true).unwrap();
        let zero = s.document().clone();
        s.preview_offset(0., 0.25, false).unwrap();
        assert_eq!(s.document(), &zero);
        s.cancel();
        assert_eq!(s.document(), &before);
        assert_eq!(s.selection(), &selected);
        assert_eq!(s.history_len(), 0);
        s.begin_offset(-80., 0.25, true).unwrap();
        assert!(s.confirm().unwrap());
        assert_eq!(s.history_len(), 1);
        let saved = s.save_snapshot().unwrap();
        s.mark_saved(&saved).unwrap();
        let reopened = SvgDocument::parse(saved.source()).unwrap();
        for o in s.document().objects() {
            assert_eq!(reopened.object(o.id).unwrap().path, o.path);
        }
        s.undo();
        assert_eq!(s.document(), &before);
        assert_eq!(s.selection(), &selected);
        s.redo();
        assert_eq!(s.document().source(), saved.source());
        assert!(!s.is_dirty());
    }
}

#[test]
fn raw_output_collisions_and_reversed_edges_are_saved_with_one_atomic_history() {
    let body = "<path id='raw' k:note='keep' d='M0 0H100V100H0Z M110 0H210V100H110Z'/>";
    for edit in [false, true] {
        let mut s = setup(body, edit);
        all(&mut s);
        let before = s.document().clone();
        let selected = s.selection().clone();
        let owner = before.objects()[0].id;
        s.begin_offset(0., 0.25, false).unwrap();
        let zero = s.document().clone();
        s.preview_offset(10., 0.25, false).unwrap();
        let raw = s.document().clone();
        let refs = s.selection().clone();
        assert_eq!(s.refinement_feedback().unwrap().removed_loops, 0);
        assert!(s.preview_offset(10., 0.25, true).is_err());
        assert_eq!(s.document(), &raw);
        assert!(s.confirm().is_err());
        s.preview_offset(-60., 0.25, false).unwrap();
        let output = s
            .document()
            .objects()
            .iter()
            .find(|o| o.id != owner)
            .unwrap();
        assert!(
            output
                .path
                .as_ref()
                .unwrap()
                .subpaths
                .iter()
                .all(|s| s.closed && s.segments.len() == 4)
        );
        s.preview_offset(0., 0.25, false).unwrap();
        assert_eq!(s.document(), &zero);
        s.preview_offset(10., 0.25, false).unwrap();
        assert_eq!(s.document(), &raw);
        assert_eq!(s.selection(), &refs);
        assert_eq!(s.document().object(owner), before.object(owner));
        s.cancel();
        assert_eq!(s.document(), &before);
        assert_eq!(s.selection(), &selected);
        assert_eq!(s.history_len(), 0);
        s.begin_offset(10., 0.25, false).unwrap();
        assert!(s.confirm().unwrap());
        assert_eq!(s.history_len(), 1);
        let saved = s.save_snapshot().unwrap();
        s.mark_saved(&saved).unwrap();
        let reopened = SvgDocument::parse(saved.source()).unwrap();
        for o in s.document().objects() {
            assert_eq!(reopened.object(o.id).unwrap().path, o.path);
        }
        assert!(saved.source().contains("k:note='keep'"));
        assert!(saved.source().contains("<k:opaque>unchanged</k:opaque>"));
        s.undo();
        assert_eq!(s.document(), &before);
        assert_eq!(s.selection(), &selected);
        s.redo();
        assert_eq!(s.document().source(), saved.source());
        assert!(!s.is_dirty());
    }
}

#[test]
fn dissolved_islands_and_left_owned_hole_keep_distinct_slots_and_one_svg_transaction() {
    let body = "<path id='islands' k:note='keep' d='M0 0L400 -20L390 130L600 170L630 -10L1000 0L1020 410L620 400L590 230L400 270L410 400L-10 390Z M180 150L180 210L240 210L240 150Z'/>";
    for edit in [false, true] {
        let mut s = setup(body, edit);
        all(&mut s);
        let before = s.document().clone();
        let selected = s.selection().clone();
        let owner = before.objects()[0].id;
        s.begin_offset(0., 0.25, true).unwrap();
        let zero = s.document().clone();
        s.preview_offset(-60., 0.25, true).unwrap();
        let islands = s.document().clone();
        let refs = s.selection().clone();
        let copy = islands.objects().iter().find(|o| o.id != owner).unwrap();
        let parts = &copy.path.as_ref().unwrap().subpaths;
        assert_eq!(parts.len(), 3);
        assert!(parts.iter().all(|s| s.closed));
        assert_eq!(
            parts
                .iter()
                .map(|s| s.id)
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            3
        );
        let nodes = parts
            .iter()
            .flat_map(|s| s.anchors.iter().map(|a| a.id))
            .collect::<Vec<_>>();
        assert_eq!(
            nodes
                .iter()
                .copied()
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            nodes.len()
        );
        assert_eq!(islands.object(owner), before.object(owner));
        s.preview_offset(-10., 0.25, true).unwrap();
        assert_eq!(
            s.document()
                .objects()
                .iter()
                .find(|o| o.id != owner)
                .unwrap()
                .path
                .as_ref()
                .unwrap()
                .subpaths
                .len(),
            2
        );
        s.preview_offset(-60., 0.25, false).unwrap();
        assert_eq!(
            s.document()
                .objects()
                .iter()
                .find(|o| o.id != owner)
                .unwrap()
                .path
                .as_ref()
                .unwrap()
                .subpaths
                .len(),
            2
        );
        s.preview_offset(0., 0.25, false).unwrap();
        assert_eq!(s.document(), &zero);
        s.preview_offset(-60., 0.25, true).unwrap();
        assert_eq!(s.document(), &islands);
        assert_eq!(s.selection(), &refs);
        assert!(s.save_snapshot().is_err());
        s.cancel();
        assert_eq!(s.document(), &before);
        assert_eq!(s.selection(), &selected);
        assert_eq!(s.history_len(), 0);
        s.begin_offset(-60., 0.25, true).unwrap();
        assert!(s.confirm().unwrap());
        assert_eq!(s.history_len(), 1);
        let save = s.save_snapshot().unwrap();
        s.mark_saved(&save).unwrap();
        let reopen = SvgDocument::parse(save.source()).unwrap();
        for o in s.document().objects() {
            assert_eq!(reopen.object(o.id).unwrap().path, o.path);
        }
        assert!(save.source().contains("k:note='keep'"));
        assert!(save.source().contains("<k:opaque>unchanged</k:opaque>"));
        s.undo();
        assert_eq!(s.document(), &before);
        assert_eq!(s.selection(), &selected);
        s.redo();
        assert_eq!(s.document().source(), save.source());
        assert!(!s.is_dirty());
    }
}

#[test]
fn curved_large_inset_routing_keeps_both_islands_through_save_cancel_and_revisits() {
    for edit in [false, true] {
        let doc = SvgDocument::parse(include_str!(
            "../../../fixtures/editing/inset-islands-rounded.svg"
        ))
        .unwrap();
        let owner = doc.objects()[0].id;
        let sub = doc.objects()[0].path.as_ref().unwrap().subpaths[0].id;
        let mut s = Session::new(doc);
        s.set_edit_mode(edit).unwrap();
        s.set_selection(Selection {
            selected: [if edit {
                Ref::Subpath(owner, sub)
            } else {
                Ref::Object(owner)
            }]
            .into_iter()
            .collect(),
            edit_scope: if edit {
                [owner].into_iter().collect()
            } else {
                Default::default()
            },
            ..Default::default()
        })
        .unwrap();
        let before = s.document().clone();
        let selected = s.selection().clone();
        s.begin_offset(-60., 0.25, true).unwrap();
        s.preview_offset(-148.761, 0.25, true).unwrap();
        let large = s.document().clone();
        let refs = s.selection().clone();
        assert_eq!(
            large
                .objects()
                .iter()
                .find(|o| o.id != owner)
                .unwrap()
                .path
                .as_ref()
                .unwrap()
                .subpaths
                .len(),
            2
        );
        assert_eq!(large.object(owner), before.object(owner));
        s.preview_offset(-62.136, 0.25, true).unwrap();
        s.preview_offset(-60., 0.25, false).unwrap();
        s.preview_offset(-148.761, 0.25, true).unwrap();
        assert_eq!(s.document(), &large);
        assert_eq!(s.selection(), &refs);
        s.cancel();
        assert_eq!(s.document(), &before);
        assert_eq!(s.selection(), &selected);
        assert_eq!(s.history_len(), 0);
        s.begin_offset(-148.761, 0.25, true).unwrap();
        assert!(s.confirm().unwrap());
        assert_eq!(s.history_len(), 1);
        let save = s.save_snapshot().unwrap();
        s.mark_saved(&save).unwrap();
        let reopened = SvgDocument::parse(save.source()).unwrap();
        for o in s.document().objects() {
            assert_eq!(reopened.object(o.id).unwrap().path, o.path);
        }
        s.undo();
        assert_eq!(s.document(), &before);
        s.redo();
        assert_eq!(s.document().source(), save.source());
        assert!(!s.is_dirty());
    }
}

#[test]
fn concave_outset_dissolution_keeps_stable_preview_cancel_and_saved_history() {
    for edit in [false, true] {
        let doc = SvgDocument::parse(include_str!("../../../fixtures/editing/outset-concave.svg"))
            .unwrap();
        let owner = doc.objects()[0].id;
        let sub = doc.objects()[0].path.as_ref().unwrap().subpaths[0].id;
        let mut s = Session::new(doc);
        s.set_edit_mode(edit).unwrap();
        s.set_selection(Selection {
            selected: [if edit {
                Ref::Subpath(owner, sub)
            } else {
                Ref::Object(owner)
            }]
            .into_iter()
            .collect(),
            edit_scope: if edit {
                [owner].into_iter().collect()
            } else {
                Default::default()
            },
            ..Default::default()
        })
        .unwrap();
        let before = s.document().clone();
        let selected = s.selection().clone();
        s.begin_offset(0., 0.25, true).unwrap();
        let zero = s.document().clone();
        s.preview_offset(47.725, 0.25, true).unwrap();
        let large = s.document().clone();
        let refs = s.selection().clone();
        assert_eq!(
            large
                .objects()
                .iter()
                .find(|o| o.id != owner)
                .unwrap()
                .path
                .as_ref()
                .unwrap()
                .subpaths
                .len(),
            1
        );
        assert_eq!(large.object(owner), before.object(owner));
        assert!(s.preview_offset(31.24105474009, 0.25, true).is_err());
        assert_eq!(s.document(), &large);
        assert_eq!(s.selection(), &refs);
        s.preview_offset(0., 0.25, true).unwrap();
        assert_eq!(s.document(), &zero);
        s.preview_offset(31.25, 0.25, true).unwrap();
        s.preview_offset(20., 0.25, false).unwrap();
        s.preview_offset(47.725, 0.25, true).unwrap();
        assert_eq!(s.document(), &large);
        assert_eq!(s.selection(), &refs);
        s.cancel();
        assert_eq!(s.document(), &before);
        assert_eq!(s.selection(), &selected);
        assert_eq!(s.history_len(), 0);
        s.begin_offset(47.725, 0.25, true).unwrap();
        assert!(s.confirm().unwrap());
        assert_eq!(s.history_len(), 1);
        let save = s.save_snapshot().unwrap();
        s.mark_saved(&save).unwrap();
        let reopened = SvgDocument::parse(save.source()).unwrap();
        for o in s.document().objects() {
            assert_eq!(reopened.object(o.id).unwrap().path, o.path);
        }
        s.undo();
        assert_eq!(s.document(), &before);
        s.redo();
        assert_eq!(s.document().source(), save.source());
        assert!(!s.is_dirty());
    }
}

#[test]
fn open_inward_join_keeps_endpoints_slots_cancel_and_saved_history() {
    for edit in [false, true] {
        let doc = SvgDocument::parse(include_str!(
            "../../../fixtures/editing/offset-open-concave.svg"
        ))
        .unwrap();
        let owner = doc.objects()[0].id;
        let sub = doc.objects()[0].path.as_ref().unwrap().subpaths[0].id;
        let mut s = Session::new(doc);
        s.set_edit_mode(edit).unwrap();
        s.set_selection(Selection {
            selected: [if edit {
                Ref::Subpath(owner, sub)
            } else {
                Ref::Object(owner)
            }]
            .into_iter()
            .collect(),
            edit_scope: if edit {
                [owner].into_iter().collect()
            } else {
                Default::default()
            },
            ..Default::default()
        })
        .unwrap();
        let before = s.document().clone();
        let selected = s.selection().clone();
        s.begin_offset(0., 0.24, true).unwrap();
        let zero = s.document().clone();
        s.preview_offset(14.828, 0.24, true).unwrap();
        let large = s.document().clone();
        let refs = s.selection().clone();
        assert_eq!(
            large
                .objects()
                .iter()
                .find(|o| o.id != owner)
                .unwrap()
                .path
                .as_ref()
                .unwrap()
                .subpaths
                .len(),
            1
        );
        assert_eq!(large.object(owner), before.object(owner));
        let copy = large
            .objects()
            .iter()
            .find(|o| o.id != owner)
            .unwrap()
            .path
            .as_ref()
            .unwrap();
        assert!(!copy.subpaths[0].closed);
        assert_eq!(copy.subpaths[0].segments.len(), 5);
        s.preview_offset(0., 0.24, true).unwrap();
        assert_eq!(s.document(), &zero);
        s.preview_offset(5., 0.24, true).unwrap();
        s.preview_offset(14.828, 0.24, false).unwrap();
        let raw = s.document().clone();
        s.preview_offset(20., 0.24, true).unwrap();
        s.preview_offset(14.828, 0.24, false).unwrap();
        assert_eq!(s.document(), &raw);
        s.preview_offset(14.828, 0.24, true).unwrap();
        assert_eq!(s.document(), &large);
        assert_eq!(s.selection(), &refs);
        s.cancel();
        assert_eq!(s.document(), &before);
        assert_eq!(s.selection(), &selected);
        assert_eq!(s.history_len(), 0);
        s.begin_offset(14.828, 0.24, true).unwrap();
        assert!(s.confirm().unwrap());
        assert_eq!(s.history_len(), 1);
        let save = s.save_snapshot().unwrap();
        s.mark_saved(&save).unwrap();
        let reopened = SvgDocument::parse(save.source()).unwrap();
        for o in s.document().objects() {
            assert_eq!(reopened.object(o.id).unwrap().path, o.path);
        }
        s.undo();
        assert_eq!(s.document(), &before);
        s.redo();
        assert_eq!(s.document().source(), save.source());
        assert!(!s.is_dirty());
    }
}
