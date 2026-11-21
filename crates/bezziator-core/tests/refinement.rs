use bezziator_core::{refinement::*, *};
use std::collections::BTreeSet;
fn collapsed() -> Path {
    let a = Anchor {
        id: AnchorId(2),
        point: Point::new(0., 0.).unwrap(),
        incoming: HandleMode::Automatic,
        outgoing: HandleMode::Automatic,
        symmetrical: false,
    };
    let b = Anchor {
        id: AnchorId(3),
        point: Point::new(30., 0.).unwrap(),
        incoming: HandleMode::Vector,
        outgoing: HandleMode::Free,
        symmetrical: false,
    };
    Path {
        subpaths: vec![Subpath {
            id: SubpathId(1),
            anchors: vec![a.clone(), b.clone()],
            segments: vec![Segment {
                id: SegmentId(4),
                start: a.id,
                end: b.id,
                kind: SegmentKind::Cubic {
                    first: a.point,
                    second: b.point,
                },
            }],
            closed: false,
        }],
    }
}
#[test]
fn collapsed_cubic_topology_retires_generated_modes_without_changing_coordinates() {
    let p = collapsed();
    let mut ids = IdAllocator::default();
    for id in [1, 2, 3, 4] {
        ids.observe(id).unwrap();
    }
    let mut slots = SubdivisionSlots::new();
    grow_slots(&[SegmentId(4)], 1, &mut slots, &mut ids).unwrap();
    let q = subdivide(&p, &[SegmentId(4)].into_iter().collect(), 1, &slots).unwrap();
    assert_eq!(q.anchor(AnchorId(2)).unwrap().incoming, HandleMode::Aligned);
    assert_eq!(q.anchor(AnchorId(2)).unwrap().outgoing, HandleMode::Aligned);
    assert_eq!(q.anchor(AnchorId(3)).unwrap().incoming, HandleMode::Free);
    assert_eq!(q.anchor(AnchorId(3)).unwrap().outgoing, HandleMode::Free);
    assert_eq!(
        bezziator_core::handles::handle(&q, AnchorId(2), Side::Outgoing),
        Some(p.anchor(AnchorId(2)).unwrap().point)
    );
    assert_eq!(
        bezziator_core::handles::handle(&q, AnchorId(3), Side::Incoming),
        Some(p.anchor(AnchorId(3)).unwrap().point)
    );
}
#[test]
fn simplify_shared_budget_and_stale_targets_fail_without_mutation() {
    let mut p = collapsed();
    p.subpaths[0].anchors.push(Anchor {
        id: AnchorId(6),
        point: Point::new(60., 0.).unwrap(),
        incoming: HandleMode::Free,
        outgoing: HandleMode::Free,
        symmetrical: false,
    });
    p.subpaths[0].segments.push(Segment {
        id: SegmentId(5),
        start: AnchorId(3),
        end: AnchorId(6),
        kind: SegmentKind::Line,
    });
    let old = p.clone();
    let mut budget = SimplifyBudget::default();
    budget.work = bezziator_core::anchor_motion::MAX_WORK + 1;
    assert!(
        simplify(
            ObjectId(10),
            &p,
            &[SubpathId(1)].into_iter().collect(),
            &BTreeSet::new(),
            Affine::identity(),
            1.,
            &mut budget
        )
        .is_err()
    );
    assert_eq!(p, old);
    let mut slots = SubdivisionSlots::new();
    let mut ids = IdAllocator::default();
    assert!(grow_slots(&[SegmentId(4)], 0, &mut slots, &mut ids).is_err());
    assert!(grow_slots(&vec![SegmentId(4); 1025], 64, &mut slots, &mut ids).is_err());
}
