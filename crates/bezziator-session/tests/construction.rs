use bezziator_core::*;
use bezziator_session::{editing::*, *};
use bezziator_svg::*;
use std::collections::BTreeSet;
fn setup() -> Session {
    let mut s=Session::new(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' xmlns:k='urn:keep' width='300' height='200'><g transform='translate(40 50) scale(-2 .5)' stroke='red' fill='none'><path id='a' k:note='exact' d='M0 0C10 -10 20 10 30 0C40 -10 50 10 60 0 M0 50L30 50'/><path id='b' d='M100 0C110 -10 120 10 130 0'/></g><metadata><k:payload>keep</k:payload></metadata></svg>")).unwrap());
    s.set_edit_mode(true).unwrap();
    let scope = s.document().objects().iter().map(|o| o.id).collect();
    s.set_selection(Selection {
        edit_scope: scope,
        ..Default::default()
    })
    .unwrap();
    s
}
fn all(s: &mut Session) {
    let mut refs = BTreeSet::new();
    for o in s.document().objects() {
        let p = o.path.as_ref().unwrap();
        for sub in &p.subpaths {
            for a in &sub.anchors {
                refs.insert(Ref::Anchor(o.id, a.id));
                for side in [Side::Incoming, Side::Outgoing] {
                    if handles::handle(p, a.id, side).is_some() {
                        refs.insert(Ref::Handle(o.id, a.id, side));
                    }
                }
            }
        }
    }
    let active = refs.iter().last().copied();
    s.set_selection(Selection {
        selected: refs,
        active,
        edit_scope: s.selection().edit_scope.clone(),
    })
    .unwrap();
}
fn unchanged_bases(
    seed: &SvgDocument,
    after: &SvgDocument,
    moving: &BTreeSet<Ref>,
    original: &SvgDocument,
) {
    for o in original.objects() {
        assert_eq!(after.object(o.id).unwrap().path, o.path);
    }
    for o in seed
        .objects()
        .iter()
        .filter(|o| !original.objects().iter().any(|p| p.id == o.id))
    {
        let p = o.path.as_ref().unwrap();
        let q = after.object(o.id).unwrap().path.as_ref().unwrap();
        for sub in &p.subpaths {
            for a in &sub.anchors {
                if !moving.contains(&Ref::Anchor(o.id, a.id)) {
                    assert_eq!(q.anchor(a.id), Some(a));
                }
            }
            for edge in &sub.segments {
                if !moving.contains(&Ref::Anchor(o.id, edge.start))
                    && !moving.contains(&Ref::Anchor(o.id, edge.end))
                {
                    assert_eq!(q.segment(edge.id), Some(edge));
                }
            }
        }
    }
}
#[test]
fn multiobject_strips_move_only_new_rails_even_with_proportional_enabled() {
    let mut s = setup();
    all(&mut s);
    let before = s.document().clone();
    let selection = s.selection().clone();
    let active = selection.active.unwrap();
    let active_o = before.object(active.object()).unwrap();
    let source_a = match active {
        Ref::Anchor(_, a) | Ref::Handle(_, a, _) => a,
        _ => panic!(),
    };
    let active_point = active_o
        .local_to_document
        .point(
            active_o
                .path
                .as_ref()
                .unwrap()
                .anchor(source_a)
                .unwrap()
                .point,
        )
        .unwrap();
    s.begin_construction(ExtrusionKind::Chains).unwrap();
    assert_eq!(s.document().objects().len(), 4);
    assert_eq!(s.selection().selected.len(), 7);
    assert_eq!(s.selection().edit_scope.len(), 4);
    assert!(!s.has_proportional_seeds().unwrap());
    assert!(s.check_anchor_move_constraint().is_err());
    assert!(s.check_handle_move_constraint().is_err());
    let Ref::Anchor(active_id, new_a) = s.selection().active.unwrap() else {
        panic!()
    };
    let active_o = s.document().object(active_id).unwrap();
    assert_eq!(
        active_o
            .local_to_document
            .point(active_o.path.as_ref().unwrap().anchor(new_a).unwrap().point)
            .unwrap(),
        active_point
    );
    let seed = s.document().clone();
    let moving = s.selection().selected.clone();
    let mut settings = EditSettings {
        proportional: true,
        radius: 1e6,
        ..Default::default()
    };
    s.preview_edit(Motion::Move { x: 12., y: -7. }, &settings)
        .unwrap();
    unchanged_bases(&seed, s.document(), &moving, &before);
    for r in &moving {
        let Ref::Anchor(id, a) = *r else { panic!() };
        let p = seed.object(id).unwrap();
        let q = s.document().object(id).unwrap();
        let a0 = p
            .local_to_document
            .point(p.path.as_ref().unwrap().anchor(a).unwrap().point)
            .unwrap();
        let a1 = q
            .local_to_document
            .point(q.path.as_ref().unwrap().anchor(a).unwrap().point)
            .unwrap();
        assert!((a1.x - a0.x - 12.).abs() < 1e-10 && (a1.y - a0.y + 7.).abs() < 1e-10)
    }
    let valid = s.document().clone();
    settings.anchor_move_constraint = AnchorMoveConstraint::CurveSlide;
    assert!(
        s.preview_edit(Motion::Move { x: 20., y: 0. }, &settings)
            .is_err()
    );
    assert_eq!(s.document(), &valid);
    assert!(s.confirm().is_err());
    settings.anchor_move_constraint = AnchorMoveConstraint::Free;
    s.preview_edit(Motion::Move { x: 12., y: -7. }, &settings)
        .unwrap();
    s.confirm().unwrap();
    assert_eq!(s.history_len(), 1);
    assert!(!s.construction_move_active());
    let ticket = s.save_snapshot().unwrap();
    s.mark_saved(&ticket).unwrap();
    let reopen = SvgDocument::parse(ticket.source()).unwrap();
    for o in s.document().objects() {
        assert_eq!(reopen.object(o.id).unwrap().path, o.path);
        assert_eq!(
            reopen.object(o.id).unwrap().local_to_document,
            o.local_to_document
        )
    }
    assert!(ticket.source().contains("k:payload>keep"));
    s.undo();
    assert_eq!(s.document(), &before);
    assert_eq!(s.selection(), &selection);
    s.redo();
    assert!(!s.is_dirty());
}
#[test]
fn nodes_as_lines_zero_confirm_cancel_allocator_and_pending_redo() {
    let mut s = setup();
    all(&mut s);
    let before = s.document().clone();
    let selection = s.selection().clone();
    s.begin_construction(ExtrusionKind::NodeLines).unwrap();
    let created = s.document().clone();
    let refs = s.selection().clone();
    assert_eq!(refs.selected.len(), 7);
    for o in created
        .objects()
        .iter()
        .filter(|o| !before.objects().iter().any(|p| p.id == o.id))
    {
        for sub in &o.path.as_ref().unwrap().subpaths {
            assert_eq!(sub.anchors.len(), 2);
            assert_eq!(sub.anchors[0].point, sub.anchors[1].point);
            assert!(
                sub.anchors
                    .iter()
                    .all(|a| a.incoming == HandleMode::Vector && a.outgoing == HandleMode::Vector)
            );
        }
    }
    s.preview_edit(Motion::Move { x: 0., y: 0. }, &EditSettings::default())
        .unwrap();
    assert_eq!(s.document(), &created);
    s.confirm().unwrap();
    assert_eq!(s.history_len(), 1);
    s.undo();
    assert_eq!(s.document(), &before);
    s.begin_construction(ExtrusionKind::NodeLines).unwrap();
    assert_eq!(s.selection(), &refs);
    s.preview_transform(Transform::Move { x: 5., y: 10. })
        .unwrap();
    unchanged_bases(&created, s.document(), &refs.selected, &before);
    s.cancel();
    assert_eq!(s.document(), &before);
    assert_eq!(s.selection(), &selection);
    assert!(s.can_redo());
    s.redo();
    assert_eq!(s.document(), &created);
}
#[test]
fn full_closed_cycle_has_fixed_complete_base_and_opposite_complete_moving_contour() {
    let mut s=Session::new(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path id='ring' fill-rule='evenodd' d='M0 0C10 -10 20 -10 30 0 L30 30 L0 30 Z'/></svg>")).unwrap());
    s.set_edit_mode(true).unwrap();
    let o = &s.document().objects()[0];
    let id = o.id;
    let sid = o.path.as_ref().unwrap().subpaths[0].id;
    s.set_selection(Selection {
        selected: BTreeSet::from([Ref::Subpath(id, sid)]),
        active: Some(Ref::Subpath(id, sid)),
        edit_scope: BTreeSet::from([id]),
    })
    .unwrap();
    let source = s.document().clone();
    s.begin_construction(ExtrusionKind::Chains).unwrap();
    let seed = s.document().clone();
    let moving = s.selection().selected.clone();
    let new = s.document().objects().iter().find(|o| o.id != id).unwrap();
    assert_eq!(new.path.as_ref().unwrap().subpaths.len(), 2);
    assert!(
        new.path
            .as_ref()
            .unwrap()
            .subpaths
            .iter()
            .all(|s| s.closed && s.anchors.len() == 4 && s.segments.len() == 4)
    );
    s.preview_transform(Transform::Move { x: 20., y: 10. })
        .unwrap();
    unchanged_bases(&seed, s.document(), &moving, &source);
    s.confirm().unwrap();
    let copy = s.document().objects().iter().find(|o| o.id != id).unwrap();
    assert_eq!(copy.fill_rule, "evenodd");
    let loaded = SvgDocument::parse(s.document().source()).unwrap();
    assert_eq!(loaded.object(copy.id).unwrap().path, copy.path);
}
#[test]
fn generated_and_symmetrical_source_modes_do_not_move_fixed_curve_rail() {
    let mut s = Session::new(
        SvgDocument::parse(format!(
            "<svg xmlns='{SVG_NS}'><path d='M0 0C10 0 20 0 30 0C40 0 50 0 60 0C70 0 80 0 90 0'/></svg>"
        ))
        .unwrap(),
    );
    s.set_edit_mode(true).unwrap();
    let id = s.document().objects()[0].id;
    let nodes = s.document().objects()[0].path.as_ref().unwrap().subpaths[0]
        .anchors
        .iter()
        .map(|a| a.id)
        .collect::<Vec<_>>();
    s.set_selection(Selection {
        selected: nodes.iter().map(|a| Ref::Anchor(id, *a)).collect(),
        active: None,
        edit_scope: BTreeSet::from([id]),
    })
    .unwrap();
    s.set_handle_mode(HandleMode::Automatic, false).unwrap();
    s.set_selection(Selection {
        selected: BTreeSet::from([Ref::Anchor(id, nodes[1])]),
        active: Some(Ref::Anchor(id, nodes[1])),
        edit_scope: BTreeSet::from([id]),
    })
    .unwrap();
    s.set_handle_mode(HandleMode::Aligned, true).unwrap();
    all(&mut s);
    let source = s.document().clone();
    s.begin_construction(ExtrusionKind::Chains).unwrap();
    let seed = s.document().clone();
    let moving = s.selection().selected.clone();
    s.preview_edit(Motion::Move { x: 0., y: 20. }, &EditSettings::default())
        .unwrap();
    unchanged_bases(&seed, s.document(), &moving, &source);
    s.confirm().unwrap();
    assert_eq!(s.history_len(), 3);
}
#[test]
fn unsupported_chain_or_uncovered_handle_late_failure_is_atomic() {
    let mut s = Session::new(
        SvgDocument::parse(format!(
            "<svg xmlns='{SVG_NS}'><path d='M0 0L10 0'/><path d='M20 0Q30 10 40 0'/></svg>"
        ))
        .unwrap(),
    );
    s.set_edit_mode(true).unwrap();
    let scope = s.document().objects().iter().map(|o| o.id).collect();
    s.set_selection(Selection {
        edit_scope: scope,
        ..Default::default()
    })
    .unwrap();
    all(&mut s);
    let source = s.document().clone();
    let selection = s.selection().clone();
    assert!(s.begin_construction(ExtrusionKind::Chains).is_err());
    assert_eq!(s.document(), &source);
    assert_eq!(s.selection(), &selection);
    assert!(!s.operation_active());
    s.begin_construction(ExtrusionKind::NodeLines).unwrap();
    s.preview_transform(Transform::Move { x: 0., y: 10. })
        .unwrap();
    s.cancel();
    assert_eq!(s.document(), &source);
    assert_eq!(s.history_len(), 0);
}
