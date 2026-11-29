// SPDX-License-Identifier: GPL-3.0-or-later
use bezziator_svg::*;
use std::sync::Arc;
fn png() -> Vec<u8> {
    include_bytes!("../../../fixtures/reference/tiny.png").to_vec()
}
fn image() -> ReferenceImage {
    ReferenceImage {
        png: Arc::new(png()),
        width: 2,
        height: 2,
        pose: ReferencePose {
            cx: 50.,
            cy: 30.,
            scale: 10.,
            degrees: 0.,
            opacity: 0.6,
            visible: true,
            locked: true,
        },
    }
}
fn base() -> SvgDocument {
    SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='100' height='60'><rect id='background' width='100' height='60' fill='white'/><image id='unmanaged' href='personal.png'/><g transform='translate(3 4)'><path id='p' d='M0 0L20 20'/></g><metadata>opaque keep</metadata></svg>")).unwrap()
}
#[test]
fn owned_source_behind_paths_preserves_unmanaged_payload_and_path_identity() {
    let doc = base();
    let refimage = image();
    let next = doc.set_reference_image(Some(&refimage)).unwrap();
    assert!(
        next.source().find("id='background'").unwrap()
            < next.source().find("bzref:reference").unwrap()
    );
    assert!(next.source().find("bzref:reference").unwrap() < next.source().find("<g ").unwrap());
    assert_eq!(next.objects()[0].id, doc.objects()[0].id);
    assert_eq!(next.objects()[0].path, doc.objects()[0].path);
    assert_eq!(
        next.objects()[0].local_to_document,
        doc.objects()[0].local_to_document
    );
    assert!(
        next.source()
            .contains("<image id='unmanaged' href='personal.png'/>")
    );
    assert_eq!(next.reference_image().unwrap(), Some(&refimage));
    assert_eq!(
        next.set_reference_image(Some(&refimage)).unwrap().source(),
        next.source()
    );
    let reopened = SvgDocument::parse(next.source()).unwrap();
    assert_eq!(reopened.reference_image().unwrap(), Some(&refimage));
    let removed = next.set_reference_image(None).unwrap();
    assert_eq!(removed.source(), doc.source());
    let (preview, _) = next.preview_projection().unwrap();
    assert!(preview.contains("id='unmanaged' href=''"));
    assert!(preview.contains("data:image/png;base64,"));
}
#[test]
fn absent_paths_append_above_background_and_future_paths_follow_image() {
    let doc = SvgDocument::parse(format!(
        "<svg xmlns='{SVG_NS}'><rect width='300' height='150'/></svg>"
    ))
    .unwrap();
    let next = doc.set_reference_image(Some(&image())).unwrap();
    assert!(next.source().find("<rect").unwrap() < next.source().find("<image").unwrap());
    let (next, _) = next.append_path("M0 0L4 4").unwrap();
    assert!(next.source().find("<image").unwrap() < next.source().find("<path").unwrap());
    let empty = SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'/>")).unwrap();
    assert!(
        empty
            .set_reference_image(Some(&image()))
            .unwrap()
            .reference_image()
            .unwrap()
            .is_some()
    );
}
#[test]
fn invalid_ambiguous_or_unknown_owned_state_never_mutates_source() {
    let doc = base().set_reference_image(Some(&image())).unwrap();
    for source in [
        doc.source().replace("bzref:reference=", "bzref:unknown="),
        doc.source().replace("scale&quot;:10.0", "scale&quot;:-1.0"),
        doc.source()
            .replace("<image xmlns=", "<image arbitrary='keep' xmlns="),
        doc.source().replace(
            "</svg>",
            &format!(
                "{} </svg>",
                &doc.source()[doc.nodes()[doc.reference_node().unwrap()].range.clone()]
            ),
        ),
    ] {
        let parsed = SvgDocument::parse(source.clone()).unwrap();
        if source.contains("bzref:unknown") {
            assert!(parsed.reference_image().unwrap().is_none());
        } else {
            assert!(parsed.reference_image().is_err());
            assert!(parsed.set_reference_image(None).is_err());
        }
        assert_eq!(parsed.source(), source);
    }
}
#[test]
fn png_pose_and_relocation_limits_are_narrow() {
    let doc = SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='100' height='60'/>"))
        .unwrap()
        .set_reference_image(Some(&image()))
        .unwrap();
    assert!(
        doc.relocation_issues().is_empty(),
        "{:?}",
        doc.relocation_issues()
    );
    let mut r = image();
    for scale in [f64::NAN, 0., -1., 10001.] {
        r.pose.scale = scale;
        assert!(doc.set_reference_image(Some(&r)).is_err());
    }
    let mut bad = png();
    bad.truncate(bad.len() - 6);
    assert!(validate_reference_png(&bad).is_err());
    assert!(validate_reference_png(&vec![0; REFERENCE_PNG_LIMIT + 1]).is_err());
    let bad = SvgDocument::parse(doc.source().replace("width=\"2\"", "width=\"3\"")).unwrap();
    assert!(bad.reference_image().is_err());
    assert!(!bad.relocation_issues().is_empty());
}

#[test]
fn embedded_filter_image_and_internal_reference_reach_bounded_renderer() {
    let doc = base().set_reference_image(Some(&image())).unwrap();
    let href = doc.nodes()[doc.reference_node().unwrap()]
        .attributes
        .iter()
        .find(|a| a.name == "href")
        .unwrap()
        .value
        .clone();
    let source=doc.source().replace("</svg>",&format!("<defs><filter id='f'><feImage href='{href}'/></filter><filter id='internal'><feImage href='#p'/></filter></defs></svg>"));
    let doc = SvgDocument::parse(source.clone()).unwrap();
    let (preview, _) = doc.preview_projection().unwrap();
    assert!(
        preview.contains(&format!("<feImage href='{href}'/>"))
            && preview.contains("<feImage href='#p'/>")
    );
    assert_eq!(doc.source(), source);
}
#[test]
fn two_megapixel_payload_is_reused_across_pose_only_reparse() {
    let mut png = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut png, 1024, 2048);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().unwrap();
        writer
            .write_image_data(&vec![170; 1024 * 2048 * 3])
            .unwrap();
    }
    let mut r = image();
    r.png = Arc::new(png);
    r.width = 1024;
    r.height = 2048;
    let mut doc = base().set_reference_image(Some(&r)).unwrap();
    let payload = doc.reference_image().unwrap().unwrap().png.clone();
    for i in 1..=10 {
        r = doc.reference_image().unwrap().unwrap().clone();
        r.pose.cx += i as f64;
        doc = doc.set_reference_image(Some(&r)).unwrap();
        assert!(Arc::ptr_eq(
            &payload,
            &doc.reference_image().unwrap().unwrap().png
        ));
    }
    let fresh = SvgDocument::parse(doc.source()).unwrap();
    assert_eq!(
        fresh.reference_image().unwrap(),
        doc.reference_image().unwrap()
    );
    assert!(!Arc::ptr_eq(
        &payload,
        &fresh.reference_image().unwrap().unwrap().png
    ));
}
#[test]
fn fractional_reference_pose_roundtrips_exactly_in_json_and_svg_matrix() {
    for (cx, cy, scale, degrees) in [
        (
            327.57352941176464,
            216.54411764705878,
            3.5999999999999996,
            15.,
        ),
        (-327.57352941176464, -216.54411764705878, 0.036, -75.25),
        (0.1, 0.2, 1.2, 31.23456789012345),
    ] {
        let mut r = image();
        r.pose.cx = cx;
        r.pose.cy = cy;
        r.pose.scale = scale;
        r.pose.degrees = degrees;
        let json = serde_json::to_string(&r.pose).unwrap();
        let parsed: ReferencePose = serde_json::from_str(&json).unwrap();
        assert_eq!(
            parsed, r.pose,
            "JSON must preserve the binary64 authored scalars"
        );
        let m = r.pose.matrix().unwrap().values();
        let raw = format!(
            "matrix({} {} {} {} {} {})",
            m[0], m[1], m[2], m[3], m[4], m[5]
        );
        let t = raw.parse::<svgtypes::Transform>().unwrap();
        assert_eq!(
            [t.a, t.b, t.c, t.d, t.e, t.f],
            m,
            "SVG matrix scalar roundtrip"
        );
        let next = base().set_reference_image(Some(&r)).unwrap();
        assert_eq!(next.reference_image().unwrap(), Some(&r));
        assert_eq!(
            SvgDocument::parse(next.source())
                .unwrap()
                .reference_image()
                .unwrap(),
            Some(&r)
        );
    }
}
