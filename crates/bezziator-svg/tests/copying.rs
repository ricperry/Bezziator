use bezziator_core::*;
use bezziator_svg::*;
use serde_json::Value;
use std::collections::BTreeSet;
fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
}
fn raw_state(doc: &SvgDocument, id: &str) -> String {
    let xml = roxmltree::Document::parse(doc.source()).unwrap();
    xml.descendants()
        .find(|n| n.attribute("id") == Some(id))
        .unwrap()
        .attribute(("urn:bezziator:document:1", "edit-state"))
        .unwrap()
        .into()
}
#[test]
fn sibling_copy_preserves_anonymous_and_authored_tail_identity_and_context() {
    let doc=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' xmlns:k='urn:keep'><g transform='translate(10 20) scale(-2 .5)' fill='none' stroke='red'><path id='first' k:payload='exact &amp; escaped' d='m0 0 c10 0 20 0 30 0'><metadata><k:text>opaque</k:text></metadata></path><path d='M50 0L60 0'/><path id='tail' d='M70 0C75 0 80 0 90 0'/></g></svg>")).unwrap();
    let tail = doc.objects()[2].clone();
    let doc = doc
        .author_geometry(tail.id, tail.path.as_ref().unwrap())
        .unwrap();
    let old = doc.objects().to_vec();
    let (copy, result) = doc
        .duplicate_selected_path(old[0].id, &BTreeSet::from([Ref::Object(old[0].id)]))
        .unwrap();
    assert_eq!(
        copy.objects().iter().map(|o| o.id).collect::<Vec<_>>(),
        vec![old[0].id, result.object, old[1].id, old[2].id]
    );
    for o in &old {
        let n = copy.object(o.id).unwrap();
        assert_eq!(n.path, o.path);
        assert_eq!(n.local_to_document, o.local_to_document);
        assert_eq!(n.has_authoritative_state(), o.has_authoritative_state());
    }
    let new = copy.object(result.object).unwrap();
    assert_eq!(new.local_to_document, old[0].local_to_document);
    assert_ne!(new.xml_id, old[0].xml_id);
    assert_eq!(
        copy.source()
            .matches("k:payload='exact &amp; escaped'")
            .count(),
        2
    );
    assert_eq!(
        copy.source()
            .matches("<metadata><k:text>opaque</k:text></metadata>")
            .count(),
        2
    );
    assert_eq!(copy.source().matches("m0 0 c10 0 20 0 30 0").count(), 2);
    let xml = roxmltree::Document::parse(copy.source()).unwrap();
    let first = xml
        .descendants()
        .find(|n| n.attribute("id") == Some("first"))
        .unwrap();
    let added = first.next_sibling_element().unwrap();
    assert_eq!(added.attribute("id"), new.xml_id.as_deref());
    assert_eq!(added.parent(), first.parent());
}
#[test]
fn copied_private_extras_follow_new_ids_with_unknown_large_values() {
    let doc=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path id='p' d='M0 0C10 0 20 0 30 0C40 0 50 0 60 0 M0 50L30 50'/></svg>")).unwrap();
    let o = &doc.objects()[0];
    let doc = doc.author_geometry(o.id, o.path.as_ref().unwrap()).unwrap();
    let raw = raw_state(&doc, "p");
    let mut v: Value = serde_json::from_str(&raw).unwrap();
    v["note"] = "whole".into();
    v["subpaths"][0]["extra"] = "sub".into();
    v["subpaths"][0]["anchors"][1]["tag"] = "middle".into();
    v["subpaths"][0]["segments"][1]["tag"] = "second".into();
    let text = v
        .to_string()
        .replace("\"whole\"", "18446744073709551616000001");
    let doc = SvgDocument::parse(doc.source().replace(&esc(&raw), &esc(&text))).unwrap();
    let o = &doc.objects()[0];
    let p = o.path.as_ref().unwrap();
    let selected = BTreeSet::from([
        Ref::Segment(o.id, p.subpaths[0].segments[1].id),
        Ref::Anchor(o.id, p.subpaths[1].anchors[0].id),
    ]);
    let (candidate, c) = doc.duplicate_selected_path(o.id, &selected).unwrap();
    let id = candidate.object(c.object).unwrap().xml_id.as_ref().unwrap();
    let state = raw_state(&candidate, id);
    assert!(state.contains("18446744073709551616000001"));
    let v: Value = serde_json::from_str(&state).unwrap();
    assert_eq!(v["subpaths"][0]["anchors"][0]["tag"], "middle");
    assert_eq!(v["subpaths"][0]["segments"][0]["tag"], "second");
    assert_eq!(v["subpaths"][0]["extra"], "sub");
    assert_eq!(candidate.object(o.id).unwrap().path, o.path);
    assert_eq!(c.path.subpaths.len(), 2);
    assert_eq!(
        candidate.object(c.object).unwrap().path.as_ref(),
        Some(&c.path)
    );
}
#[test]
fn identity_bearing_children_and_existing_global_guards_stay_blocked() {
    for body in [
        "<path d='M0 0L10 0'><metadata id='child'>keep</metadata></path>",
        "<style>path{stroke:red}</style><path d='M0 0L10 0'/>",
        "<path xmlns:k='urn:keep' xml:id='second-id' d='M0 0L10 0'/>",
    ] {
        let doc = SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'>{body}</svg>")).unwrap();
        let before = doc.source().to_owned();
        let id = doc.objects()[0].id;
        assert!(
            doc.duplicate_selected_path(id, &BTreeSet::from([Ref::Object(id)]))
                .is_err()
        );
        assert_eq!(doc.source(), before);
    }
}
#[test]
fn construction_keeps_rail_extras_and_generates_connectors_without_fake_origin() {
    use bezziator_core::extrusion::ExtrusionKind;
    let doc=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><g transform='translate(10 20)' stroke='green'><path id='source' d='M0 0C10 -5 20 5 30 0C40 -5 50 5 60 0'/></g></svg>")).unwrap();
    let o = &doc.objects()[0];
    let doc = doc.author_geometry(o.id, o.path.as_ref().unwrap()).unwrap();
    let raw = raw_state(&doc, "source");
    let mut v: Value = serde_json::from_str(&raw).unwrap();
    v["root_note"] = "retained".into();
    v["subpaths"][0]["anchors"][1]["note"] = "middle".into();
    v["subpaths"][0]["segments"][0]["note"] = "curve".into();
    let doc = SvgDocument::parse(doc.source().replace(&esc(&raw), &esc(&v.to_string()))).unwrap();
    let o = &doc.objects()[0];
    let selected = o.path.as_ref().unwrap().subpaths[0]
        .anchors
        .iter()
        .map(|a| Ref::Anchor(o.id, a.id))
        .collect();
    for kind in [ExtrusionKind::Chains, ExtrusionKind::NodeLines] {
        let (candidate, c) = doc.extrude_selected_path(o.id, &selected, kind).unwrap();
        assert_eq!(candidate.object(o.id).unwrap().path, o.path);
        assert_eq!(raw_state(&candidate, "source"), raw_state(&doc, "source"));
        let copied = candidate.object(c.copy.object).unwrap();
        assert_eq!(copied.local_to_document, o.local_to_document);
        let state: Value =
            serde_json::from_str(&raw_state(&candidate, copied.xml_id.as_deref().unwrap()))
                .unwrap();
        assert_eq!(state["root_note"], "retained");
        let subs = state["subpaths"].as_array().unwrap();
        let anchor_notes = subs
            .iter()
            .flat_map(|s| s["anchors"].as_array().unwrap())
            .filter(|a| a.get("note") == Some(&Value::String("middle".into())))
            .count();
        assert_eq!(anchor_notes, 2);
        let segment_notes = subs
            .iter()
            .flat_map(|s| s["segments"].as_array().unwrap())
            .filter(|a| a.get("note").is_some())
            .count();
        assert_eq!(
            segment_notes,
            if kind == ExtrusionKind::Chains { 2 } else { 0 }
        );
        for sub in &c.copy.path.subpaths {
            for e in &sub.segments {
                if !c.copy.origins.contains_key(&e.id.0) {
                    let row = subs
                        .iter()
                        .flat_map(|s| s["segments"].as_array().unwrap())
                        .find(|v| v["id"] == format!("{:032x}", e.id.0))
                        .unwrap();
                    assert!(row.get("note").is_none());
                }
            }
        }
        assert!(copied.has_authoritative_state());
    }
}
