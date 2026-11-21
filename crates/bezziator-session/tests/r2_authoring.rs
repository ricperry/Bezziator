// SPDX-License-Identifier: GPL-3.0-or-later
use bezziator_core::*;
use bezziator_session::*;
use bezziator_svg::*;
use std::collections::BTreeSet;
fn empty() -> Session {
    Session::new(
        SvgDocument::parse(format!(
            "<svg xmlns='{SVG_NS}' width='400' height='300' viewBox='0 0 400 300'></svg>"
        ))
        .unwrap(),
    )
}
#[test]
fn pen_cubic_closed_shared_seam_cancel_history_and_reopen() {
    let mut s = empty();
    let original = s.document().clone();
    s.begin_draw(Point::new(20., 20.).unwrap(), true).unwrap();
    s.draw_handle(Point::new(50., 20.).unwrap()).unwrap();
    s.draw_append(Point::new(100., 80.).unwrap()).unwrap();
    s.draw_handle(Point::new(120., 100.).unwrap()).unwrap();
    s.draw_append(Point::new(40., 140.).unwrap()).unwrap();
    let ids = s.document().objects()[0].path.as_ref().unwrap().clone();
    s.draw_handle(Point::new(20., 160.).unwrap()).unwrap();
    s.draw_handle(Point::new(40., 160.).unwrap()).unwrap();
    assert_eq!(
        s.document().objects()[0].path.as_ref().unwrap().subpaths[0]
            .anchors
            .iter()
            .map(|a| a.id)
            .collect::<Vec<_>>(),
        ids.subpaths[0]
            .anchors
            .iter()
            .map(|a| a.id)
            .collect::<Vec<_>>()
    );
    assert!(s.cancel());
    assert_eq!(s.document(), &original);
    assert!(s.selection().edit_scope.is_empty());
    assert_eq!(s.history_len(), 0);
    s.begin_draw(Point::new(20., 20.).unwrap(), true).unwrap();
    s.draw_handle(Point::new(50., 20.).unwrap()).unwrap();
    s.draw_append(Point::new(100., 80.).unwrap()).unwrap();
    s.draw_handle(Point::new(120., 100.).unwrap()).unwrap();
    s.draw_append(Point::new(40., 140.).unwrap()).unwrap();
    s.draw_handle(Point::new(40., 160.).unwrap()).unwrap();
    assert!(s.finish_draw(true).unwrap());
    assert_eq!(s.history_len(), 1);
    let object = s.document().objects()[0].clone();
    let p = object.path.as_ref().unwrap();
    let sub = &p.subpaths[0];
    assert!(sub.closed);
    assert_eq!(sub.anchors.len(), 3);
    assert_eq!(sub.segments.len(), 3);
    assert_eq!(sub.segments.last().unwrap().end, sub.anchors[0].id);
    assert!(
        object.partial_blocked.is_empty(),
        "{:?}",
        object.partial_blocked
    );
    assert_eq!(
        SvgDocument::parse(s.document().source()).unwrap().objects()[0].path,
        object.path
    );
    let first = sub.anchors[0].id;
    s.set_selection(Selection {
        selected: BTreeSet::from([Ref::Anchor(object.id, first)]),
        active: Some(Ref::Anchor(object.id, first)),
        edit_scope: BTreeSet::from([object.id]),
    })
    .unwrap();
    s.begin_transform().unwrap();
    s.preview_transform(Transform::Move { x: 10., y: 5. })
        .unwrap();
    let p = s.document().objects()[0].path.as_ref().unwrap();
    assert_eq!(p.subpaths[0].segments.last().unwrap().end, first);
    assert_eq!(p.subpaths[0].anchors.len(), 3);
    assert!(s.document().objects()[0].partial_blocked.is_empty());
    assert!(s.confirm().unwrap());
    s.undo();
    s.undo();
    assert_eq!(s.document(), &original);
    s.redo();
    assert_eq!(s.document().objects()[0].path, object.path);
}
#[test]
fn per_side_modes_auto_vector_transitions_and_atomic_metadata() {
    let mut s = Session::new(
        SvgDocument::parse(format!(
            "<svg xmlns='{SVG_NS}'><path d='M0 0L90 0L90 90'/></svg>"
        ))
        .unwrap(),
    );
    let id = s.document().objects()[0].id;
    let anchor = s.document().objects()[0].path.as_ref().unwrap().subpaths[0].anchors[1].id;
    s.set_selection(Selection {
        selected: BTreeSet::from([Ref::Anchor(id, anchor)]),
        active: Some(Ref::Anchor(id, anchor)),
        edit_scope: BTreeSet::from([id]),
    })
    .unwrap();
    assert!(s.set_handle_mode(HandleMode::Automatic, false).unwrap());
    let o = s.document().objects()[0].clone();
    assert!(o.partial_blocked.is_empty(), "{:?}", o.partial_blocked);
    let a = o.path.as_ref().unwrap().anchor(anchor).unwrap();
    assert_eq!(a.incoming, HandleMode::Automatic);
    assert_eq!(a.outgoing, HandleMode::Automatic);
    assert!(s.document().source().contains("edit-state="));
    s.set_selection(Selection {
        selected: BTreeSet::from([Ref::Handle(id, anchor, Side::Incoming)]),
        active: Some(Ref::Handle(id, anchor, Side::Incoming)),
        edit_scope: BTreeSet::from([id]),
    })
    .unwrap();
    s.begin_transform().unwrap();
    s.preview_transform(Transform::Move { x: 2., y: 3. })
        .unwrap();
    let a = s.document().objects()[0]
        .path
        .as_ref()
        .unwrap()
        .anchor(anchor)
        .unwrap();
    assert_eq!(a.incoming, HandleMode::Aligned);
    assert_eq!(a.outgoing, HandleMode::Aligned);
    assert!(s.confirm().unwrap());
    assert!(s.document().objects()[0].partial_blocked.is_empty());
    assert!(s.set_handle_mode(HandleMode::Vector, false).unwrap());
    s.begin_transform().unwrap();
    s.preview_transform(Transform::Move { x: 1., y: 1. })
        .unwrap();
    assert_eq!(
        s.document().objects()[0]
            .path
            .as_ref()
            .unwrap()
            .anchor(anchor)
            .unwrap()
            .incoming,
        HandleMode::Free
    );
    s.cancel();
    assert!(s.set_handle_mode(HandleMode::Aligned, true).unwrap());
    let p = s.document().objects()[0].path.as_ref().unwrap();
    let a = p.anchor(anchor).unwrap();
    assert!(a.symmetrical);
    let i = handles::handle(p, anchor, Side::Incoming).unwrap();
    let o = handles::handle(p, anchor, Side::Outgoing).unwrap();
    assert!(
        (i.x + o.x - 2. * a.point.x).abs() < 1e-12 && (i.y + o.y - 2. * a.point.y).abs() < 1e-12
    );
}

#[test]
fn failed_drawing_cannot_confirm_or_mutate_builder_and_singleton_is_not_a_stroke() {
    let mut s = empty();
    let original = s.document().clone();
    s.begin_draw(Point::new(0., 0.).unwrap(), true).unwrap();
    assert!(s.confirm().is_err());
    s.draw_append(Point::new(10., 10.).unwrap()).unwrap();
    let before = s.document().clone();
    let mut bad = Point::new(2., 3.).unwrap();
    bad.x = f64::INFINITY;
    assert!(s.draw_handle(bad).is_err());
    assert_eq!(s.document(), &before);
    assert!(s.confirm().is_err());
    s.draw_handle(Point::new(12., 10.).unwrap()).unwrap();
    s.cancel();
    assert_eq!(s.document(), &original);
}
#[test]
fn all_mixed_mode_pairs_remain_finite_and_free_sides_are_independent() {
    for incoming in [
        HandleMode::Free,
        HandleMode::Vector,
        HandleMode::Aligned,
        HandleMode::Automatic,
    ] {
        for outgoing in [
            HandleMode::Free,
            HandleMode::Vector,
            HandleMode::Aligned,
            HandleMode::Automatic,
        ] {
            for d in [
                "M0 0C.3 0 .7 0 1 0C1.3 0 1 .7 1 1",
                "M0 0C0 0 0 0 0 0C0 0 0 0 0 0",
                "M0 0C.3 0 .7 0 1 0C.7 0 .3 0 0 0",
            ] {
                let doc =
                    SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path d='{d}'/></svg>"))
                        .unwrap();
                let mut path = doc.objects()[0].path.clone().unwrap();
                let a = path.subpaths[0].anchors[1].id;
                path.subpaths[0].anchors[1].incoming = incoming;
                path.subpaths[0].anchors[1].outgoing = outgoing;
                let old_in = handles::handle(&path, a, Side::Incoming);
                let old_out = handles::handle(&path, a, Side::Outgoing);
                handles::regenerate(&mut path, &std::collections::BTreeMap::new()).unwrap();
                path.validate().unwrap();
                if incoming == HandleMode::Free {
                    assert_eq!(handles::handle(&path, a, Side::Incoming), old_in);
                }
                if outgoing == HandleMode::Free {
                    assert_eq!(handles::handle(&path, a, Side::Outgoing), old_out);
                }
            }
        }
    }
}
#[test]
fn symmetrical_materializes_both_adjacent_sides_and_collapses_pair() {
    let doc = SvgDocument::parse(format!(
        "<svg xmlns='{SVG_NS}'><path d='M0 0L1 0C1.3 0 1.7 0 2 0 M20 0L30 0Z'/></svg>"
    ))
    .unwrap();
    let mut session = Session::new(doc);
    let o = session.document().objects()[0].clone();
    let a = o.path.as_ref().unwrap().subpaths[0].anchors[1].id;
    session
        .set_selection(Selection {
            selected: std::collections::BTreeSet::from([Ref::Handle(o.id, a, Side::Outgoing)]),
            active: Some(Ref::Handle(o.id, a, Side::Outgoing)),
            edit_scope: std::collections::BTreeSet::from([o.id]),
        })
        .unwrap();
    session.set_handle_mode(HandleMode::Aligned, true).unwrap();
    let mut path = session.document().objects()[0].path.clone().unwrap();
    let p = path.anchor(a).unwrap().point;
    for sub in &mut path.subpaths {
        for seg in &mut sub.segments {
            if seg.start == a
                && let SegmentKind::Cubic { first, .. } = &mut seg.kind
            {
                *first = p;
            }
        }
    }
    handles::regenerate(
        &mut path,
        &std::collections::BTreeMap::from([(a, Side::Outgoing)]),
    )
    .unwrap();
    assert_eq!(handles::handle(&path, a, Side::Incoming), Some(p));
    assert!(matches!(
        path.subpaths[1].segments[0].kind,
        SegmentKind::Line
    ));
}
