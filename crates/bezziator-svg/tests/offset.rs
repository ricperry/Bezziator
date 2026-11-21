use bezziator_core::{offset::*, *};
use bezziator_svg::*;
use serde_json::Value;
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
fn state(d: &SvgDocument, id: ObjectId) -> String {
    let xml = roxmltree::Document::parse(d.source()).unwrap();
    let node = d.object(id).unwrap().node;
    let source = &d.nodes()[node];
    xml.descendants()
        .find(|n| n.range() == source.range)
        .unwrap()
        .attribute(("urn:bezziator:document:1", "edit-state"))
        .unwrap()
        .into()
}
#[test]
fn sibling_context_extras_aliases_and_original_anonymous_paths_are_preserved() {
    let plain=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' xmlns:k='urn:keep'><g transform='translate(20 10) scale(-1.2 .8)' fill='none' stroke='blue'><path id='a' k:note='keep' d='M0 0L100 0L100 100L0 100Z'/><path d='M200 0L240 0'/></g><metadata><k:x>keep</k:x></metadata></svg>")).unwrap();
    let id = plain.objects()[0].id;
    let authored = plain
        .author_geometry(id, plain.objects()[0].path.as_ref().unwrap())
        .unwrap();
    let raw = state(&authored, id);
    let mut v: Value = serde_json::from_str(&raw).unwrap();
    v["root-extra"] = "retained".into();
    v["subpaths"][0]["note"] = "contour".into();
    v["subpaths"][0]["anchors"][0]["note"] = "corner".into();
    v["subpaths"][0]["segments"][0]["note"] = "edge".into();
    let doc = SvgDocument::parse(
        authored
            .source()
            .replace(&escape(&raw), &escape(&v.to_string())),
    )
    .unwrap();
    let mut slots = OffsetSlots::default();
    let mut ids = doc.allocator().clone();
    let (out, result) = doc
        .duplicate_offset_path(
            id,
            &[Ref::Object(id)].into_iter().collect(),
            5.,
            0.25,
            false,
            &mut slots,
            &mut ids,
            &mut OffsetBudget::default(),
        )
        .unwrap();
    for old in doc.objects() {
        let actual = out.object(old.id).unwrap();
        assert_eq!(actual.path, old.path);
        assert_eq!(actual.local_to_document, old.local_to_document);
        assert!(
            out.source()
                .contains(&doc.source()[doc.nodes()[old.node].range.clone()])
        );
    }
    let copy = out.object(result.copy.object).unwrap();
    assert_eq!(
        copy.local_to_document,
        doc.object(id).unwrap().local_to_document
    );
    let extra: Value = serde_json::from_str(&state(&out, copy.id)).unwrap();
    assert_eq!(extra["root-extra"], "retained");
    assert_eq!(extra["subpaths"][0]["note"], "contour");
    assert!(extra.to_string().contains("corner"));
    assert!(extra.to_string().contains("edge"));
    assert!(out.source().contains("<k:x>keep</k:x>"));
    assert_ne!(copy.xml_id, doc.object(id).unwrap().xml_id);
}
#[test]
fn lost_cleanup_payload_and_unsafe_source_guards_reject_atomically() {
    let plain = SvgDocument::parse(format!(
        "<svg xmlns='{SVG_NS}'><path d='M0 0H160V60H100L85 140H75L60 60H0Z'/></svg>"
    ))
    .unwrap();
    let id = plain.objects()[0].id;
    let authored = plain
        .author_geometry(id, plain.objects()[0].path.as_ref().unwrap())
        .unwrap();
    let raw = state(&authored, id);
    let mut v: Value = serde_json::from_str(&raw).unwrap();
    v["subpaths"][0]["anchors"][4]["meaning"] = "keep-tip".into();
    let doc = SvgDocument::parse(
        authored
            .source()
            .replace(&escape(&raw), &escape(&v.to_string())),
    )
    .unwrap();
    let original = doc.clone();
    assert!(
        doc.duplicate_offset_path(
            id,
            &[Ref::Object(id)].into_iter().collect(),
            -15.,
            0.25,
            true,
            &mut OffsetSlots::default(),
            &mut doc.allocator().clone(),
            &mut OffsetBudget::default()
        )
        .is_err()
    );
    assert_eq!(doc, original);
    let guarded = SvgDocument::parse(format!(
        "<svg xmlns='{SVG_NS}'><style>path{{stroke:red}}</style><path d='M0 0L30 0'/></svg>"
    ))
    .unwrap();
    let id = guarded.objects()[0].id;
    assert!(
        guarded
            .duplicate_offset_path(
                id,
                &[Ref::Object(id)].into_iter().collect(),
                0.,
                0.25,
                false,
                &mut OffsetSlots::default(),
                &mut guarded.allocator().clone(),
                &mut OffsetBudget::default()
            )
            .is_err()
    );
}
