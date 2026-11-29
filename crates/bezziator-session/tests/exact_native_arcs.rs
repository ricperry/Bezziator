// SPDX-License-Identifier: GPL-3.0-or-later
use bezziator_core::*;
use bezziator_session::*;
use bezziator_svg::*;
use std::collections::BTreeSet;

const SOURCE: &str = include_str!("../../../fixtures/stabilization/exact-native-arcs.svg");

#[derive(Debug, PartialEq)]
struct ArcIdentity {
    object: ObjectId,
    segment: Segment,
    start: Point<Document>,
    end: Point<Document>,
    transform: [f64; 6],
    effective_ellipse: Vec<f64>,
}

/// Capture source parameters and SVG-radius-corrected ellipse axes in document space.
fn arcs(document: &SvgDocument) -> Vec<ArcIdentity> {
    document
        .objects()
        .iter()
        .flat_map(|o| {
            let path = o.path.as_ref().unwrap();
            path.subpaths
                .iter()
                .flat_map(|s| &s.segments)
                .filter(|s| matches!(s.kind, SegmentKind::Arc { .. }))
                .map(move |s| {
                    let curve =
                        bezziator_core::curves::Curve::from_segment(path, s, o.local_to_document)
                            .unwrap();
                    let effective_ellipse = match curve {
                        bezziator_core::curves::Curve::Arc {
                            center,
                            u,
                            v,
                            start,
                            sweep,
                        } => vec![center.x, center.y, u.x, u.y, v.x, v.y, start, sweep],
                        bezziator_core::curves::Curve::Line(a, b) => vec![a.x, a.y, b.x, b.y],
                        _ => unreachable!(),
                    };
                    ArcIdentity {
                        object: o.id,
                        segment: s.clone(),
                        start: o
                            .local_to_document
                            .point(path.anchor(s.start).unwrap().point)
                            .unwrap(),
                        end: o
                            .local_to_document
                            .point(path.anchor(s.end).unwrap().point)
                            .unwrap(),
                        transform: o.local_to_document.values(),
                        effective_ellipse,
                    }
                })
        })
        .collect()
}

fn selected(source: &str, anchor: usize, side: Option<Side>) -> Session {
    let mut session = Session::new(SvgDocument::parse(source).unwrap());
    let o = &session.document().objects()[0];
    let object = o.id;
    let anchor = o.path.as_ref().unwrap().subpaths[0].anchors[anchor].id;
    let reference = side.map_or(Ref::Anchor(object, anchor), |s| {
        Ref::Handle(object, anchor, s)
    });
    session
        .set_selection(Selection {
            selected: BTreeSet::from([reference]),
            active: Some(reference),
            edit_scope: BTreeSet::from([object]),
        })
        .unwrap();
    session.set_edit_mode(true).unwrap();
    session
}

#[test]
fn entering_saving_and_reopening_native_arcs_is_byte_exact() {
    let mut session = selected(SOURCE, 0, None);
    assert_eq!(session.document().source(), SOURCE);
    assert_eq!(arcs(session.document()).len(), 3);
    let saved = session.save_snapshot().unwrap();
    session.mark_saved(&saved).unwrap();
    let reopened = SvgDocument::parse(session.document().source()).unwrap();
    assert_eq!(reopened.source(), SOURCE);
    assert_eq!(arcs(&reopened), arcs(session.document()));
    assert_eq!(session.history_len(), 0);
    assert!(!session.is_dirty());
}

#[test]
fn all_arc_flags_zero_axes_and_coincident_endpoints_keep_native_definitions() {
    for arc in [
        "A12 7 37 0 0 115 35",
        "A12 7 37 0 1 115 35",
        "A12 7 37 1 0 115 35",
        "A12 7 37 1 1 115 35",
        "a0 30 -25 0 1 95 25",
        "a30 0 -25 1 0 95 25",
        "a30 15 45 1 1 0 0",
    ] {
        let source = format!(
            "<svg xmlns='{SVG_NS}'><path transform='matrix(1.2 .3 -.4 .8 12 25)' d='M0 0 L20 10 {arc} L160 90'/></svg>"
        );
        let mut session = selected(&source, 0, None);
        let original = arcs(session.document());
        session.begin_transform().unwrap();
        session
            .preview_transform(Transform::Move { x: 7., y: 4. })
            .unwrap();
        assert!(session.confirm().unwrap());
        assert_eq!(arcs(session.document()), original);
        assert!(session.document().source().contains(arc));
        assert_eq!(
            arcs(&SvgDocument::parse(session.document().source()).unwrap()),
            original
        );
    }
}

#[test]
fn line_node_move_rotate_scale_preserve_all_native_arc_geometry_and_source_spans() {
    for request in [
        Transform::Move { x: 7., y: 4. },
        Transform::Rotate {
            degrees: 17.,
            pivot: Point::new(20., 30.).unwrap(),
        },
        Transform::Scale {
            x: 1.25,
            y: 0.8,
            pivot: Point::new(20., 30.).unwrap(),
        },
    ] {
        let mut session = selected(SOURCE, 0, None);
        let original = arcs(session.document());
        let object = session.document().objects()[0].id;
        let before = session
            .document()
            .path_text(object, PathText::LocalData)
            .unwrap();
        let unaffected_id = session.document().objects()[1].id;
        let unaffected = session
            .document()
            .path_text(unaffected_id, PathText::Element)
            .unwrap();
        session.begin_transform().unwrap();
        session.preview_transform(request).unwrap();
        assert_eq!(arcs(session.document()), original);
        assert!(session.confirm().unwrap());
        let changed = session.document().source().to_string();
        assert_ne!(changed, SOURCE);
        assert_eq!(
            session
                .document()
                .path_text(unaffected_id, PathText::Element)
                .unwrap(),
            unaffected
        );
        let after = session
            .document()
            .path_text(object, PathText::LocalData)
            .unwrap();
        assert_eq!(changed, SOURCE.replacen(&before, &after, 1));
        for raw in [
            "a12 7 37 0 1 95 25",
            "A80 30 -25 1 0 470 120",
            "a70 32 15 1 1 110 20",
        ] {
            assert!(
                after.contains(raw),
                "native arc command was rewritten: {after}"
            );
        }
        let reopened = SvgDocument::parse(&changed).unwrap();
        assert_eq!(arcs(&reopened), original);
        assert_eq!(
            reopened.objects()[0].path,
            session.document().objects()[0].path
        );
        session.undo();
        assert_eq!(session.document().source(), SOURCE);
        assert!(!session.is_dirty());
        session.redo();
        assert_eq!(session.document().source(), changed);
        assert_eq!(arcs(session.document()), original);
    }
}

#[test]
fn arc_endpoints_and_expanded_subpaths_fail_atomically_without_approximation() {
    // Both ends of the first arc, then both ends of the second arc.
    for index in [2, 3, 4, 5] {
        let mut session = selected(SOURCE, index, None);
        let error = session.begin_transform().unwrap_err().0;
        assert!(error.contains("Native SVG arc endpoints stay fixed"));
        assert!(!session.operation_active());
        assert_eq!(session.document().source(), SOURCE);
        assert_eq!(session.history_len(), 0);
    }
    let mut session = selected(SOURCE, 0, None);
    let o = &session.document().objects()[0];
    let r = Ref::Subpath(o.id, o.path.as_ref().unwrap().subpaths[0].id);
    let mut selection = session.selection().clone();
    selection.selected = BTreeSet::from([r]);
    selection.active = Some(r);
    session.set_selection(selection).unwrap();
    assert!(session.begin_transform().is_err());
    assert_eq!(session.document().source(), SOURCE);
}

#[test]
fn cubic_handle_at_fixed_arc_endpoint_is_independently_editable_and_cancel_exact() {
    let source = format!(
        "<svg xmlns='{SVG_NS}'><path d='M0 0 C10 5 20 5 30 0 a40 20 25 0 1 70 10 L130 20'/></svg>"
    );
    let mut session = selected(&source, 1, Some(Side::Incoming));
    let original = arcs(session.document());
    session.begin_transform().unwrap();
    session
        .preview_transform(Transform::Move { x: 0., y: 7. })
        .unwrap();
    assert_eq!(arcs(session.document()), original);
    session.cancel();
    assert_eq!(session.document().source(), source);
    session.begin_transform().unwrap();
    session
        .preview_transform(Transform::Move { x: 0., y: 7. })
        .unwrap();
    assert!(session.confirm().unwrap());
    assert_eq!(arcs(session.document()), original);
    assert!(session.document().source().contains("a40 20 25 0 1 70 10"));
    assert_eq!(session.history_len(), 1);
}

#[test]
fn mixed_arcs_quadratics_and_reflected_t_controls_allow_independent_edits() {
    let source = format!(
        "<svg xmlns='{SVG_NS}'><path transform='matrix(1.2 .3 -.4 .8 12 25)' d='M10 10 L50 20 A70 30 25 0 1 150 40 L200 80 Q220 60 240 80 T280 80 L320 80 C330 50 350 120 360 90'/></svg>"
    );
    let definitions = |path: &Path| {
        path.subpaths
            .iter()
            .flat_map(|sub| {
                sub.segments.iter().enumerate().filter_map(|(i, segment)| {
                    if matches!(segment.kind, SegmentKind::Quadratic { .. }) {
                        Some((
                            segment.clone(),
                            sub.anchors[i].point,
                            sub.anchors[i + 1].point,
                        ))
                    } else {
                        None
                    }
                })
            })
            .collect::<Vec<_>>()
    };
    for (index, side) in [(0, None), (7, Some(Side::Incoming))] {
        let mut session = selected(&source, index, side);
        let original_arcs = arcs(session.document());
        let original_q = definitions(session.document().objects()[0].path.as_ref().unwrap());
        assert_eq!(original_q.len(), 2);
        session.begin_transform().unwrap();
        session
            .preview_transform(Transform::Move { x: 7., y: 4. })
            .unwrap();
        assert!(session.confirm().unwrap());
        assert_eq!(arcs(session.document()), original_arcs);
        assert_eq!(
            definitions(session.document().objects()[0].path.as_ref().unwrap()),
            original_q
        );
        assert!(
            session
                .document()
                .source()
                .contains("Q220 60 240 80 T280 80")
        );
        let reopened = SvgDocument::parse(session.document().source()).unwrap();
        assert_eq!(arcs(&reopened), original_arcs);
        assert_eq!(
            definitions(reopened.objects()[0].path.as_ref().unwrap()),
            original_q
        );
        session.undo();
        assert_eq!(session.document().source(), source);
    }
    let mut endpoint = selected(&source, 3, None);
    assert!(
        endpoint
            .begin_transform()
            .unwrap_err()
            .0
            .contains("quadratic endpoints stay fixed")
    );
    assert_eq!(endpoint.document().source(), source);
    assert_eq!(endpoint.history_len(), 0);
}

#[test]
fn many_native_arcs_stay_intact_during_an_independent_node_move() {
    let source = format!(
        "<svg xmlns='{SVG_NS}'><path d='M-20 0 L0 0 {}'/></svg>",
        "a5 3 20 0 1 4 1 ".repeat(512)
    );
    let mut session = selected(&source, 0, None);
    session.begin_transform().unwrap();
    session
        .preview_transform(Transform::Move { x: 7., y: 4. })
        .unwrap();
    assert!(session.confirm().unwrap());
    let document = session.document();
    let d = document
        .path_text(document.objects()[0].id, PathText::LocalData)
        .unwrap();
    assert_eq!(d.matches("a5 3 20 0 1 4 1").count(), 512);
    session.undo();
    assert_eq!(session.document().source(), source);
}
