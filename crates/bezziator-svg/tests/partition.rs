use bezziator_core::*;
use bezziator_svg::*;
use serde_json::Value;
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
fn state(d: &SvgDocument, id: &str) -> String {
    let xml = roxmltree::Document::parse(d.source()).unwrap();
    xml.descendants()
        .find(|n| n.attribute("id") == Some(id))
        .unwrap()
        .attribute(("urn:bezziator:document:1", "edit-state"))
        .unwrap()
        .into()
}
fn prepare(d: &SvgDocument) -> SvgDocument {
    let o = &d.objects()[0];
    let d = d.author_geometry(o.id, o.path.as_ref().unwrap()).unwrap();
    let old = state(&d, "a");
    let mut v: Value = serde_json::from_str(&old).unwrap();
    v["root-note"] = "retained".into();
    for sub in v["subpaths"].as_array_mut().unwrap() {
        sub["sub-note"] = "subpath".into();
        for a in sub["anchors"].as_array_mut().unwrap() {
            a["note"] = format!("node-{}", a["id"]).into()
        }
        for e in sub["segments"].as_array_mut().unwrap() {
            e["note"] = format!("edge-{}", e["id"]).into()
        }
    }
    SvgDocument::parse(d.source().replace(&escape(&old), &escape(&v.to_string()))).unwrap()
}
fn notes(d: &SvgDocument) -> Vec<Value> {
    let xml = roxmltree::Document::parse(d.source()).unwrap();
    xml.descendants()
        .filter_map(|n| n.attribute(("urn:bezziator:document:1", "edit-state")))
        .map(|s| serde_json::from_str(s).unwrap())
        .collect()
}
#[test]
fn split_boundary_extras_and_seam_edge_follow_origins_without_id_aliases() {
    let d=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path id='a' d='M0 0C10 10 20 10 30 0C40 -10 50 -10 60 0 M100 0L120 0L120 20Z'/></svg>")).unwrap();
    let d = prepare(&d);
    let o = &d.objects()[0];
    let p = o.path.as_ref().unwrap();
    let selected = [p.subpaths[0].anchors[1].id, p.subpaths[1].anchors[2].id]
        .into_iter()
        .collect();
    let (next, result) = d.split_path_nodes(o.id, &selected).unwrap();
    assert_eq!(result.copies.len(), 2);
    let states = notes(&next);
    assert_eq!(states[0]["root-note"], "retained");
    let original = notes(&d);
    for (old, new) in result.copies {
        let old_note = original[0]["subpaths"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|s| s["anchors"].as_array().unwrap())
            .find(|a| a["id"] == format!("{:032x}", old.0))
            .unwrap()["note"]
            .clone();
        let fresh = states[0]["subpaths"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|s| s["anchors"].as_array().unwrap())
            .find(|a| a["id"] == format!("{:032x}", new.0))
            .unwrap();
        assert_eq!(fresh["note"], old_note)
    }
    for sub in states[0]["subpaths"].as_array().unwrap() {
        assert_eq!(sub["sub-note"], "subpath");
        for edge in sub["segments"].as_array().unwrap() {
            assert!(
                edge["note"]
                    .as_str()
                    .unwrap()
                    .contains(edge["id"].as_str().unwrap())
            )
        }
    }
    assert!(next.object(o.id).unwrap().has_authoritative_state());
    assert_eq!(
        SvgDocument::parse(next.source())
            .unwrap()
            .object(o.id)
            .unwrap()
            .path,
        next.object(o.id).unwrap().path
    );
}
#[test]
fn separate_origin_extras_and_retained_ids_preserve_boundary_twins_and_untouched_objects() {
    let d=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' xmlns:k='urn:keep'><g transform='scale(-2 .5)' stroke='blue' fill='none'><path id='a' k:note='same' d='M0 0C10 10 20 10 30 0C40 -10 50 -10 60 0 M100 0L120 0'/><path d='M200 0L220 0'/><path id='opaque' d='M0 0 R3 4'/></g><metadata><k:payload>untouched</k:payload></metadata></svg>")).unwrap();
    let d = prepare(&d);
    let before = d.objects().to_vec();
    let o = &d.objects()[0];
    let p = o.path.as_ref().unwrap();
    let boundary = p.subpaths[0].anchors[1].id;
    let selected = [Ref::Segment(o.id, p.subpaths[0].segments[1].id)]
        .into_iter()
        .collect();
    let (next, result) = d.separate_selected_path(o.id, &selected).unwrap();
    let result = result.unwrap();
    let twin = result.source_twins[&boundary];
    assert_eq!(
        next.object(o.id).unwrap().path.as_ref(),
        Some(&result.remaining)
    );
    assert_eq!(
        next.object(result.copy.object).unwrap().path.as_ref(),
        Some(&result.copy.path)
    );
    assert!(result.copy.path.anchor(boundary).is_some());
    assert!(result.remaining.anchor(twin).is_some());
    let values = notes(&next);
    for state in &values {
        assert_eq!(state["root-note"], "retained");
        for sub in state["subpaths"].as_array().unwrap() {
            for a in sub["anchors"].as_array().unwrap() {
                if a["id"] == format!("{:032x}", twin.0)
                    || a["id"] == format!("{:032x}", boundary.0)
                {
                    assert_eq!(a["note"], format!("node-\"{:032x}\"", boundary.0))
                }
            }
        }
    }
    for old in &before[1..] {
        assert_eq!(next.object(old.id).unwrap().path, old.path)
    }
    assert!(
        next.source()
            .contains("<metadata><k:payload>untouched</k:payload></metadata>")
    );
    assert!(next.source().contains("id='opaque' d='M0 0 R3 4'"));
    assert_eq!(
        next.object(o.id).unwrap().path.as_ref().unwrap().subpaths[1],
        p.subpaths[1]
    );
}
#[test]
fn ownership_guards_reject_resources_incoming_refs_and_identity_payload_without_mutation() {
    for (attrs, child, extra) in [
        ("stroke='url(#paint)'", "", ""),
        ("", "<desc id='payload'>keep</desc>", ""),
        ("", "", "<text><textPath href='#a'>keep</textPath></text>"),
    ] {
        let d=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><g {attrs}><path id='a' d='M0 0L20 0L40 0'>{child}</path></g>{extra}</svg>")).unwrap();
        let o = &d.objects()[0];
        let selected = [Ref::Segment(
            o.id,
            o.path.as_ref().unwrap().subpaths[0].segments[0].id,
        )]
        .into_iter()
        .collect();
        assert!(d.separate_selected_path(o.id, &selected).is_err());
    }
    let d =
        SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path d='M0 0L20 0'/></svg>")).unwrap();
    let id = d.objects()[0].id;
    let (next, result) = d.separate_selected_path(id, &Default::default()).unwrap();
    assert!(result.is_none());
    assert_eq!(next, d);
}
