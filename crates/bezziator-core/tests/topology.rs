use bezziator_core::{topology::*, *};
use std::collections::BTreeSet;
fn path(closed: bool) -> Path {
    let points = [(0., 0.), (30., 0.), (30., 30.), (0., 30.)];
    let ids = [90, 3, 70, 2];
    let anchors = points
        .iter()
        .zip(ids)
        .map(|(&(x, y), id)| Anchor {
            id: AnchorId(id),
            point: Point::new(x, y).unwrap(),
            incoming: HandleMode::Free,
            outgoing: HandleMode::Free,
            symmetrical: false,
        })
        .collect::<Vec<_>>();
    let segments = (0..if closed { 4 } else { 3 })
        .map(|i| {
            let a = anchors[i].point;
            let b = anchors[(i + 1) % 4].point;
            Segment {
                id: SegmentId([8, 40, 7, 6][i]),
                start: anchors[i].id,
                end: anchors[(i + 1) % 4].id,
                kind: if closed && i == 3 {
                    SegmentKind::Close
                } else {
                    SegmentKind::Cubic {
                        first: Point::new(a.x + (b.x - a.x) / 3., a.y + (b.y - a.y) / 3.).unwrap(),
                        second: Point::new(b.x + (a.x - b.x) / 3., b.y + (a.y - b.y) / 3.).unwrap(),
                    }
                },
            }
        })
        .collect();
    Path {
        subpaths: vec![Subpath {
            id: SubpathId(1),
            anchors,
            segments,
            closed,
        }],
    }
}
#[test]
fn ownership_source_order_and_closed_seam_runs() {
    let o = ObjectId(500);
    let p = path(true);
    let ids = || IdAllocator::default();
    let c = duplicate_parts(
        o,
        &p,
        &BTreeSet::from([Ref::Segment(o, SegmentId(6)), Ref::Segment(o, SegmentId(8))]),
        &mut ids(),
    )
    .unwrap();
    let s = &c.path.subpaths[0];
    assert_eq!(
        s.anchors
            .iter()
            .map(|a| c.origins[&a.id.0])
            .collect::<Vec<_>>(),
        vec![2, 90, 3]
    );
    assert!(!s.closed);
    assert!(matches!(s.segments[0].kind, SegmentKind::Line));
    let c = duplicate_parts(
        o,
        &p,
        &BTreeSet::from([Ref::Anchor(o, AnchorId(90)), Ref::Segment(o, SegmentId(7))]),
        &mut ids(),
    )
    .unwrap();
    assert_eq!(c.path.subpaths.len(), 2);
    assert_eq!(c.path.subpaths[0].anchors.len(), 1);
    assert_eq!(c.origins[&c.path.subpaths[0].anchors[0].id.0], 90);
    let c = duplicate_parts(
        o,
        &p,
        &BTreeSet::from([
            Ref::Subpath(o, SubpathId(1)),
            Ref::Anchor(o, AnchorId(90)),
            Ref::Segment(o, SegmentId(7)),
        ]),
        &mut ids(),
    )
    .unwrap();
    assert_eq!(c.path.subpaths.len(), 1);
    assert!(c.path.subpaths[0].closed);
    assert_eq!(c.path.subpaths[0].anchors.len(), 4);
}
#[test]
fn cut_pairs_preserve_controls_and_handles_require_owners() {
    let o = ObjectId(500);
    let mut p = path(false);
    p.subpaths[0].anchors[1].incoming = HandleMode::Automatic;
    p.subpaths[0].anchors[1].outgoing = HandleMode::Automatic;
    let selected = BTreeSet::from([
        Ref::Segment(o, SegmentId(40)),
        Ref::Handle(o, AnchorId(3), Side::Outgoing),
    ]);
    let c = duplicate_parts(o, &p, &selected, &mut IdAllocator::default()).unwrap();
    assert_eq!(
        c.path.subpaths[0].segments[0].kind,
        p.subpaths[0].segments[1].kind
    );
    assert_eq!(c.path.subpaths[0].anchors[0].incoming, HandleMode::Aligned);
    assert_eq!(p.subpaths[0].anchors[1].incoming, HandleMode::Automatic);
    for selection in [
        BTreeSet::from([Ref::Handle(o, AnchorId(3), Side::Outgoing)]),
        BTreeSet::from([
            Ref::Anchor(o, AnchorId(90)),
            Ref::Handle(o, AnchorId(70), Side::Outgoing),
        ]),
    ] {
        assert!(duplicate_parts(o, &p, &selection, &mut IdAllocator::default()).is_err())
    }
}
#[test]
fn endpoint_growth_both_sides_singleton_once_and_invalid_path() {
    let p = path(false);
    let (next, added) = extrude_endpoints(
        &p,
        &BTreeSet::from([AnchorId(90), AnchorId(2)]),
        &mut IdAllocator::default(),
    )
    .unwrap();
    assert_eq!(added.len(), 2);
    assert_eq!(next.subpaths[0].anchors.len(), 6);
    assert_eq!(
        &next.subpaths[0].segments[1..4],
        p.subpaths[0].segments.as_slice()
    );
    assert_eq!(
        next.subpaths[0].anchors[1].point,
        p.subpaths[0].anchors[0].point
    );
    assert_eq!(next.subpaths[0].anchors[1].incoming, HandleMode::Vector);
    let single = Path {
        subpaths: vec![Subpath {
            id: SubpathId(80),
            anchors: vec![p.subpaths[0].anchors[0].clone()],
            segments: vec![],
            closed: false,
        }],
    };
    let (next, a) = extrude_endpoints(
        &single,
        &BTreeSet::from([AnchorId(90)]),
        &mut IdAllocator::default(),
    )
    .unwrap();
    assert_eq!(a.len(), 1);
    assert_eq!(next.subpaths[0].anchors.len(), 2);
    let mut bad = single;
    bad.subpaths[0].anchors.clear();
    assert!(extrude_endpoints(&bad, &BTreeSet::new(), &mut IdAllocator::default()).is_err());
}
#[test]
fn chain_rails_reverse_controls_pin_new_corner_modes_and_map_moving_source_order() {
    use bezziator_core::extrusion::*;
    let o = ObjectId(500);
    let p = path(false);
    let selected = p.subpaths[0]
        .anchors
        .iter()
        .map(|a| Ref::Anchor(o, a.id))
        .collect();
    let built = extrude_selection(
        o,
        &p,
        &selected,
        ExtrusionKind::Chains,
        &mut IdAllocator::default(),
    )
    .unwrap();
    let s = &built.copy.path.subpaths[0];
    assert!(s.closed);
    assert_eq!(s.anchors.len(), 8);
    assert_eq!(s.segments.len(), 8);
    assert_eq!(
        built
            .moving
            .iter()
            .map(|a| built.copy.origins[&a.0])
            .collect::<Vec<_>>(),
        vec![90, 3, 70, 2]
    );
    assert_eq!(s.anchors[0].incoming, HandleMode::Vector);
    assert_eq!(s.anchors[0].outgoing, HandleMode::Free);
    assert_eq!(s.anchors[3].incoming, HandleMode::Free);
    assert_eq!(s.anchors[3].outgoing, HandleMode::Vector);
    let SegmentKind::Cubic { first, second } = p.subpaths[0].segments[2].kind else {
        panic!()
    };
    assert_eq!(
        s.segments[4].kind,
        SegmentKind::Cubic {
            first: second,
            second: first
        }
    );
    assert!(!built.copy.origins.contains_key(&s.segments[3].id.0));
    assert!(!built.copy.origins.contains_key(&s.segments[7].id.0));
}
#[test]
fn construction_does_not_bridge_unselected_edges_and_closed_cycles_lose_no_seam() {
    use bezziator_core::extrusion::*;
    let o = ObjectId(500);
    let p = path(false);
    let selected = BTreeSet::from([Ref::Segment(o, SegmentId(8)), Ref::Segment(o, SegmentId(7))]);
    let c = extrude_selection(
        o,
        &p,
        &selected,
        ExtrusionKind::Chains,
        &mut IdAllocator::default(),
    )
    .unwrap();
    assert_eq!(c.copy.path.subpaths.len(), 2);
    assert_eq!(c.moving.len(), 4);
    assert!(
        !c.copy
            .path
            .subpaths
            .iter()
            .flat_map(|s| &s.segments)
            .any(|s| c.copy.origins.get(&s.id.0) == Some(&40))
    );
    let p = path(true);
    let c = extrude_selection(
        o,
        &p,
        &BTreeSet::from([Ref::Subpath(o, SubpathId(1))]),
        ExtrusionKind::Chains,
        &mut IdAllocator::default(),
    )
    .unwrap();
    assert_eq!(c.copy.path.subpaths.len(), 2);
    for s in &c.copy.path.subpaths {
        assert!(s.closed);
        assert_eq!(s.segments.len(), 4);
        assert!(s.segments.iter().any(|e| c.copy.origins[&e.id.0] == 6));
    }
    let area = |s: &Subpath| {
        s.anchors
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let b = &s.anchors[(i + 1) % s.anchors.len()];
                a.point.x * b.point.y - a.point.y * b.point.x
            })
            .sum::<f64>()
    };
    assert_eq!(
        area(&c.copy.path.subpaths[0]),
        -area(&c.copy.path.subpaths[1])
    );
}
#[test]
fn node_lines_deduplicate_adjacent_owners_and_single_node_is_valid() {
    use bezziator_core::extrusion::*;
    let o = ObjectId(500);
    let p = path(false);
    let selected = BTreeSet::from([
        Ref::Anchor(o, AnchorId(90)),
        Ref::Anchor(o, AnchorId(3)),
        Ref::Segment(o, SegmentId(8)),
    ]);
    let c = extrude_selection(
        o,
        &p,
        &selected,
        ExtrusionKind::NodeLines,
        &mut IdAllocator::default(),
    )
    .unwrap();
    assert_eq!(c.copy.path.subpaths.len(), 2);
    assert_eq!(c.moving.len(), 2);
    for s in &c.copy.path.subpaths {
        assert!(!s.closed);
        assert_eq!(s.anchors[0].point, s.anchors[1].point);
        assert!(
            s.anchors
                .iter()
                .all(|a| a.incoming == HandleMode::Vector && a.outgoing == HandleMode::Vector)
        );
        assert!(!c.copy.origins.contains_key(&s.segments[0].id.0));
    }
    let c = extrude_selection(
        o,
        &p,
        &BTreeSet::from([Ref::Anchor(o, AnchorId(70))]),
        ExtrusionKind::Chains,
        &mut IdAllocator::default(),
    )
    .unwrap();
    assert_eq!(c.copy.path.subpaths[0].anchors.len(), 2);
    assert_eq!(c.moving.len(), 1);
}
