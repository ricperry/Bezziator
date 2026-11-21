// SPDX-License-Identifier: GPL-3.0-or-later
use bezziator_core::*;
use bezziator_svg::*;
use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};
fn control() -> ConversionControl {
    ConversionControl {
        cancel: ConversionCancel::default(),
        deadline: Instant::now() + Duration::from_secs(2),
    }
}
fn doc(d: &str) -> SvgDocument {
    SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path id='curve' fill-rule='evenodd' data-keep='opaque' d='{d}'/></svg>")).unwrap()
}
fn convert(d: &SvgDocument) -> QuadraticConversion {
    d.convert_quadratics(
        &d.objects().iter().map(|o| o.id).collect(),
        0.01,
        &control(),
        0,
    )
    .unwrap()
}
#[test]
fn relative_implicit_reflections_dependency_closure_and_identity() {
    let d = doc("m0 0 q3 6 6 0 3 -6 6 0 t6 0 s2 3 4 0 L30 2 A4 5 0 0 1 34 7 z M50 0L60 0");
    let old = d.objects()[0].path.as_ref().unwrap();
    let result = convert(&d);
    let new = result.document.unwrap();
    let p = new.objects()[0].path.as_ref().unwrap();
    assert!(new.source().contains("L30 2 A4 5 0 0 1 34 7 z M50 0L60 0"));
    assert!(new.source().contains("data-keep='opaque'"));
    assert!(!new.source().contains("edit-state"));
    assert!(!new.source().contains("nodetypes"));
    assert_eq!(result.proposal.objects[0].q_count, 2);
    assert_eq!(result.proposal.objects[0].t_count, 1);
    assert!(result.proposal.objects[0].dependency_rewrites >= 1);
    for (a, b) in old.subpaths.iter().zip(&p.subpaths) {
        assert_eq!(a.id, b.id);
        assert_eq!(a.closed, b.closed);
        assert_eq!(a.anchors, b.anchors);
        for (x, y) in a.segments.iter().zip(&b.segments) {
            assert_eq!((x.id, x.start, x.end), (y.id, y.start, y.end));
            if !matches!(x.kind, SegmentKind::Quadratic { .. }) {
                assert_eq!(x.kind, y.kind)
            }
        }
    }
    assert_eq!(result.proposal.objects[0].xml_id.as_deref(), Some("curve"));
    assert_eq!(result.proposal.objects[0].materialized_sides, 6);
}
#[test]
fn overflow_raw_reuse_canonicalizes_finite_desired_and_constant_bound_zero() {
    let d = doc("M1e308 0 Q1e308 0 1e308 0 S1e308 0 1e308 0");
    let r = convert(&d);
    assert_eq!(r.proposal.certified_bound, 0.);
    let n = r.document.unwrap();
    assert_eq!(n.source().matches('C').count(), 2);
    assert_eq!(r.proposal.objects[0].dependency_rewrites, 1);
}
#[test]
fn no_quadratic_is_true_noop_and_all_selected_guards_checked() {
    let d = doc("M0 0 L3 0 C4 0 5 0 6 0");
    let r = convert(&d);
    assert!(r.document.is_none());
    assert_eq!(r.proposal.before_sha256, r.proposal.after_sha256);
    let d=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path d='M0 0Q3 6 6 0'/><path visibility='hidden' d='M0 0L1 1'/></svg>")).unwrap();
    let before = d.source().to_string();
    assert!(
        d.convert_quadratics(
            &d.objects().iter().map(|o| o.id).collect(),
            0.01,
            &control(),
            0
        )
        .is_err()
    );
    assert_eq!(d.source(), before);
}
#[test]
fn host_raw_css_lpe_and_numeric_failures_are_atomic() {
    for svg in [
        format!(
            "<svg xmlns='{SVG_NS}' xmlns:s='http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd'><path s:nodetypes='ccc' d='M0 0Q1 2 3 0'/></svg>"
        ),
        format!(
            "<svg xmlns='{SVG_NS}'><style>path{{fill:red}}</style><path d='M0 0Q1 2 3 0'/></svg>"
        ),
        format!("<svg xmlns='{SVG_NS}'><path d='M0 0&#32;Q1 2 3 0'/></svg>"),
        format!(
            "<svg xmlns='{SVG_NS}' xmlns:i='http://www.inkscape.org/namespaces/inkscape'><path i:path-effect='#effect' d='M0 0Q1 2 3 0'/></svg>"
        ),
    ] {
        let d = SvgDocument::parse(&svg).unwrap();
        assert!(
            d.convert_quadratics(
                &d.objects().iter().map(|o| o.id).collect(),
                0.01,
                &control(),
                0
            )
            .is_err()
        );
        assert_eq!(d.source(), svg);
    }
    let d = doc("M1e308 0Q-1e308 0 1e308 0");
    assert!(
        d.convert_quadratics(&BTreeSet::from([d.objects()[0].id]), 0.01, &control(), 0)
            .is_err()
    );
}
#[test]
fn cancel_deadline_and_per_object_cap_before_rewrite() {
    let d = doc("M0 0Q1 2 3 0");
    let c = control();
    c.cancel.cancel();
    assert!(
        d.convert_quadratics(&BTreeSet::from([d.objects()[0].id]), 0.01, &c, 0)
            .is_err()
    );
    let c = ConversionControl {
        cancel: ConversionCancel::default(),
        deadline: Instant::now() - Duration::from_secs(1),
    };
    assert!(
        d.convert_quadratics(&BTreeSet::from([d.objects()[0].id]), 0.01, &c, 0)
            .is_err()
    );
    let large = doc(&format!("M0 0{}", "Q1 2 3 0".repeat(16385)));
    let e = large
        .convert_quadratics(
            &BTreeSet::from([large.objects()[0].id]),
            0.01,
            &control(),
            0,
        )
        .err()
        .unwrap();
    assert!(e.0.contains("per-object"));
}
#[test]
fn measured_attribute_expansion_rejects_before_output_allocation() {
    let d = doc(&format!("M1e308 0{}", " Q1e308 0 1e308 0".repeat(1200)));
    let err = d
        .convert_quadratics(&BTreeSet::from([d.objects()[0].id]), 0.01, &control(), 0)
        .err()
        .unwrap();
    assert!(err.0.contains("attribute"), "{}", err.0);
}
#[test]
fn receipt_path_paging_searches_full_ids_and_covers_last_row() {
    let paths = (0..125)
        .map(|i| format!("<path id='quadratic-path-{i}' d='M0 0Q3 6 6 0'/>"))
        .collect::<String>();
    let d = SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'>{paths}</svg>")).unwrap();
    let r = convert(&d);
    assert_eq!(r.proposal.page("", 2, 100), (125, (100..125).collect()));
    assert_eq!(r.proposal.page("QUADRATIC-PATH-124", 0, 50), (1, vec![124]));
    let id = r.proposal.objects[124].segments[0].0.to_string();
    assert!(r.proposal.page(&id, 0, 50).1.contains(&124));
}
