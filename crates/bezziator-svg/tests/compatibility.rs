// SPDX-License-Identifier: GPL-3.0-or-later
use bezziator_svg::*;
fn doc(body: &str) -> SvgDocument {
    SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'>{body}</svg>")).unwrap()
}
#[test]
fn all_elements_snapshot_locators_and_orthogonal_capabilities() {
    let source = include_str!("../../../fixtures/r3c/mixed.svg");
    let d = SvgDocument::parse(source).unwrap();
    let r = d.compatibility_report(PreviewProfile::cpu(), 9);
    assert_eq!(d.source(), source);
    assert_eq!(r.rows.len(), d.nodes().len());
    assert_eq!(r.counts.elements, 23);
    let duplicate = r
        .guards
        .iter()
        .filter(|f| f.code == GuardCode::DuplicateXmlId)
        .collect::<Vec<_>>();
    assert_eq!(duplicate.len(), 1);
    assert_eq!(duplicate[0].origins.len(), 2);
    let paths = r
        .rows
        .iter()
        .filter(|r| r.locator.object.is_some())
        .collect::<Vec<_>>();
    assert_eq!(paths.len(), 3);
    assert_ne!(paths[0].locator.node, paths[1].locator.node);
    assert_eq!(paths[0].locator.xml_id, paths[1].locator.xml_id);
    assert!(paths[2].locator.xml_id.is_none());
    for (node, row) in d.nodes().iter().zip(&r.rows) {
        assert_eq!(row.locator.range, node.range);
        assert_eq!(
            row.locator.line,
            source[..node.range.start]
                .bytes()
                .filter(|b| *b == b'\n')
                .count()
                + 1
        )
    }
    let rect = r.rows.iter().find(|r| r.locator.name == "rect").unwrap();
    assert_eq!(rect.retention, Retention::PreservedOpaque);
    assert!(!rect.object_affine);
    assert_eq!(rect.preview, PreviewCapability::NoKnownLimitation);
    assert!(
        paths
            .iter()
            .all(|r| !r.object_affine && r.preview == PreviewCapability::NoKnownLimitation)
    );
    assert_eq!(
        r.rows
            .iter()
            .filter(|r| r
                .preview_issues
                .contains(&PreviewIssue::ImageResourceDenied))
            .count(),
        2
    );
    let filters = r
        .rows
        .iter()
        .filter(|r| r.locator.name == "feImage")
        .collect::<Vec<_>>();
    assert!(filters[0].preview_issues.is_empty());
    assert!(
        filters[1]
            .preview_issues
            .contains(&PreviewIssue::ExternalFilterImageDenied)
    );
    assert!(
        filters[2]
            .preview_issues
            .contains(&PreviewIssue::EmbeddedRasterLimits)
    );
    assert_eq!(
        r.rows
            .iter()
            .filter(|r| r.preview_issues.contains(&PreviewIssue::TextDisabled))
            .count(),
        0
    );
    assert_eq!(
        r.document_preview,
        vec![PreviewIssue::ExternalStyleUnverified]
    );
}
#[test]
fn exact_existing_permission_decisions_and_recovery_waivers() {
    for body in [
        "<path d='M0 0 L10 0'/>",
        "<g visibility='hidden'><path d='M0 0 L1 0'/></g>",
        "<path d='M0&#32;0 L1 0'/>",
        "<path style='unknown: 2' d='M0 0 L1 0'/>",
        "<use href='#a'/><path id='a' d='M0 0 L1 0'/>",
        "<path d='broken'/>",
    ] {
        let d = doc(body);
        let r = d.compatibility_report(PreviewProfile::cpu(), 0);
        for o in d.objects() {
            let row = &r.rows[o.node];
            assert_eq!(row.object_affine, d.check_editable(o.id, false).is_ok());
            assert_eq!(row.partial_geometry, d.check_editable(o.id, true).is_ok());
            assert_eq!(
                o.blocked.is_empty(),
                d.first_blocking(o.id, EditAction::ObjectAffine)
                    .unwrap()
                    .is_none()
            );
        }
    }
    let d = doc("<path d='M0&#32;0 L1 0'/>");
    let id = d.objects()[0].id;
    assert!(d.check_action(id, EditAction::ForeignModeRecovery).is_err());
    assert!(d.check_action(id, EditAction::HostAdoption).is_err());
    let a = SvgDocument::parse(include_str!(
        "../../../fixtures/r3b2/host-auto-native-saved.svg"
    ))
    .unwrap();
    let id = a.objects()[0].id;
    assert!(a.check_editable(id, true).is_err());
    assert!(a.check_action(id, EditAction::ForeignModeRecovery).is_err());
    assert!(a.check_action(id, EditAction::HostAdoption).is_ok());
}
#[test]
fn shared_ancestor_and_global_origins_are_interned_not_copied() {
    let d = doc(
        "<style/><style/><g style='unresolved:1'><path d='M0 0 L1 0'/><path d='M0 0 L1 0'/></g>",
    );
    assert_eq!(d.guard_facts().len(), 2);
    let global = &d.guard_facts()[d.global_guard_ids()[0].0];
    assert_eq!(global.origins.len(), 2);
    assert_eq!(d.objects()[0].guard_ids, d.objects()[1].guard_ids);
    assert_eq!(d.objects()[0].guard_ids.len(), 1);
    let mut style = String::new();
    for i in 0..20000 {
        style.push_str(&format!("p{i}:0;"));
    }
    let d = doc(&format!("<path style='{style}' d='M0 0 L1 0'/>"));
    assert_eq!(d.guard_facts().len(), 20000);
    assert_eq!(d.objects()[0].guard_ids.len(), 20000);
    let report = d.compatibility_report(PreviewProfile::cpu(), 0);
    assert_eq!(report.page(ReportFilter::Editing, "p19999", 0, 50).0, 1);
}
#[test]
fn observations_are_source_profile_and_attempt_bound_and_never_permissions() {
    let d = doc("<path d='M0 0 L1 0'/><text>t</text>");
    let id = d.objects()[0].id;
    let mut r = d.compatibility_report(PreviewProfile::cpu(), 8);
    let before = r.counts;
    let token = r.token.clone();
    let observation = PreviewObservation {
        token: token.clone(),
        subject: PreviewSubject::Object(id),
        issue: PreviewIssue::RootClip,
    };
    for token in [
        PreviewToken {
            generation: 7,
            ..token.clone()
        },
        PreviewToken {
            profile: "other".into(),
            ..token.clone()
        },
        PreviewToken {
            source_sha256: [0; 32],
            ..token.clone()
        },
    ] {
        assert!(!r.merge(PreviewObservation {
            token,
            ..observation.clone()
        }));
        assert_eq!(r.counts, before)
    }
    assert!(r.merge(observation));
    assert_eq!(
        r.rows[d.objects()[0].node].preview,
        PreviewCapability::Limited
    );
    assert!(d.check_editable(id, true).is_ok());
    assert!(!r.merge(PreviewObservation {
        token: token.clone(),
        subject: PreviewSubject::Node(usize::MAX),
        issue: PreviewIssue::RootClip
    }));
    assert!(!r.merge(PreviewObservation {
        token: token.clone(),
        subject: PreviewSubject::Document,
        issue: PreviewIssue::Downsample { scale: f64::NAN }
    }));
    assert_eq!(
        r.merge_many([
            PreviewObservation {
                token: token.clone(),
                subject: PreviewSubject::Document,
                issue: PreviewIssue::Downsample { scale: 0.5 }
            },
            PreviewObservation {
                token,
                subject: PreviewSubject::Document,
                issue: PreviewIssue::ParseFailure("failure".into())
            }
        ]),
        2
    );
    assert_eq!(r.counts.preview_unavailable, r.rows.len());
    assert!(d.check_editable(id, true).is_ok());
    assert_eq!(
        r.page(ReportFilter::Preview, "downsample", 0, 100).0,
        r.rows.len()
    );
}
#[test]
fn near_node_budget_report_covers_last_row_and_search_pages_deterministically() {
    let mut body = String::new();
    for _ in 0..239998 {
        body.push_str("<rect/>")
    }
    body.push_str("<rect id='last-row'/>");
    let d = doc(&body);
    let r = d.compatibility_report(PreviewProfile::cpu(), 0);
    assert_eq!(r.rows.len(), 240000);
    let (total, page) = r.page(ReportFilter::All, "", 2399, 10000);
    assert_eq!(total, 240000);
    assert_eq!(page.len(), 100);
    assert_eq!(*page.last().unwrap(), 239999);
    assert_eq!(
        r.page(ReportFilter::All, "last-row", 0, 50),
        (1, vec![239999])
    );
    assert_eq!(r.page(ReportFilter::Editing, "last-row", 0, 50).0, 1);
    assert_eq!(
        d.source().len(),
        body.len() + format!("<svg xmlns='{SVG_NS}'></svg>").len()
    );
}
#[test]
fn unknown_rendering_ancestors_and_known_metadata_context_are_distinct() {
    let d = doc(&format!(
        "<g xmlns:i='{INKSCAPE_NS}' xmlns:f='urn:foreign'><i:unknown><image href='data:image/png;base64,AA=='/></i:unknown><f:unknown><path d='M0 0 L1 0'/></f:unknown><foreignObject/><metadata><f:unknown><image href='local.png'/></f:unknown></metadata><i:namedview><i:grid/></i:namedview></g>"
    ));
    let r = d.compatibility_report(PreviewProfile::cpu(), 0);
    for row in &r.rows {
        match row.locator.node {
            3 => assert!(
                row.preview_issues
                    .contains(&PreviewIssue::EmbeddedRasterLimits)
            ),
            5 | 6 => assert!(
                row.preview_issues
                    .contains(&PreviewIssue::ForeignRenderingUnverified)
            ),
            7..=11 => assert_eq!(row.preview, PreviewCapability::NotApplicable),
            _ => (),
        }
    }
    let p = r.rows.iter().find(|r| r.locator.name == "path").unwrap();
    assert!(
        p.preview_issues
            .contains(&PreviewIssue::ForeignRenderingUnverified)
    );
    let foreign = r
        .rows
        .iter()
        .find(|r| r.locator.name == "foreignObject")
        .unwrap();
    assert!(
        foreign
            .preview_issues
            .contains(&PreviewIssue::ForeignRenderingUnverified)
    );
}
#[test]
fn duplicate_observations_are_idempotent_and_node_failure_is_monotonic() {
    let d = doc("<path d='M0 0 L1 0'/>");
    let mut r = d.compatibility_report(PreviewProfile::cpu(), 3);
    let id = d.objects()[0].id;
    let a = PreviewObservation {
        token: r.token.clone(),
        subject: PreviewSubject::Object(id),
        issue: PreviewIssue::AllocationFailure("x".into()),
    };
    assert!(r.merge(a.clone()));
    let before = r.clone();
    assert!(r.merge(a));
    assert_eq!(r, before);
    assert!(r.merge(PreviewObservation {
        token: r.token.clone(),
        subject: PreviewSubject::Object(id),
        issue: PreviewIssue::RootClip
    }));
    assert_eq!(
        r.rows[d.objects()[0].node].preview,
        PreviewCapability::Unavailable
    );
}
#[test]
fn xml_line_endings_and_full_profile_are_bound() {
    for newline in ["\r", "\n", "\r\n"] {
        let d = doc(&format!("{newline}<rect id='second'/>{newline}"));
        let r = d.compatibility_report(PreviewProfile::cpu(), 2);
        assert_eq!(r.rows[1].locator.line, 2);
    }
    let d = doc("<text/>");
    let mut r = d.compatibility_report(PreviewProfile::cpu(), 2);
    let mut changed = PreviewProfile::cpu();
    changed.text_enabled = true;
    changed.images_denied = false;
    let token = d.preview_token(&changed, 2);
    assert_ne!(token, r.token);
    assert!(!r.merge(PreviewObservation {
        token,
        subject: PreviewSubject::Node(1),
        issue: PreviewIssue::RootClip
    }));
}
#[test]
fn unparsed_and_unbound_path_geometry_are_preview_unverified_without_changing_permissions() {
    for (data, syntax_valid) in [("M500 100 R550 200", false), ("M0 0 Z L1 1", true)] {
        assert_eq!(parse_commands(data).is_ok(), syntax_valid);
        let d = doc(&format!("<path d='{data}'/>"));
        let o = &d.objects()[0];
        assert!(o.path.is_none());
        assert!(
            o.guard_ids
                .iter()
                .any(|id| d.guard_facts()[id.0].code == GuardCode::OpaquePath)
        );
        let before = d.source().to_owned();
        let report = d.compatibility_report(PreviewProfile::cpu(), 0);
        let row = &report.rows[o.node];
        assert_eq!(row.preview, PreviewCapability::Limited);
        assert!(
            row.preview_issues
                .contains(&PreviewIssue::UninterpretedPathGeometry)
        );
        assert!(!row.object_affine && !row.partial_geometry);
        assert_eq!(d.source(), before);
    }
    let d = doc("<path visibility='hidden' d='M0 0 L1 1'/>");
    let row = &d.compatibility_report(PreviewProfile::cpu(), 0).rows[1];
    assert!(!row.object_affine);
    assert_eq!(row.preview, PreviewCapability::NoKnownLimitation);
}
