// SPDX-License-Identifier: GPL-3.0-or-later
use bezziator_session::*;
use bezziator_svg::*;
#[test]
fn snapshot_report_queries_observations_and_drop_never_mutate_session_or_checkpoint() {
    let d = SvgDocument::parse(include_str!("../../../fixtures/r3c/mixed.svg")).unwrap();
    let mut s = Session::new(d);
    let before = s.document().clone();
    let revision = s.revision();
    let selection = s.selection().clone();
    let ticket = s.save_snapshot().unwrap();
    let mut r = s.document().compatibility_report(PreviewProfile::cpu(), 12);
    for filter in [
        ReportFilter::All,
        ReportFilter::Editing,
        ReportFilter::Preview,
    ] {
        for q in ["", "image", "same", "disabled"] {
            r.page(filter, q, 0, 50);
        }
    }
    assert!(r.merge(PreviewObservation {
        token: r.token.clone(),
        subject: PreviewSubject::Document,
        issue: PreviewIssue::AllocationFailure("injected report observation".into())
    }));
    drop(r);
    assert_eq!(s.document(), &before);
    assert_eq!(s.revision(), revision);
    assert_eq!(s.selection(), &selection);
    assert_eq!(s.history_len(), 0);
    assert!(!s.is_dirty());
    s.mark_saved(&ticket).unwrap();
    assert!(!s.is_dirty());
}
