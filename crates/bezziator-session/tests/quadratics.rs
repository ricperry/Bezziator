// SPDX-License-Identifier: GPL-3.0-or-later
use bezziator_core::*;
use bezziator_session::*;
use bezziator_svg::*;
use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};
fn session(d: &str) -> Session {
    let mut s=Session::new(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><g transform='translate(10 20) scale(-2 3)'><path id='q' d='{d}'/></g><path d='M100 0Q103 6 106 0'/></svg>")).unwrap());
    let refs = s
        .document()
        .objects()
        .iter()
        .map(|o| Ref::Object(o.id))
        .collect::<BTreeSet<_>>();
    s.set_selection(Selection {
        active: refs.first().copied(),
        selected: refs,
        edit_scope: BTreeSet::new(),
    })
    .unwrap();
    s
}
fn compute(s: &Session) -> QuadraticPlan {
    s.capture_quadratic_conversion(0.01)
        .unwrap()
        .compute(
            ConversionCancel::default(),
            Instant::now() + Duration::from_secs(2),
        )
        .unwrap()
}
#[test]
fn immutable_multiobject_commit_receipt_checkpoint_undo_redo() {
    let mut s = session("M0 0 Q3 6 6 0 T12 0 M20 0Q23 0 26 0Z");
    let before = s.document().clone();
    let selection = s.selection().clone();
    let plan = compute(&s);
    assert!(plan.changed());
    assert_eq!(s.document(), &before);
    assert!(!s.is_dirty());
    assert!(s.current_quadratic_receipt().is_none());
    assert!(s.commit_quadratic_conversion(plan).unwrap());
    assert_eq!(s.history_len(), 1);
    assert_eq!(s.selection(), &selection);
    assert!(s.current_quadratic_receipt().is_some());
    let after = s.document().clone();
    let ticket = s.save_snapshot().unwrap();
    s.mark_saved(&ticket).unwrap();
    assert!(!s.is_dirty());
    s.undo();
    assert_eq!(s.document(), &before);
    assert!(s.current_quadratic_receipt().is_none());
    assert!(s.is_dirty());
    s.redo();
    assert_eq!(s.document(), &after);
    assert!(s.current_quadratic_receipt().is_some());
    assert!(!s.is_dirty());
    assert!(!compute(&s).changed());
    let oldreceipt = s.current_quadratic_receipt().unwrap().proposal().clone();
    assert!(!s.commit_quadratic_conversion(compute(&s)).unwrap());
    assert_eq!(s.history_len(), 1);
    assert_eq!(
        s.current_quadratic_receipt().unwrap().proposal(),
        &oldreceipt
    );
}
#[test]
fn edit_any_ref_expands_whole_owner_without_selection_changes() {
    let mut s = session("M0 0Q3 6 6 0 M20 0Q23 6 26 0");
    s.set_edit_mode(true).unwrap();
    let o = &s.document().objects()[0];
    let id = o.id;
    let r = Ref::Anchor(id, o.path.as_ref().unwrap().subpaths[1].anchors[0].id);
    s.set_selection(Selection {
        selected: BTreeSet::from([r]),
        active: Some(r),
        edit_scope: BTreeSet::from([id]),
    })
    .unwrap();
    let old = s.selection().clone();
    let p = compute(&s);
    assert_eq!(p.proposal().objects.len(), 1);
    assert_eq!(p.proposal().objects[0].segments.len(), 2);
    s.commit_quadratic_conversion(p).unwrap();
    assert_eq!(s.selection(), &old);
    assert!(matches!(
        s.document().objects()[1].path.as_ref().unwrap().subpaths[0].segments[0].kind,
        SegmentKind::Quadratic { .. }
    ));
}
#[test]
fn stale_crosssession_selection_mode_cancel_and_dropped_plan_do_not_commit() {
    let mut s = session("M0 0Q3 6 6 0");
    let original = s.document().clone();
    drop(compute(&s));
    assert_eq!(s.document(), &original);
    assert_eq!(s.history_len(), 0);
    let p = compute(&s);
    let mut other = session("M0 0Q3 6 6 0");
    assert!(other.commit_quadratic_conversion(p).is_err());
    let p = compute(&s);
    s.set_selection(Selection::default()).unwrap();
    assert!(s.commit_quadratic_conversion(p).is_err());
    let mut s = session("M0 0Q3 6 6 0");
    let p = compute(&s);
    s.set_edit_mode(true).unwrap();
    assert!(s.commit_quadratic_conversion(p).is_err());
    let s = session("M0 0Q3 6 6 0");
    let flag = ConversionCancel::default();
    let p = s
        .capture_quadratic_conversion(0.01)
        .unwrap()
        .compute(flag.clone(), Instant::now() + Duration::from_secs(2))
        .unwrap();
    flag.cancel();
    let mut s = s;
    assert!(s.commit_quadratic_conversion(p).is_err());
    assert_eq!(s.history_len(), 0);
    assert!(!s.is_dirty());
    let flag = ConversionCancel::default();
    flag.cancel();
    assert!(
        s.capture_quadratic_conversion(0.01)
            .unwrap()
            .compute(flag, Instant::now() + Duration::from_secs(2))
            .is_err()
    );
}
#[test]
fn late_guard_failure_rejects_entire_batch() {
    let mut s=Session::new(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path d='M0 0Q3 6 6 0'/><path visibility='hidden' d='M0 0L1 1'/></svg>")).unwrap());
    let refs = s
        .document()
        .objects()
        .iter()
        .map(|o| Ref::Object(o.id))
        .collect();
    s.set_selection(Selection {
        selected: refs,
        ..Selection::default()
    })
    .unwrap();
    let before = s.document().clone();
    assert!(
        s.capture_quadratic_conversion(0.01)
            .unwrap()
            .compute(
                ConversionCancel::default(),
                Instant::now() + Duration::from_secs(2)
            )
            .is_err()
    );
    assert_eq!(s.document(), &before);
    assert_eq!(s.history_len(), 0);
}
