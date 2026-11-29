// SPDX-License-Identifier: GPL-3.0-or-later
use bezziator_core::curves::Curve;
use bezziator_svg::*;
#[test]
fn mixed_source_no_edit_is_exact_and_conversion_preserves_unrelated_payload_and_endpoints() {
    let source = include_str!("../../../fixtures/stabilization/mixed-editing.svg");
    let document = SvgDocument::parse(source).unwrap();
    assert_eq!(document.source(), source);
    let original = &document.objects()[1];
    let path = original.path.as_ref().unwrap();
    let (converted, report) = document.convert_path_arcs(original.id, 0.01).unwrap();
    assert_eq!(report.arcs, 1);
    assert!(report.cubics < 20);
    assert!(report.document_bound <= 0.01);
    assert_eq!(
        converted
            .path_text(document.objects()[0].id, PathText::Element)
            .unwrap(),
        document
            .path_text(document.objects()[0].id, PathText::Element)
            .unwrap()
    );
    let actual = converted
        .object(original.id)
        .unwrap()
        .path
        .as_ref()
        .unwrap();
    for anchor in &path.subpaths[0].anchors {
        assert_eq!(actual.anchor(anchor.id).unwrap().point, anchor.point);
    }
    let xml = roxmltree::Document::parse(source).unwrap();
    for id in ["lettering", "unmanaged-photo"] {
        let range = xml
            .descendants()
            .find(|n| n.attribute("id") == Some(id))
            .unwrap()
            .range();
        assert!(converted.source().contains(&source[range]));
    }
    assert!(
        converted
            .source()
            .contains("<example:credit>Local synthetic workflow fixture, CC0</example:credit>")
    );
    let reopened = SvgDocument::parse(converted.source()).unwrap();
    assert_eq!(
        reopened.object(original.id).unwrap().path,
        Some(actual.clone())
    );
    assert_eq!(
        converted
            .convert_path_arcs(original.id, 0.01)
            .unwrap()
            .0
            .source(),
        converted.source()
    );
}
#[test]
fn transformed_reflected_large_rotated_ellipses_meet_dense_bound_both_sweeps() {
    for (large, sweep) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
        let document=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path transform='matrix(-2 .4 .8 3 40 -20)' d='M100 80A110 65 37 {large} {sweep} 240 130' fill='none'/></svg>")).unwrap();
        let o = &document.objects()[0];
        let path = o.path.as_ref().unwrap();
        let arc = &path.subpaths[0].segments[0];
        let original = Curve::from_segment(path, arc, o.local_to_document).unwrap();
        let (converted, report) = document.convert_path_arcs(o.id, 0.002).unwrap();
        let actual = converted.object(o.id).unwrap().path.as_ref().unwrap();
        let pieces = &actual.subpaths[0].segments;
        for (i, segment) in pieces.iter().enumerate() {
            let cubic = Curve::from_segment(actual, segment, o.local_to_document).unwrap();
            for k in 0..=200 {
                let t = k as f64 / 200.;
                let a = original.at((i as f64 + t) / pieces.len() as f64).unwrap();
                let b = cubic.at(t).unwrap();
                assert!((a.x - b.x).hypot(a.y - b.y) <= report.document_bound);
            }
        }
    }
}
#[test]
fn zero_radius_coincident_closed_compound_numeric_and_source_guards() {
    for d in [
        "M0 0A0 20 0 0 1 30 20",
        "M0 0A20 20 0 0 1 0 0",
        "M0 0A20 20 0 0 1 30 20Z M50 50L80 50Z",
    ] {
        let doc =
            SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path d='{d}'/></svg>")).unwrap();
        let id = doc.objects()[0].id;
        let (result, _) = doc.convert_path_arcs(id, 0.1).unwrap();
        result.objects()[0]
            .path
            .as_ref()
            .unwrap()
            .validate()
            .unwrap();
        assert!(doc.convert_path_arcs(id, 0.).is_err());
    }
    let doc = SvgDocument::parse(format!(
        "<svg xmlns='{SVG_NS}'><path d='M100000000000000 0 A10 20 0 0 1 100000000000010 10'/></svg>"
    ))
    .unwrap();
    assert!(
        doc.convert_path_arcs(doc.objects()[0].id, 0.000001)
            .is_err()
    );
    let doc=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><style>path{{transform:scale(2)}}</style><path d='M10 10A20 20 0 0 1 30 30'/></svg>")).unwrap();
    assert!(doc.convert_path_arcs(doc.objects()[0].id, 0.1).is_err());
}

#[test]
fn compatibility_explains_exact_native_arc_node_editing_and_optional_approximation() {
    let d = SvgDocument::parse(include_str!(
        "../../../fixtures/stabilization/mixed-editing.svg"
    ))
    .unwrap();
    let report = d.compatibility_report(PreviewProfile::cpu(), 0);
    assert_eq!(report.counts.bound_paths, 2);
    assert_eq!(report.counts.partial_editable, 1);
    let row = report
        .rows
        .iter()
        .find(|r| r.locator.xml_id.as_deref() == Some("mixed-line-arc"))
        .unwrap();
    assert!(row.object_affine && row.partial_geometry);
    assert!(
        row.node_transform_notice
            .unwrap()
            .contains("No arc conversion is needed")
    );
    assert_eq!(
        report
            .page(ReportFilter::Editing, "native svg arcs stay exact", 0, 50)
            .0,
        1
    );
}

#[test]
fn known_quarter_ellipse_error_against_analytic_parameterization() {
    let d = SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path transform='matrix(-2 .4 .8 3 40 -20)' d='M100 0 A100 60 0 0 1 0 60'/></svg>")).unwrap();
    let o = &d.objects()[0];
    let (converted, report) = d.convert_path_arcs(o.id, 0.001).unwrap();
    let path = converted.object(o.id).unwrap().path.as_ref().unwrap();
    let segments = &path.subpaths[0].segments;
    for (i, segment) in segments.iter().enumerate() {
        let cubic = Curve::from_segment(path, segment, o.local_to_document).unwrap();
        for k in 0..=500 {
            let t = k as f64 / 500.;
            let angle = std::f64::consts::FRAC_PI_2 * (i as f64 + t) / segments.len() as f64;
            let exact = o
                .local_to_document
                .point(bezziator_core::Point::new(100. * angle.cos(), 60. * angle.sin()).unwrap())
                .unwrap();
            let actual = cubic.at(t).unwrap();
            assert!((exact.x - actual.x).hypot(exact.y - actual.y) <= report.document_bound);
        }
    }
}
