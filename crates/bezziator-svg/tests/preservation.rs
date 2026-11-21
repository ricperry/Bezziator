// SPDX-License-Identifier: GPL-3.0-or-later
use bezziator_core::*;
use bezziator_svg::*;
use std::collections::BTreeSet;
const COMMANDS: &str = include_str!("../../../fixtures/r1/commands.svg");
fn svg(d: &str) -> String {
    format!("<svg xmlns='{SVG_NS}'><path id='p' d='{d}'/></svg>")
}
#[test]
fn all_commands_namespace_and_exact_preservation() {
    let doc = SvgDocument::parse(COMMANDS).unwrap();
    assert_eq!(doc.source(), COMMANDS);
    assert_eq!(doc.objects().len(), 2);
    let object = &doc.objects()[0];
    assert!(object.blocked.is_empty(), "{:?}", object.blocked);
    let path = object.path.as_ref().unwrap();
    assert_eq!(path.subpaths.len(), 2);
    assert!(path.subpaths.iter().all(|s| s.closed));
    assert_eq!(object.fill_rule, "evenodd");
    assert!(
        path.subpaths[0]
            .segments
            .iter()
            .any(|s| matches!(s.kind, SegmentKind::Quadratic { .. }))
    );
    assert!(
        path.subpaths[0]
            .segments
            .iter()
            .any(|s| matches!(s.kind, SegmentKind::Arc { .. }))
    );
    let node = &doc.nodes()[object.node];
    assert!(node.attributes.iter().any(|a| a.namespace.as_deref()
        == Some("urn:bezziator:fixture:foreign")
        && a.name == "d"
        && a.value == "foreign"));
    let same = doc.replace_geometry(object.id, path).unwrap();
    assert_eq!(same, doc);
    let transformed = doc
        .transform_objects(&BTreeSet::from([object.id]), translation(2., 3.).unwrap())
        .unwrap();
    assert!(
        transformed
            .source()
            .contains("<?bezziator-fixture original?>")
    );
    assert!(transformed.source().contains("<![CDATA[opaque < & >]]>"));
    assert!(transformed.source().contains("d='m0 0 10 10 h5 v-3"));
    assert_eq!(transformed.objects()[0].path, object.path);
}
#[test]
fn lexical_spans_cover_compact_numbers_flags_and_implicit_commands() {
    let raw = "m1e1-.5 2.5.5h2 3v4 5c1 2 3 4 5 6 1 2 3 4 5 6s1 2 3 4q1 2 3 4t1 2a2 3 0 0110-2z";
    let (spans, ops) = parse_commands(raw).unwrap();
    assert_eq!(spans.len(), ops.len());
    assert!(spans.iter().any(|s| !s.explicit));
    for span in spans {
        assert!(span.range.end <= raw.len());
        for value in span.operands {
            assert!(!raw[value].is_empty());
        }
    }
}
#[test]
fn geometry_patch_preserves_independent_source_and_validates_ids() {
    let doc = SvgDocument::parse(svg("M0 0 C1 2 3 4 5 6 S7 8 9 10 L 90,91  L 92,93")).unwrap();
    let object = &doc.objects()[0];
    let mut desired = object.path.clone().unwrap();
    if let SegmentKind::Cubic { second, .. } = &mut desired.subpaths[0].segments[0].kind {
        second.x += 2.;
    }
    let result = doc.replace_geometry(object.id, &desired).unwrap();
    assert!(
        result
            .source()
            .contains("C1 2 5 4 5 6 C7 8 7 8 9 10 L 90,91  L 92,93"),
        "{}",
        result.source()
    );
    assert_eq!(result.objects()[0].path, Some(desired.clone()));
    assert_eq!(result.allocator(), doc.allocator());
    desired.subpaths[0].anchors[0].id = AnchorId(999);
    assert!(doc.replace_geometry(object.id, &desired).is_err());
}
#[test]
fn implicit_relative_context_rewrites_only_dependency_closure() {
    let doc = SvgDocument::parse(svg("m0 0 10 10 20 20 L 100,100")).unwrap();
    let o = &doc.objects()[0];
    let mut path = o.path.clone().unwrap();
    for a in &mut path.subpaths[0].anchors {
        a.point.x += 1.;
        a.point.y += 1.;
    }
    let result = doc.replace_geometry(o.id, &path).unwrap();
    assert_eq!(result.objects()[0].path, Some(path));
    assert!(result.source().contains("M1 1 L11 11 L31 31 L101 101"));
    // Independent absolute command stays byte-exact when only the initial anchor moves.
    let mut path = o.path.clone().unwrap();
    path.subpaths[0].anchors[0].point.x = 1.;
    let result = doc.replace_geometry(o.id, &path).unwrap();
    assert!(result.source().contains("L 100,100"));
    assert_eq!(result.objects()[0].path, Some(path));
}
#[test]
fn smooth_quadratic_and_horizontal_repeat_context() {
    for raw in [
        "M0 0 H10 20 30 L40 40",
        "M0 0 Q1 2 3 4 T5 6 7 8 L40 40",
        "M0 0 C1 2 3 4 5 6 S7 8 9 10 11 12 13 14 L40 40",
    ] {
        let doc = SvgDocument::parse(svg(raw)).unwrap();
        let o = &doc.objects()[0];
        let mut path = o.path.clone().unwrap();
        path.subpaths[0].anchors[1].point.y += 1.;
        let result = doc.replace_geometry(o.id, &path).unwrap();
        assert_eq!(result.objects()[0].path, Some(path));
        assert!(result.source().contains("L40 40"));
    }
}
#[test]
fn raw_decoded_offset_mismatches_block_without_data_loss() {
    for d in ["M0&#x20;0 L1 2", "M0 0\r\n L1 2", "M0 0\tL1 2"] {
        let input = svg(d);
        let doc = SvgDocument::parse(&input).unwrap();
        let o = &doc.objects()[0];
        assert!(!o.partial_blocked.is_empty());
        assert!(
            doc.replace_geometry(o.id, o.path.as_ref().unwrap())
                .is_err()
        );
        assert_eq!(doc.source(), input);
        assert!(
            doc.transform_objects(&BTreeSet::from([o.id]), translation(1., 0.).unwrap())
                .is_ok()
        );
    }
}
#[test]
fn full_attribute_ranges_handle_namespace_alias_and_long_equals_whitespace() {
    let spaces = " ".repeat(300);
    let input = format!(
        "<svg xmlns='{SVG_NS}' xmlns:f='urn:f'><path f:d='opaque' d{spaces}={spaces}'M0 0 L1 2'/></svg>"
    );
    let doc = SvgDocument::parse(&input).unwrap();
    let o = &doc.objects()[0];
    let mut path = o.path.clone().unwrap();
    path.subpaths[0].anchors[1].point.x = 4.;
    let result = doc.replace_geometry(o.id, &path).unwrap();
    assert_eq!(result.source(), input.replace("M0 0 L1 2", "M0 0 L4 2"));
}
#[test]
fn root_transform_is_outside_viewbox_and_nested_maps_are_separate() {
    let doc = SvgDocument::parse(include_str!("../../../fixtures/r1/nested.svg")).unwrap();
    let o = &doc.objects()[0];
    let p = o.path.as_ref().unwrap().subpaths[0].anchors[0].point;
    assert_eq!(
        o.local_to_document.point(p).unwrap(),
        Point::new(20., -1.).unwrap()
    );
    assert_eq!(
        doc.document_to_viewport()
            .unwrap()
            .point(Point::new(20., -1.).unwrap())
            .unwrap(),
        Point::new(70., -1.).unwrap()
    );
    let input = format!(
        "<svg xmlns='{SVG_NS}' width='200' height='100' viewBox='0 0 100 100' transform='scale(2)'><path d='M0 0L1 2'/></svg>"
    );
    let doc = SvgDocument::parse(input).unwrap();
    assert_eq!(
        doc.objects()[0].local_to_document.values(),
        Affine::<Local, Document>::identity().values()
    );
    assert_eq!(
        doc.document_to_viewport()
            .unwrap()
            .point(Point::new(0., 0.).unwrap())
            .unwrap(),
        Point::new(100., 0.).unwrap()
    );
}
#[test]
fn preservation_and_conservative_dependency_guards() {
    let cases = [
        format!(
            "<g xmlns:i='{INKSCAPE_NS}' i:path-effect='#effect'><path id='p' d='M0 0L1 1'/></g>"
        ),
        format!(
            "<defs xmlns:i='{INKSCAPE_NS}'><i:path-effect id='effect' effect='clone_original' linkeditem='#p'/></defs><path id='p' d='M0 0L1 1'/><path xmlns:i='{INKSCAPE_NS}' i:path-effect='#effect' d='M0 0L1 1'/>"
        ),
        "<style>path {d:path('M0 0L5 5')}</style><path d='M0 0L1 1'/>".into(),
        "<path d='M0 0L1 1'><animate attributeName='d'/></path>".into(),
        "<path id='p' d='M0 0L1 1'/><use href='#p'/>".into(),
        "<path id='same' d='M0 0L1 1'/><path id='same' d='M2 2L3 3'/>".into(),
        "<symbol><path d='M0 0L1 1'/></symbol>".into(),
        "<path style='transform:translate(10px)' d='M0 0L1 1'/>".into(),
    ];
    for body in cases {
        let input = format!("<svg xmlns='{SVG_NS}'>{body}</svg>");
        let doc = SvgDocument::parse(&input).unwrap();
        for o in doc.objects() {
            assert!(!o.blocked.is_empty(), "{input}");
            assert!(
                doc.transform_objects(&BTreeSet::from([o.id]), translation(1., 0.).unwrap())
                    .is_err()
            );
        }
        assert_eq!(doc.source(), input);
    }
}
#[test]
fn ancestor_display_visibility_and_inline_precedence() {
    let input = format!(
        "<svg xmlns='{SVG_NS}'><g visibility='hidden'><path visibility='visible' style='display:inline;visibility:visible' d='M0 0L1 1'/></g><g display='none'><path display='inline' d='M0 0L1 1'/></g><path display='none' style='display:inline' d='M0 0L1 1'/></svg>"
    );
    let d = SvgDocument::parse(input).unwrap();
    assert!(d.objects()[0].visible);
    assert!(!d.objects()[1].visible);
    assert!(d.objects()[2].visible);
}
#[test]
fn opaque_malformed_paths_and_metadata_are_never_dropped() {
    let input = format!(
        "<svg xmlns='{SVG_NS}' xmlns:s='{SODIPODI_NS}'><path id='bad' d='M1 nope'/><path s:nodetypes='cc' d='M0 0L1 1'/><path d='M0 0 Z L1 1'/></svg>"
    );
    let d = SvgDocument::parse(&input).unwrap();
    assert!(d.objects()[0].path.is_none());
    assert!(d.objects()[2].path.is_none());
    assert!(d.objects()[1].partial_blocked.is_empty());
    assert_eq!(d.objects()[1].nodetypes.codes.as_deref(), Some("cc"));
    assert_eq!(d.source(), input);
}
#[test]
fn parse_limits_and_invalid_geometry_fail_safely() {
    assert!(
        SvgDocument::parse(format!(
            "<!DOCTYPE svg [<!ENTITY x SYSTEM 'file:///no'>]><svg xmlns='{SVG_NS}'/>"
        ))
        .is_err()
    );
    assert!(
        SvgDocument::parse(format!(
            "<svg xmlns='{SVG_NS}'>{}{}</svg>",
            "<g>".repeat(260),
            "</g>".repeat(260)
        ))
        .is_err()
    );
    assert!(SvgDocument::parse(svg(&format!("M{} 0", "1".repeat(1024 * 1024)))).is_err());
    let d = SvgDocument::parse(svg("M0 0L1 2")).unwrap();
    let o = &d.objects()[0];
    let mut p = o.path.clone().unwrap();
    p.subpaths[0].anchors[0].point.x = f64::NAN;
    assert!(d.replace_geometry(o.id, &p).is_err());
    let mut p = o.path.clone().unwrap();
    p.subpaths[0].segments[0].start = p.subpaths[0].segments[0].end;
    assert!(d.replace_geometry(o.id, &p).is_err());
}

#[test]
fn rewritten_numbers_cannot_merge_with_retained_implicit_tokens() {
    let doc = SvgDocument::parse(svg("M0 0L.5.5.5.5L40 40")).unwrap();
    let o = &doc.objects()[0];
    let mut p = o.path.clone().unwrap();
    p.subpaths[0].anchors[1].point = Point::new(1., 1.).unwrap();
    let result = doc.replace_geometry(o.id, &p).unwrap();
    assert_eq!(result.objects()[0].path, Some(p));
    assert!(result.source().contains("L1 1 .5.5L40 40"));
}
#[test]
fn utf8_and_viewport_syntax_are_bounded_and_reported() {
    assert!(
        SvgDocument::parse(format!(
            "<?xml version='1.0' encoding='ISO-8859-1'?><svg xmlns='{SVG_NS}'/>"
        ))
        .is_err()
    );
    let input = format!(
        "<svg xmlns='{SVG_NS}' viewBox='0 0 10 10' preserveAspectRatio='xMidYMid meet invalid'><path d='M0 0L1 1'/></svg>"
    );
    let d = SvgDocument::parse(input).unwrap();
    assert!(!d.objects()[0].blocked.is_empty());
    for attributes in [
        "viewBox='0 0 10 10 99'",
        "viewBox='0 0 10 10' preserveAspectRatio='none invalid'",
    ] {
        let input = format!("<svg xmlns='{SVG_NS}' {attributes}><path d='M0 0L1 1'/></svg>");
        assert!(
            !SvgDocument::parse(input).unwrap().objects()[0]
                .blocked
                .is_empty()
        );
    }
}

#[test]
fn accepted_depth_boundary_remains_parseable() {
    let source = format!(
        "<svg xmlns='{SVG_NS}'>{}<path d='M0 0L1 1'/>{}</svg>",
        "<g>".repeat(254),
        "</g>".repeat(254)
    );
    assert_eq!(SvgDocument::parse(source).unwrap().objects().len(), 1);
    let too_deep = format!(
        "<svg xmlns='{SVG_NS}'>{}<path d='M0 0L1 1'/>{}</svg>",
        "<g>".repeat(255),
        "</g>".repeat(255)
    );
    assert!(SvgDocument::parse(too_deep).is_err());
}
