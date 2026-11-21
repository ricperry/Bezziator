use bezziator_core::{refinement::*, *};
use bezziator_svg::*;
use serde_json::Value;
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
fn state(d: &SvgDocument) -> String {
    let xml = roxmltree::Document::parse(d.source()).unwrap();
    xml.descendants()
        .find_map(|n| n.attribute(("urn:bezziator:document:1", "edit-state")))
        .unwrap()
        .into()
}
#[test]
fn subdivision_empty_fresh_extras_preserves_retained_unknowns_and_simplify_pins_them() {
    let plain=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path data-note='keep' d='M0 0L10 0L20 0L30 0'/><metadata>unchanged</metadata></svg>")).unwrap();
    let id = plain.objects()[0].id;
    let original = plain.objects()[0].path.clone().unwrap();
    let authored = plain.author_geometry(id, &original).unwrap();
    let raw = state(&authored);
    let mut v: Value = serde_json::from_str(&raw).unwrap();
    v["extra"] = "root".into();
    v["subpaths"][0]["anchors"][1]["note"] = "landmark".into();
    v["subpaths"][0]["segments"][2]["note"] = "edge".into();
    let doc = SvgDocument::parse(
        authored
            .source()
            .replace(&escape(&raw), &escape(&v.to_string())),
    )
    .unwrap();
    let edges = original.subpaths[0]
        .segments
        .iter()
        .map(|e| e.id)
        .collect::<Vec<_>>();
    let mut slots = SubdivisionSlots::new();
    grow_slots(&edges, 2, &mut slots, &mut doc.allocator().clone()).unwrap();
    let subdivided = doc
        .subdivide_path(id, &edges.iter().copied().collect(), 2, &slots)
        .unwrap();
    let expanded: Value = serde_json::from_str(&state(&subdivided)).unwrap();
    assert_eq!(expanded["extra"], "root");
    assert_eq!(expanded["subpaths"][0]["anchors"][3]["note"], "landmark");
    assert!(expanded["subpaths"][0]["anchors"][1].get("note").is_none());
    assert_eq!(expanded["subpaths"][0]["segments"][6]["note"], "edge");
    assert!(expanded["subpaths"][0]["segments"][7].get("note").is_none());
    let (small, report) = subdivided
        .simplify_path(
            id,
            &[original.subpaths[0].id].into_iter().collect(),
            1.,
            &mut SimplifyBudget::default(),
        )
        .unwrap();
    assert!(report.removed > 0);
    let p = small.object(id).unwrap().path.as_ref().unwrap();
    assert!(p.anchor(original.subpaths[0].anchors[1].id).is_some());
    assert!(p.segment(original.subpaths[0].segments[2].id).is_some());
    let after: Value = serde_json::from_str(&state(&small)).unwrap();
    assert!(after.to_string().contains("landmark"));
    assert!(after.to_string().contains("edge"));
    assert!(small.source().contains("data-note='keep'"));
    assert!(small.source().contains("<metadata>unchanged</metadata>"));
}
#[test]
fn exact_partial_subdivision_keeps_opposite_free_controls_and_retires_symmetry() {
    let plain = SvgDocument::parse(format!(
        "<svg xmlns='{SVG_NS}'><path d='M0 0C10 0 20 0 30 0C40 0 50 0 60 0'/></svg>"
    ))
    .unwrap();
    let id = plain.objects()[0].id;
    let mut p = plain.objects()[0].path.clone().unwrap();
    let middle = p.subpaths[0].anchors[1].id;
    let a = &mut p.subpaths[0].anchors[1];
    a.incoming = HandleMode::Aligned;
    a.outgoing = HandleMode::Aligned;
    a.symmetrical = true;
    let doc = plain.author_geometry(id, &p).unwrap();
    let edge = p.subpaths[0].segments[1].id;
    let opposite = bezziator_core::handles::handle(&p, middle, Side::Incoming);
    let mut slots = SubdivisionSlots::new();
    grow_slots(&[edge], 1, &mut slots, &mut doc.allocator().clone()).unwrap();
    let q = doc
        .subdivide_path(id, &[edge].into_iter().collect(), 1, &slots)
        .unwrap();
    let path = q.object(id).unwrap().path.as_ref().unwrap();
    assert_eq!(
        bezziator_core::handles::handle(path, middle, Side::Incoming),
        opposite
    );
    assert!(!path.anchor(middle).unwrap().symmetrical);
    assert!(q.object(id).unwrap().has_authoritative_state());
}
