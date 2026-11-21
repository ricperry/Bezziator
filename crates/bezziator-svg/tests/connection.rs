use bezziator_core::*;
use bezziator_svg::*;
use serde_json::Value;
fn doc(a: &str, b: &str, extra: &str) -> SvgDocument {
    SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' xmlns:k='urn:keep'><g fill='none' stroke='blue'>{a}{b}</g>{extra}</svg>")).unwrap()
}
fn endpoints(d: &SvgDocument) -> ((ObjectId, AnchorId), (ObjectId, AnchorId)) {
    let a = &d.objects()[0];
    let b = &d.objects()[1];
    (
        (a.id, a.path.as_ref().unwrap().subpaths[0].anchors[0].id),
        (b.id, b.path.as_ref().unwrap().subpaths[0].anchors[0].id),
    )
}
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
fn state(d: &SvgDocument, xmlid: &str) -> String {
    let xml = roxmltree::Document::parse(d.source()).unwrap();
    xml.descendants()
        .find(|n| n.attribute("id") == Some(xmlid))
        .unwrap()
        .attribute(("urn:bezziator:document:1", "edit-state"))
        .unwrap()
        .into()
}
fn modify(d: &SvgDocument, id: &str, edit: impl FnOnce(&mut Value)) -> SvgDocument {
    let old = state(d, id);
    let mut value: Value = serde_json::from_str(&old).unwrap();
    edit(&mut value);
    SvgDocument::parse(
        d.source()
            .replace(&escape(&old), &escape(&value.to_string())),
    )
    .unwrap()
}
#[test]
fn transferred_ids_and_extras_move_atomically_while_donor_compound_tail_is_unchanged() {
    let d = doc(
        "<path id='a' d='M0 0C10 0 20 0 30 0' k:note='same'/>",
        "<path id='b' d='M70 0C80 0 90 0 100 0 M70 50L90 50' k:note='same'/>",
        "<path id='opaque' d='M0 0 R1 1'/>",
    );
    let a = d.objects()[0].clone();
    let d = d.author_geometry(a.id, a.path.as_ref().unwrap()).unwrap();
    let b = d.objects()[1].clone();
    let d = d.author_geometry(b.id, b.path.as_ref().unwrap()).unwrap();
    let d = modify(&d, "a", |v| {
        v["a-root"] = "keep-a".into();
        v["subpaths"][0]["a-sub"] = "a".into();
        v["subpaths"][0]["anchors"][0]["a-node"] = "node-a".into()
    });
    let d = modify(&d, "b", |v| {
        v["b-root"] = "keep-b".into();
        v["subpaths"][0]["b-sub"] = "b".into();
        v["subpaths"][0]["anchors"][0]["b-node"] = "node-b".into();
        v["subpaths"][0]["segments"][0]["b-edge"] = "edge-b".into();
        v["subpaths"][1]["untouched"] = "tail".into()
    });
    let before = d.objects()[1].path.as_ref().unwrap().subpaths[1].clone();
    let (e, f) = endpoints(&d);
    let (next, result) = d.connect_endpoints(e, f).unwrap();
    assert!(
        next.object(result.object)
            .unwrap()
            .has_authoritative_state()
    );
    assert_eq!(
        next.object(f.0).unwrap().path.as_ref().unwrap().subpaths,
        vec![before]
    );
    assert_eq!(next.objects()[2].path, None);
    assert!(next.source().contains("id='opaque' d='M0 0 R1 1'"));
    let v: Value = serde_json::from_str(&state(&next, "a")).unwrap();
    assert_eq!(v["a-root"], "keep-a");
    assert_eq!(v["b-root"], "keep-b");
    assert_eq!(v["subpaths"][0]["a-sub"], "a");
    assert_eq!(v["subpaths"][0]["b-sub"], "b");
    assert!(
        v["subpaths"][0]["anchors"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a.get("b-node") == Some(&Value::String("node-b".into())))
    );
    assert!(
        v["subpaths"][0]["segments"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s.get("b-edge") == Some(&Value::String("edge-b".into())))
    );
    let reopened = SvgDocument::parse(next.source()).unwrap();
    assert_eq!(reopened.objects()[0].path, next.objects()[0].path);
    assert_eq!(reopened.objects()[1].path, next.objects()[1].path);
}
#[test]
fn guards_reject_inherited_effects_resource_paints_incoming_refs_and_opaque_retirement() {
    for attrs in [
        "stroke-opacity='.5'",
        "stroke='#f008'",
        "fill='#ff000080'",
        "stroke='transparent'",
        "stroke='url(#paint)'",
        "marker-end='url(#marker)'",
        "style='fill-opacity:.5'",
        "vector-effect='non-scaling-stroke'",
    ] {
        let d = SvgDocument::parse(format!(
            "<svg xmlns='{SVG_NS}'><g {attrs}><path d='M0 0L10 0'/><path d='M20 0L30 0'/></g></svg>"
        ))
        .unwrap();
        let (a, b) = endpoints(&d);
        assert!(d.connect_endpoints(a, b).is_err(), "{attrs}");
    }
    for (b, extra) in [
        (
            "<path id='b' d='M20 0L30 0'><desc>opaque child</desc></path>",
            "",
        ),
        (
            "<path id='b' d='M20 0L30 0'/>",
            "<text><textPath href='#b'>keep</textPath></text>",
        ),
    ] {
        let d = doc("<path id='a' d='M0 0L10 0'/>", b, extra);
        let (a, b) = endpoints(&d);
        assert!(d.connect_endpoints(a, b).is_err());
    }
    let d = doc(
        "<path id='a' d='M0 0L10 0' k:note='a'/>",
        "<path id='b' d='M20 0L30 0' k:note='b'/>",
        "",
    );
    let (a, b) = endpoints(&d);
    assert!(d.connect_endpoints(a, b).is_err());
}
#[test]
fn merge_metadata_preserves_compatible_node_extras_and_rejects_retired_edge_or_conflicts() {
    let d = doc(
        "<path id='a' d='M0 0C0 10 10 10 10 0C10 -10 20 -10 20 0C20 10 30 10 30 0'/>",
        "",
        "",
    );
    let o = d.objects()[0].clone();
    let d = d.author_geometry(o.id, o.path.as_ref().unwrap()).unwrap();
    let d = modify(&d, "a", |v| {
        v["subpaths"][0]["anchors"][0]["one"] = "keep-one".into();
        v["subpaths"][0]["anchors"][2]["two"] = "keep-two".into()
    });
    let p = d.objects()[0].path.as_ref().unwrap();
    let nodes = [p.subpaths[0].anchors[0].id, p.subpaths[0].anchors[2].id]
        .into_iter()
        .collect();
    let (next, _) = d
        .merge_nodes_at_mean(o.id, &nodes, Some(p.subpaths[0].anchors[2].id))
        .unwrap();
    let v: Value = serde_json::from_str(&state(&next, "a")).unwrap();
    assert_eq!(v["subpaths"][0]["anchors"][0]["one"], "keep-one");
    assert_eq!(v["subpaths"][0]["anchors"][0]["two"], "keep-two");
    let edge = modify(&d, "a", |v| {
        v["subpaths"][0]["segments"][1]["opaque"] = "cannot retire".into()
    });
    assert!(edge.merge_nodes_at_mean(o.id, &nodes, None).is_err());
    let conflict = modify(&d, "a", |v| {
        v["subpaths"][0]["anchors"][0]["same"] = "a".into();
        v["subpaths"][0]["anchors"][2]["same"] = "b".into()
    });
    assert!(conflict.merge_nodes_at_mean(o.id, &nodes, None).is_err());
}
