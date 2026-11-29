// SPDX-License-Identifier: GPL-3.0-or-later
use bezziator_core::*;
use bezziator_svg::*;
fn target() -> SvgDocument {
    SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='200' height='160' fill='red' stroke='blue' stroke-width='8'><metadata>keep destination opaque</metadata><path id='p' d='M10 10L30 30'/></svg>")).unwrap()
}
fn source() -> SvgDocument {
    SvgDocument::parse(format!("<s:svg xmlns:s='{SVG_NS}' xmlns:xlink='http://www.w3.org/1999/xlink' width='120' height='100' viewBox='0 0 60 50' fill='url(#grad)' color='green'><s:title id='title'>Import title</s:title><s:defs><s:linearGradient id='base'><s:stop offset='0' stop-color='red'/><s:stop offset='1' stop-color='blue'/></s:linearGradient><s:linearGradient id='grad' xlink:href='#base'/></s:defs><s:g transform='translate(2 3)'><s:path id='p' aria-labelledby='title' fill-rule='evenodd' d='M10 10H40V30H10Z M15 15V25H30V15Z'/><s:path d='M10 35C15 30 25 30 30 35' fill='none' stroke='currentColor' stroke-width='1'/></s:g></s:svg>")).unwrap()
}
/// A reviewed subset preserves path context, leaves originals exact and rejects
/// removed dependencies or unsupported ancestors rather than guessing appearance.
#[test]
fn explicit_mixed_path_subset_preserves_original_and_dependency_guards() {
    let original = include_str!("../../../fixtures/stabilization/mixed-visible.svg");
    let source = SvgDocument::parse(original).unwrap();
    let (candidate, omitted) = source.path_import_subset().unwrap();
    assert_eq!(source.source(), original);
    assert_eq!(
        omitted,
        ["metadata", "text #lettering", "image #embedded-artwork"]
    );
    assert_eq!(candidate.objects().len(), 2);
    let destination = target();
    let result = destination
        .import_svg(
            &candidate,
            destination.import_placement(&candidate).unwrap(),
        )
        .unwrap();
    assert_eq!(result.objects.len(), 2);
    for (before, id) in candidate.objects().iter().zip(&result.objects) {
        let after = result.document.object(*id).unwrap();
        assert_eq!(
            before.path.as_ref().unwrap().subpaths.len(),
            after.path.as_ref().unwrap().subpaths.len()
        );
    }
    for body in [
        "<text id='removed'>paint</text><path fill='url(#removed)' d='M0 0L1 1'/>",
        "<g filter='url(#f)'><path d='M0 0L1 1'/><text>omit</text></g>",
        "<g><path d='M0 0L1 1'/></g><style>path { fill:red }</style>",
    ] {
        let d = SvgDocument::parse(format!(
            "<svg xmlns='{SVG_NS}' width='20' height='20'>{body}</svg>"
        ))
        .unwrap();
        // Stylesheets influence surviving paths and must never be silently omitted.
        assert!(
            d.path_import_subset()
                .and_then(|(s, _)| destination.import_svg(&s, destination.import_placement(&s)?))
                .is_err()
        );
    }
}
#[test]
fn import_complete_group_gradient_refs_compounds_and_root_defaults_repeatedly() {
    let t = target();
    let s = source();
    let placement = t.import_placement(&s).unwrap();
    let result = t.import_svg(&s, placement).unwrap();
    assert_eq!(result.objects.len(), 2);
    let next = &result.document;
    let old = next.object(t.objects()[0].id).unwrap();
    assert_eq!(old.path, t.objects()[0].path);
    assert_eq!(old.local_to_document, t.objects()[0].local_to_document);
    assert!(
        next.source()
            .contains("<metadata>keep destination opaque</metadata>")
    );
    assert!(next.source().contains("Import title"));
    assert!(!next.source().contains("href='#base'"));
    assert!(
        next.nodes()
            .iter()
            .flat_map(|n| &n.attributes)
            .any(|a| a.name == "aria-labelledby" && a.value.starts_with("bezziator-import-"))
    );
    let imported = next.object(result.objects[0]).unwrap();
    assert_eq!(imported.path.as_ref().unwrap().subpaths.len(), 2);
    assert_eq!(imported.fill_rule, "evenodd");
    assert!(next.source().contains("stroke=\"none\""));
    let again = next.import_svg(&s, placement).unwrap();
    assert_eq!(again.document.objects().len(), 5);
    assert!(again.objects.iter().all(|id| !result.objects.contains(id)));
    let reopened = SvgDocument::parse(again.document.source()).unwrap();
    for id in again.objects {
        assert_eq!(
            reopened.object(id).unwrap().path,
            again.document.object(id).unwrap().path
        );
    }
}
#[test]
fn native_authored_modes_and_raw_d_are_rekeyed_without_changing_geometry() {
    let mut alloc = IdAllocator::default();
    let (object, path) = bezziator_core::primitives::primitive(
        bezziator_core::primitives::Primitive::Circle,
        Point::new(60., 50.).unwrap(),
        30.,
        &mut alloc,
    )
    .unwrap();
    let original = SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='120' height='100'/>"))
        .unwrap()
        .append_authored_path(object, &path)
        .unwrap();
    let t = target();
    let result = t
        .import_svg(&original, Affine::new([1., 0., 0., 1., 0., 0.]).unwrap())
        .unwrap();
    let added = result.document.object(result.objects[0]).unwrap();
    assert_ne!(added.id, object);
    assert!(added.has_authoritative_state());
    let p = added.path.as_ref().unwrap();
    assert_eq!(p.subpaths[0].anchors.len(), 4);
    for (a, b) in p.subpaths[0].anchors.iter().zip(&path.subpaths[0].anchors) {
        assert_eq!(
            (a.point, a.incoming, a.outgoing, a.symmetrical),
            (b.point, b.incoming, b.outgoing, b.symmetrical)
        );
        assert_ne!(a.id, b.id);
    }
}
#[test]
fn unsupported_and_crop_dependent_sources_fail_atomically() {
    let t = target();
    let source = t.source().to_string();
    for body in [
        "<style>path{fill:red}</style><path d='M10 10L20 20'/>",
        "<image href='x.png'/><path d='M10 10L20 20'/>",
        "<path d='M-10 -10L50 50'/>",
        "<path fill='url(#missing)' d='M10 10H20V20Z'/>",
        "<path data-ref='x' d='M10 10L20 20'/>",
        "<g xml:base='other/'><path d='M10 10L20 20'/></g>",
    ] {
        let s = SvgDocument::parse(format!(
            "<svg xmlns='{SVG_NS}' width='100' height='100'>{body}</svg>"
        ))
        .unwrap();
        assert!(
            t.import_svg(&s, Affine::<Viewport, Document>::identity())
                .is_err(),
            "{body}"
        );
        assert_eq!(t.source(), source);
    }
}
#[test]
fn default_placement_preserves_css_pixel_geometry_under_mm_nonuniform_target_viewbox() {
    let t=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='100mm' height='60mm' viewBox='-20 30 200 50' preserveAspectRatio='none' transform='translate(7 9)'/>")).unwrap();
    let s=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='100' height='80' viewBox='10 20 100 80' transform='translate(3 4)'><path d='M30 40C30 30 50 30 50 40'/></svg>")).unwrap();
    let result = t.import_svg(&s, t.import_placement(&s).unwrap()).unwrap();
    let added = result.document.object(result.objects[0]).unwrap();
    let actual = added
        .local_to_document
        .then(t.document_to_viewport().unwrap())
        .unwrap();
    let original = s.objects()[0]
        .local_to_document
        .then(s.document_to_viewport().unwrap())
        .unwrap();
    for i in 0..4 {
        assert!((actual.values()[i] - original.values()[i]).abs() < 1e-12);
    }
    let center = t
        .document_to_viewport()
        .unwrap()
        .point(t.document_center().unwrap())
        .unwrap();
    let p = Point::new(30., 40.).unwrap();
    let old = original.point(p).unwrap();
    let new = actual.point(p).unwrap();
    assert!((new.x - (old.x + center.x - 50.)).abs() < 1e-10);
    assert!((new.y - (old.y + center.y - 40.)).abs() < 1e-10);
}
#[test]
fn quadratic_smooth_quadratic_and_arc_commands_remain_unconverted() {
    let d = "M20 30Q30 10 40 30T60 30A10 8 20 0 1 75 45L75 60H20Z";
    let source = SvgDocument::parse(format!(
        "<svg xmlns='{SVG_NS}' width='100' height='100'><path d='{d}'/></svg>"
    ))
    .unwrap();
    let t = target();
    let result = t
        .import_svg(&source, t.import_placement(&source).unwrap())
        .unwrap();
    assert!(result.document.source().contains(&format!("d='{d}'")));
    let path = result
        .document
        .object(result.objects[0])
        .unwrap()
        .path
        .as_ref()
        .unwrap();
    assert_eq!(
        path.subpaths[0]
            .segments
            .iter()
            .filter(|s| matches!(s.kind, SegmentKind::Quadratic { .. }))
            .count(),
        2
    );
    assert_eq!(
        path.subpaths[0]
            .segments
            .iter()
            .filter(|s| matches!(s.kind, SegmentKind::Arc { .. }))
            .count(),
        1
    );
}
#[test]
fn opaque_private_attributes_are_never_overwritten_even_when_hidden_or_in_defs() {
    let mut ids = IdAllocator::default();
    let (id, path) = bezziator_core::primitives::primitive(
        bezziator_core::primitives::Primitive::Circle,
        Point::new(50., 50.).unwrap(),
        30.,
        &mut ids,
    )
    .unwrap();
    let good = SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='100' height='100'/>"))
        .unwrap()
        .append_authored_path(id, &path)
        .unwrap();
    let state = good.nodes()[good.objects()[0].node]
        .attributes
        .iter()
        .find(|a| a.name == "edit-state")
        .unwrap();
    let target = target();
    let before = target.source().to_string();
    for bad in [
        "{broken".to_string(),
        state.value.replace("\"v\":1", "\"v\":99"),
        state
            .value
            .replace("\"d_sha256\":\"", "\"d_sha256\":\"stale"),
        state.value.replace("\"v\":1,", "\"v\":1,\"opaque\":7,"),
    ] {
        let mut text = good.source().to_string();
        text.replace_range(
            state.value_range.clone(),
            &bad.replace('&', "&amp;").replace('"', "&quot;"),
        );
        for tag in ["g", "defs"] {
            let open = if tag == "g" {
                "<g display='none'><path".to_string()
            } else {
                format!("<{tag}><path")
            };
            let text = text
                .replace("<path", &open)
                .replace("</svg>", &format!("</{tag}><path d='M10 10L20 20'/></svg>"));
            let incoming = SvgDocument::parse(text).unwrap();
            assert!(
                target
                    .import_svg(&incoming, target.import_placement(&incoming).unwrap())
                    .unwrap_err()
                    .to_string()
                    .contains("metadata")
            );
            assert_eq!(target.source(), before);
        }
    }
}
#[test]
fn crop_planes_relative_dashes_and_numeric_zero_gradient_coordinates() {
    let t = target();
    for body in [
        "<path stroke='black' stroke-dasharray='5 5' stroke-dashoffset='1em' d='M10 20L40 20'/>",
        "<path stroke='black' stroke-dasharray='1ex 5' d='M10 20L40 20'/>",
    ] {
        let incoming = SvgDocument::parse(format!(
            "<svg xmlns='{SVG_NS}' width='100' height='100'>{body}</svg>"
        ))
        .unwrap();
        assert!(
            t.import_svg(&incoming, t.import_placement(&incoming).unwrap())
                .is_err()
        );
    }
    let incoming=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='100' height='100' transform='translate(50 0)'><path d='M-30 20H-10V40H-30Z'/></svg>")).unwrap();
    assert!(
        t.import_svg(&incoming, t.import_placement(&incoming).unwrap())
            .is_err()
    );
    let source = format!(
        "<svg xmlns='{SVG_NS}' width='100' height='100'><defs><linearGradient id='g' gradientUnits='userSpaceOnUse' x1='0' y1='0' x2='50' y2='0'><stop offset='0' stop-color='red'/><stop offset='1' stop-color='blue'/></linearGradient></defs><path fill='url(#g)' stroke-width='0' d='M10 10H50V50H10Z'/></svg>"
    );
    let incoming = SvgDocument::parse(&source).unwrap();
    assert!(
        t.import_svg(&incoming, t.import_placement(&incoming).unwrap())
            .is_ok()
    );
    let relative = SvgDocument::parse(source.replace("x2='50'", "x2='100%' ")).unwrap();
    assert!(
        t.import_svg(&relative, t.import_placement(&relative).unwrap())
            .is_err()
    );
}
#[test]
fn destination_xml_ids_are_reserved_for_wrapper_and_public_identity_allocation() {
    let t=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='200' height='160'><metadata xml:id='bezziator-import'>preserve</metadata><path d='M10 10L20 20'/></svg>")).unwrap();
    let s = source();
    let result = t.import_svg(&s, t.import_placement(&s).unwrap()).unwrap();
    assert!(
        result
            .document
            .source()
            .contains("<metadata xml:id='bezziator-import'>preserve</metadata>")
    );
    assert!(
        !result
            .document
            .nodes()
            .iter()
            .flat_map(|n| &n.attributes)
            .any(|a| a.namespace.is_none() && a.name == "id" && a.value == "bezziator-import")
    );
}
#[test]
fn presentation_attributes_do_not_get_promoted_into_blocking_inline_style() {
    let incoming=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='100' height='100' color='green'><path shape-rendering='crispEdges' color='blue' color-interpolation='linearRGB' style='fill:red;stroke:none' d='M10 10H40V40H10Z'/></svg>")).unwrap();
    incoming
        .check_editable(incoming.objects()[0].id, true)
        .unwrap();
    let target = target();
    let result = target
        .import_svg(&incoming, target.import_placement(&incoming).unwrap())
        .unwrap();
    result
        .document
        .check_editable(result.objects[0], true)
        .unwrap();
    let node = &result.document.nodes()[result.document.object(result.objects[0]).unwrap().node];
    let style = node.attributes.iter().find(|a| a.name == "style").unwrap();
    assert!(!style.value.contains("shape-rendering") && !style.value.contains("color"));
    assert!(
        node.attributes
            .iter()
            .any(|a| a.name == "shape-rendering" && a.value == "crispEdges")
    );
}
#[test]
fn imported_defaults_allow_relocation_without_waiving_unsafe_values_or_unknown_attributes() {
    let target =
        SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='200' height='160'/>")).unwrap();
    let source=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='100' height='80'><defs><linearGradient id='g'><stop offset='0' stop-color='red'/><stop offset='1' stop-color='blue'/></linearGradient></defs><path fill='url(#g)' d='M10 10H40V40H10Z'/></svg>")).unwrap();
    let first = target
        .import_svg(&source, target.import_placement(&source).unwrap())
        .unwrap();
    let second = first
        .document
        .import_svg(&source, first.document.import_placement(&source).unwrap())
        .unwrap();
    assert!(
        second.document.relocation_issues().is_empty(),
        "{:?}",
        second.document.relocation_issues()
    );
    for attribute in [
        "paint-order='url(other.svg#p)'",
        "shape-rendering='url(other.svg#p)'",
        "color-interpolation='url(other.svg#p)'",
        "paint-order='fill\\stroke'",
        "unresolved-ref='other.svg#p'",
    ] {
        let source = format!("<svg xmlns='{SVG_NS}'><path {attribute} d='M10 10L20 20'/></svg>");
        let unsafe_doc = SvgDocument::parse(source.clone()).unwrap();
        assert!(!unsafe_doc.relocation_issues().is_empty(), "{attribute}");
        assert_eq!(unsafe_doc.source(), source);
    }
}
