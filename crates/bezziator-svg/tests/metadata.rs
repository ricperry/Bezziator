// SPDX-License-Identifier: GPL-3.0-or-later
use bezziator_core::*;
use bezziator_svg::*;
use serde_json::Value;
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
fn authored() -> SvgDocument {
    let d=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path xmlns:bzstate0='urn:foreign' bzstate0:keep='unchanged' d='M0 0L10 0'/></svg>")).unwrap();
    let o = &d.objects()[0];
    d.author_geometry(o.id, o.path.as_ref().unwrap()).unwrap()
}
fn state(doc: &SvgDocument) -> String {
    let p = roxmltree::Document::parse(doc.source()).unwrap();
    p.descendants()
        .find_map(|n| n.attribute(("urn:bezziator:document:1", "edit-state")))
        .unwrap()
        .into()
}
fn modify(doc: &SvgDocument, f: impl FnOnce(&mut Value)) -> SvgDocument {
    let raw = state(doc);
    let mut v: Value = serde_json::from_str(&raw).unwrap();
    f(&mut v);
    SvgDocument::parse(doc.source().replace(&escape(&raw), &escape(&v.to_string()))).unwrap()
}
#[test]
fn v1_roundtrip_unknown_nested_keys_escaping_and_namespace_collision() {
    let d = authored();
    assert!(d.source().contains("xmlns:bzstate1="));
    assert!(d.source().contains("bzstate0:keep='unchanged'"));
    assert!(d.objects()[0].partial_blocked.is_empty());
    let d = modify(&d, |v| {
        v["note"] = Value::String("< & \" ' unknown".into());
        v["subpaths"][0]["extension"] = Value::Bool(true);
        v["subpaths"][0]["anchors"][0]["other"] = Value::String("preserve".into());
    });
    let o = &d.objects()[0];
    let mut path = o.path.clone().unwrap();
    path.subpaths[0].anchors[1].point.x = 12.;
    let changed = d.replace_geometry(o.id, &path).unwrap();
    let v: Value = serde_json::from_str(&state(&changed)).unwrap();
    assert_eq!(v["note"], "< & \" ' unknown");
    assert_eq!(v["subpaths"][0]["anchors"][0]["other"], "preserve");
    assert!(changed.objects()[0].partial_blocked.is_empty());
    assert_eq!(changed.objects()[0].path, Some(path));
}
#[test]
fn stale_unknown_malformed_cardinality_and_symmetry_are_preserved_guarded() {
    let d = authored();
    for edit in [0, 1, 2, 3, 4] {
        let x = modify(&d, |v| match edit {
            0 => v["v"] = 2.into(),
            1 => v["d_sha256"] = "0".repeat(64).into(),
            2 => v["subpaths"][0]["anchors"] = Value::Array(vec![]),
            3 => v["subpaths"][0]["anchors"][0]["symmetrical"] = true.into(),
            _ => v["path_id"] = "00000000000000000000000000000000".into(),
        });
        let before = x.source().to_string();
        let o = &x.objects()[0];
        assert!(!o.partial_blocked.is_empty());
        assert!(x.replace_geometry(o.id, o.path.as_ref().unwrap()).is_err());
        assert_eq!(x.source(), before);
    }
    let malformed = d.source().replace("&quot;v&quot;:1", "&quot;v&quot;:oops");
    let x = SvgDocument::parse(&malformed).unwrap();
    assert!(!x.objects()[0].partial_blocked.is_empty());
    assert_eq!(x.source(), malformed);
}
#[test]
fn authoritative_ids_reserved_before_other_paths_and_duplicate_authority_rejected() {
    let d = authored();
    let valid = modify(&d, |v| {
        v["path_id"] = "ffffffffffffffffffffffffffffffff".into()
    });
    assert_eq!(valid.objects()[0].id, ObjectId(u128::MAX));
    let input = valid
        .source()
        .replace("<path xmlns:", "<path d='M1 1L2 2'/><path xmlns:");
    let parsed = SvgDocument::parse(input).unwrap();
    assert_eq!(parsed.objects()[1].id, ObjectId(u128::MAX));
    assert_ne!(parsed.objects()[0].id, parsed.objects()[1].id);
    let raw = state(&d);
    let duplicate = d.source().replace(
        "</svg>",
        &format!(
            "<path xmlns:n='http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd' n:nodetypes='cc' xmlns:b='urn:bezziator:document:1' b:edit-state=\"{}\" d='M0 0L10 0'/></svg>",
            escape(&raw)
        ),
    );
    let parsed = SvgDocument::parse(duplicate).unwrap();
    assert!(
        parsed
            .objects()
            .iter()
            .all(|o| !o.partial_blocked.is_empty())
    );
}

#[test]
fn raw_unknown_large_numbers_duplicates_reserved_keys_and_stale_ids() {
    let d = authored();
    let raw = state(&d);
    let large = raw.replacen('{', "{\"unknown_integer\":18446744073709551617,", 1);
    let parsed = SvgDocument::parse(d.source().replace(&escape(&raw), &escape(&large))).unwrap();
    let o = &parsed.objects()[0];
    let mut p = o.path.clone().unwrap();
    p.subpaths[0].anchors[0].point.x = 1.;
    let edited = parsed.replace_geometry(o.id, &p).unwrap();
    assert!(state(&edited).contains("18446744073709551617"));
    for bad in [
        raw.replacen("\"v\":1", "\"v\":1,\"v\":2", 1),
        raw.replacen("\"in\":\"free\"", "\"in\":\"free\",\"in\":\"automatic\"", 1),
        raw.replacen(
            '{',
            "{\"extension\":{\"$serde_json::private::Number\":\"123\"},",
            1,
        ),
    ] {
        let source = d.source().replace(&escape(&raw), &escape(&bad));
        let parsed = SvgDocument::parse(&source).unwrap();
        assert!(!parsed.objects()[0].partial_blocked.is_empty());
        assert_eq!(parsed.source(), source);
    }
    let mut stale: Value = serde_json::from_str(&raw).unwrap();
    stale["d_sha256"] = "0".repeat(64).into();
    let source = d.source().replace(
        "</svg>",
        &format!(
            "<path xmlns:n='http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd' n:nodetypes='cc' xmlns:b='urn:bezziator:document:1' b:edit-state=\"{}\" d='M0 0L10 0'/></svg>",
            escape(&stale.to_string())
        ),
    );
    let parsed = SvgDocument::parse(source).unwrap();
    assert!(parsed.objects()[0].partial_blocked.is_empty());
    assert!(!parsed.objects()[1].partial_blocked.is_empty());
}
#[test]
fn rejected_closed_state_has_no_seam_authority_and_extrusion_is_atomic() {
    let base =
        SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path d='M0 0L10 0'/></svg>")).unwrap();
    let o = &base.objects()[0];
    let mut path = o.path.clone().unwrap();
    let sub = &mut path.subpaths[0];
    sub.closed = true;
    sub.segments.push(Segment {
        id: SegmentId(100),
        start: sub.anchors[1].id,
        end: sub.anchors[0].id,
        kind: SegmentKind::Cubic {
            first: Point::new(8., 2.).unwrap(),
            second: Point::new(2., 2.).unwrap(),
        },
    });
    let id = ObjectId(101);
    let closed = SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'/>"))
        .unwrap()
        .append_authored_path(id, &path)
        .unwrap();
    assert_eq!(
        closed.objects()[0].path.as_ref().unwrap().subpaths[0]
            .anchors
            .len(),
        2
    );
    for case in 0..2 {
        let rejected = modify(&closed, |v| {
            if case == 0 {
                v["subpaths"][0]["anchors"][0]["in"] = "invalid".into();
            } else {
                v["path_id"] = "00000000000000000000000000000000".into();
            }
        });
        assert!(!rejected.objects()[0].partial_blocked.is_empty());
        assert_eq!(
            rejected.objects()[0].path.as_ref().unwrap().subpaths[0]
                .anchors
                .len(),
            3
        );
    }
    let d = authored();
    let o = &d.objects()[0];
    let before = d.source().to_string();
    assert!(
        d.extrude_endpoint(o.id, o.path.as_ref().unwrap().subpaths[0].anchors[1].id)
            .is_err()
    );
    assert_eq!(d.source(), before);
}

#[test]
fn huge_finite_nonmirrored_symmetry_is_nonauthoritative() {
    let d = SvgDocument::parse(format!(
        "<svg xmlns='{SVG_NS}'><path d='M0 0C1 0 1e308 0 -1e308 0C1e308 0 1 0 0 0'/></svg>"
    ))
    .unwrap();
    let o = &d.objects()[0];
    let d = d.author_geometry(o.id, o.path.as_ref().unwrap()).unwrap();
    let bad = modify(&d, |v| {
        let a = &mut v["subpaths"][0]["anchors"][1];
        a["in"] = "aligned".into();
        a["out"] = "aligned".into();
        a["symmetrical"] = true.into();
    });
    assert!(!bad.objects()[0].partial_blocked.is_empty());
}
#[test]
fn append_uses_owned_ranges_selfclosing_qname_and_fresh_public_id() {
    let doc = SvgDocument::parse(format!("<s:svg xmlns:s='{SVG_NS}' data-keep='yes'/>")).unwrap();
    let (next, _) = doc.append_path("M0 0L1 1").unwrap();
    assert!(next.source().ends_with("</s:svg>"));
    assert!(next.source().contains("data-keep='yes'"));
    let mut source = format!("<svg xmlns='{SVG_NS}'><rect id='bezziator-path-1'/>");
    for _ in 0..230 {
        source.push_str("<g>");
    }
    for _ in 0..230 {
        source.push_str("</g>");
    }
    source.push_str("</svg>");
    let d = SvgDocument::parse(source).unwrap();
    assert!(
        d.append_path("M0 0L1 1")
            .unwrap()
            .0
            .source()
            .contains("bezziator-path-1-1")
    );
}
