use bezziator_core::*;
use bezziator_svg::*;
use serde_json::Value;
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace(char::from(39), "&apos;")
        .replace('<', "&lt;")
}
fn state(d: &SvgDocument) -> String {
    let xml = roxmltree::Document::parse(d.source()).unwrap();
    xml.descendants()
        .find_map(|n| n.attribute(("urn:bezziator:document:1", "edit-state")))
        .unwrap()
        .into()
}
fn extend(doc: &SvgDocument, prepend: bool) -> Path {
    let mut path = doc.objects()[0].path.clone().unwrap();
    let s = &mut path.subpaths[0];
    let mut ids = doc.allocator().clone();
    let id = AnchorId(ids.allocate().unwrap());
    let new = Anchor {
        id,
        point: Point::new(if prepend { -10. } else { 70. }, 0.).unwrap(),
        incoming: HandleMode::Free,
        outgoing: HandleMode::Free,
        symmetrical: false,
    };
    let segment = Segment {
        id: SegmentId(ids.allocate().unwrap()),
        start: if prepend {
            id
        } else {
            s.anchors.last().unwrap().id
        },
        end: if prepend { s.anchors[0].id } else { id },
        kind: SegmentKind::Line,
    };
    if prepend {
        s.anchors.insert(0, new);
        s.segments.insert(0, segment)
    } else {
        s.anchors.push(new);
        s.segments.push(segment)
    }
    path
}
#[test]
fn retained_metadata_extras_follow_ids_not_prepend_positions() {
    let doc=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path d='M0 0C10 0 20 0 30 0 M100 100L120 100' data-x='keep'/><metadata>untouched</metadata></svg>")).unwrap();
    let object = &doc.objects()[0];
    let doc = doc
        .author_geometry(object.id, object.path.as_ref().unwrap())
        .unwrap();
    let raw = state(&doc);
    let mut v: Value = serde_json::from_str(&raw).unwrap();
    v["unknown"] = "whole".into();
    v["subpaths"][0]["unknown"] = "subpath".into();
    v["subpaths"][0]["anchors"][0]["note"] = "first".into();
    v["subpaths"][0]["anchors"][1]["note"] = "last".into();
    v["subpaths"][0]["segments"][0]["note"] = "segment".into();
    v["subpaths"][1]["unknown"] = "other".into();
    let text = v
        .to_string()
        .replace("\"whole\"", "184467440737095516160000000000000000001");
    let doc = SvgDocument::parse(doc.source().replace(&escape(&raw), &escape(&text))).unwrap();
    let id = doc.objects()[0].id;
    let path = extend(&doc, true);
    let result = doc
        .author_subpath_drawing(id, path.subpaths[0].id, &path)
        .unwrap();
    assert_eq!(result.objects()[0].path.as_ref(), Some(&path));
    let v: Value = serde_json::from_str(&state(&result)).unwrap();
    assert!(v["subpaths"][0]["anchors"][0].get("note").is_none());
    assert_eq!(v["subpaths"][0]["anchors"][1]["note"], "first");
    assert_eq!(v["subpaths"][0]["anchors"][2]["note"], "last");
    assert!(v["subpaths"][0]["segments"][0].get("note").is_none());
    assert_eq!(v["subpaths"][0]["segments"][1]["note"], "segment");
    assert_eq!(v["subpaths"][1]["unknown"], "other");
    assert!(state(&result).contains("184467440737095516160000000000000000001"));
    assert!(result.source().contains("M100 100L120 100"));
    assert!(result.source().contains("data-x='keep'"));
    assert!(result.source().contains("<metadata>untouched</metadata>"));
}
#[test]
fn retained_relative_and_smooth_commands_only_rewrite_dependency_closure() {
    for prepend in [false, true] {
        let doc=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path d='m0 0 c10 0 20 0 30 0 s10 10 20 0 m100 100 l20 0'/></svg>")).unwrap();
        let path = extend(&doc, prepend);
        let result = doc
            .author_subpath_drawing(doc.objects()[0].id, path.subpaths[0].id, &path)
            .unwrap();
        assert!(result.source().contains("s10 10 20 0"));
        assert!(result.source().contains("l20 0"));
        if prepend {
            assert!(result.source().contains("m100 100"));
        }
        assert_eq!(result.objects()[0].path.as_ref(), Some(&path));
    }
}
#[test]
fn topology_boundary_does_not_permit_unrelated_mutation_or_guard_waivers() {
    let doc = SvgDocument::parse(format!(
        "<svg xmlns='{SVG_NS}'><path d='M0 0L30 0 M100 100L120 100'/></svg>"
    ))
    .unwrap();
    let mut path = extend(&doc, false);
    path.subpaths[1].anchors[0].point.x += 1.;
    assert!(
        doc.author_subpath_drawing(doc.objects()[0].id, path.subpaths[0].id, &path)
            .is_err()
    );
    let mut path = extend(&doc, false);
    path.subpaths[0].anchors[0].point.y += 1.;
    assert!(
        doc.author_subpath_drawing(doc.objects()[0].id, path.subpaths[0].id, &path)
            .is_err()
    );
    for extra in ["<style>path{fill:red}</style>", "<use href='#x'/>"] {
        let doc = SvgDocument::parse(format!(
            "<svg xmlns='{SVG_NS}'>{extra}<path id='x' d='M0 0L30 0'/></svg>"
        ))
        .unwrap();
        let path = extend(&doc, false);
        assert!(
            doc.author_subpath_drawing(doc.objects()[0].id, path.subpaths[0].id, &path)
                .is_err()
        );
    }
}
#[test]
fn inserted_cubic_canonicalizes_old_initial_smooth_only_when_context_changes() {
    let doc = SvgDocument::parse(format!(
        "<svg xmlns='{SVG_NS}'><path d='M0 0 S20 10 30 0 M100 100 L120 100'/></svg>"
    ))
    .unwrap();
    let mut path = extend(&doc, true);
    let s = &mut path.subpaths[0];
    s.segments[0].kind = SegmentKind::Cubic {
        first: Point::new(-8., 10.).unwrap(),
        second: Point::new(-3., 10.).unwrap(),
    };
    let result = doc
        .author_subpath_drawing(doc.objects()[0].id, s.id, &path)
        .unwrap();
    assert_eq!(result.objects()[0].path.as_ref(), Some(&path));
    assert!(!result.source().contains("S20 10"));
    assert!(result.source().contains("M100 100 L120 100"));
}
