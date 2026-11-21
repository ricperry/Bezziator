use bezziator_core::{path_edit::PathEdit, *};
use bezziator_svg::*;
use serde_json::Value;
use std::collections::BTreeSet;
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
fn state(doc: &SvgDocument) -> String {
    let xml = roxmltree::Document::parse(doc.source()).unwrap();
    xml.descendants()
        .find_map(|n| n.attribute(("urn:bezziator:document:1", "edit-state")))
        .unwrap()
        .into()
}
fn extras(doc: &SvgDocument) -> SvgDocument {
    let raw = state(doc);
    let mut v: Value = serde_json::from_str(&raw).unwrap();
    v["unknown"] = "root".into();
    for (i, s) in v["subpaths"].as_array_mut().unwrap().iter_mut().enumerate() {
        s["note"] = format!("sub-{i}").into();
        for a in s["anchors"].as_array_mut().unwrap() {
            a["note"] = format!("node-{}", a["id"]).into()
        }
        for e in s["segments"].as_array_mut().unwrap() {
            e["note"] = format!("edge-{}", e["id"]).into()
        }
    }
    SvgDocument::parse(doc.source().replace(&escape(&raw), &escape(&v.to_string()))).unwrap()
}
#[test]
fn split_components_preserve_extras_by_origin_and_new_fit_bridge_has_no_fake_extras() {
    let d=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path d='M0 0L10 0L20 0L30 0 M100 0 110 0 120 0' data-keep='same'/></svg>")).unwrap();
    let o = &d.objects()[0];
    let d = extras(&d.author_geometry(o.id, o.path.as_ref().unwrap()).unwrap());
    let o = &d.objects()[0];
    let p = o.path.as_ref().unwrap();
    let select = BTreeSet::from([
        Ref::Segment(o.id, p.subpaths[0].segments[0].id),
        Ref::Anchor(o.id, p.subpaths[1].anchors[1].id),
    ]);
    let (next, _) = d
        .edit_path_topology(o.id, &select, None, PathEdit::DeleteSelection, 0.)
        .unwrap();
    let v: Value = serde_json::from_str(&state(&next)).unwrap();
    assert_eq!(v["unknown"], "root");
    let subs = v["subpaths"].as_array().unwrap();
    assert_eq!(subs.len(), 3);
    assert_eq!(subs[0]["note"], "sub-0");
    assert_eq!(subs[1]["note"], "sub-0");
    assert_eq!(subs[2]["note"], "sub-1");
    for sub in &subs[..2] {
        for a in sub["anchors"].as_array().unwrap() {
            assert!(
                a["note"]
                    .as_str()
                    .unwrap()
                    .contains(a["id"].as_str().unwrap())
            )
        }
        for e in sub["segments"].as_array().unwrap() {
            assert!(
                e["note"]
                    .as_str()
                    .unwrap()
                    .contains(e["id"].as_str().unwrap())
            )
        }
    }
    assert!(subs[2]["segments"][0].get("note").is_none());
    assert!(next.source().contains("data-keep='same'"));
}
#[test]
fn open_close_copies_seam_extras_and_mismatched_extra_endpoints_are_not_discarded() {
    let d = SvgDocument::parse(format!(
        "<svg xmlns='{SVG_NS}'><path d='M0 0L30 0L30 30Z'/></svg>"
    ))
    .unwrap();
    let o = &d.objects()[0];
    let d = extras(&d.author_geometry(o.id, o.path.as_ref().unwrap()).unwrap());
    let id = d.objects()[0].id;
    let select = BTreeSet::from([Ref::Object(id)]);
    let (open, _) = d
        .edit_path_topology(id, &select, None, PathEdit::Open, 0.)
        .unwrap();
    let v: Value = serde_json::from_str(&state(&open)).unwrap();
    assert_eq!(
        v["subpaths"][0]["anchors"][0]["note"],
        v["subpaths"][0]["anchors"][3]["note"]
    );
    let raw = state(&open);
    let mut altered = v;
    altered["subpaths"][0]["anchors"][3]["note"] = "distinct endpoint payload".into();
    let open = SvgDocument::parse(
        open.source()
            .replace(&escape(&raw), &escape(&altered.to_string())),
    )
    .unwrap();
    let (close, _) = open
        .edit_path_topology(id, &select, None, PathEdit::Close, 0.)
        .unwrap();
    assert_eq!(
        close.objects()[0].path.as_ref().unwrap().subpaths[0]
            .anchors
            .len(),
        4
    );
    let v: Value = serde_json::from_str(&state(&close)).unwrap();
    assert_eq!(
        v["subpaths"][0]["anchors"][3]["note"],
        "distinct endpoint payload"
    );
}
#[test]
fn reverse_quadratic_and_arc_closing_edges_preserves_exact_geometry_ids() {
    for d in ["M0 0L30 0Q20 20 0 0Z", "M0 0L30 0A20 10 0 0 1 0 0Z"] {
        let doc =
            SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path d='{d}'/></svg>")).unwrap();
        let o = &doc.objects()[0];
        let p = o.path.clone().unwrap();
        let select = BTreeSet::from([Ref::Object(o.id)]);
        let (reverse, _) = doc
            .edit_path_topology(o.id, &select, None, PathEdit::Reverse, 0.)
            .unwrap();
        let (back, _) = reverse
            .edit_path_topology(o.id, &select, None, PathEdit::Reverse, 0.)
            .unwrap();
        let q = back.object(o.id).unwrap().path.as_ref().unwrap();
        assert_eq!(q.subpaths[0].anchors.len(), p.subpaths[0].anchors.len());
        assert_eq!(q.subpaths[0].anchors, p.subpaths[0].anchors);
        for (a, b) in q.subpaths[0].segments.iter().zip(&p.subpaths[0].segments) {
            assert_eq!(a.id, b.id);
            assert_eq!(a.start, b.start);
            assert_eq!(a.end, b.end);
            if matches!(b.kind, SegmentKind::Close) {
                assert!(matches!(a.kind, SegmentKind::Line))
            } else {
                assert_eq!(a.kind, b.kind)
            }
        }
    }
}
#[test]
fn deleting_referenced_descendant_rejects_but_internal_references_removed_together_are_safe() {
    let doc = SvgDocument::parse(format!(
        "<svg xmlns='{SVG_NS}'><path d='M0 0L10 0 M20 0L30 0'/></svg>"
    ))
    .unwrap();
    let o = &doc.objects()[0];
    let a = o.path.as_ref().unwrap().subpaths[1].anchors[0].id;
    let (next, _) = doc
        .edit_path_topology(
            o.id,
            &[Ref::Anchor(o.id, a)].into_iter().collect(),
            None,
            PathEdit::DeletePaths,
            0.,
        )
        .unwrap();
    assert!(next.objects().is_empty());

    let source = format!(
        "<svg xmlns='{SVG_NS}'><path id='one' d='M0 0L10 0'><desc id='child'>keep</desc></path><text><textPath href='#child'>kept</textPath></text></svg>"
    );
    let d = SvgDocument::parse(source).unwrap();
    assert!(
        d.remove_paths(&[d.objects()[0].id].into_iter().collect())
            .is_err()
    );
    let d=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path id='one' d='M0 0L10 0'><desc href='#one'>internal</desc></path><path d='M20 0L30 0'/></svg>")).unwrap();
    let id = d.objects()[0].id;
    let other = d.objects()[1].id;
    let next = d.remove_paths(&[id].into_iter().collect()).unwrap();
    assert_eq!(next.objects().len(), 1);
    assert_eq!(next.objects()[0].id, other);
}
#[test]
fn unaffected_subpath_raw_spelling_and_following_smooth_context_are_preserved() {
    let d=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path d='M0 0L10 0L20 0  M100 0 C110 0 120 0 130 0 s10 10 20 0' unknown='retained'/></svg>")).unwrap();
    let o = &d.objects()[0];
    let p = o.path.as_ref().unwrap();
    let select = BTreeSet::from([Ref::Anchor(o.id, p.subpaths[0].anchors[1].id)]);
    let (next, _) = d
        .edit_path_topology(o.id, &select, None, PathEdit::DeleteNodes, 0.)
        .unwrap();
    assert!(
        next.source()
            .contains("  M100 0 C110 0 120 0 130 0 s10 10 20 0")
    );
    assert!(next.source().contains("unknown='retained'"));
}
#[test]
fn removal_blocks_encoded_href_xml_id_aria_and_unresolved_css_escapes() {
    for target in [
        "<text><textPath href='#%70'>kept</textPath></text>",
        "<rect aria-labelledby='other p'/>",
        "<rect filter='url(#%70)'/>",
        "<rect filter='url(#\\70)'/>",
    ] {
        let d = SvgDocument::parse(format!(
            "<svg xmlns='{SVG_NS}'><path id='p' d='M0 0L10 0'/>{target}</svg>"
        ))
        .unwrap();
        assert!(
            d.remove_paths(&[d.objects()[0].id].into_iter().collect())
                .is_err(),
            "{target}"
        );
    }
    let d=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'><path d='M0 0L10 0'><desc xml:id='descendant'/></path><text aria-describedby='descendant'/></svg>")).unwrap();
    assert!(
        d.remove_paths(&[d.objects()[0].id].into_iter().collect())
            .is_err()
    );
}
#[test]
fn a_one_node_closed_cubic_can_open_and_close_without_seam_growth() {
    let doc = SvgDocument::parse(format!(
        "<svg xmlns='{SVG_NS}'><path d='M0 0C20 20 -20 20 0 0'/></svg>"
    ))
    .unwrap();
    let id = doc.objects()[0].id;
    let mut p = doc.objects()[0].path.clone().unwrap();
    let sub = &mut p.subpaths[0];
    sub.anchors.pop();
    sub.segments[0].end = sub.anchors[0].id;
    sub.closed = true;
    let doc = doc.author_subpath_drawing(id, sub.id, &p);
    assert!(doc.is_err());
    // New authored topology accepts a finite shared self-loop without claiming host indexing.
    let blank = SvgDocument::parse(format!("<svg xmlns='{SVG_NS}'/>")).unwrap();
    let authored = blank.append_authored_path(id, &p).unwrap();
    let selected = [Ref::Object(id)].into_iter().collect();
    let (open, _) = authored
        .edit_path_topology(id, &selected, None, PathEdit::Open, 0.)
        .unwrap();
    let (close, _) = open
        .edit_path_topology(id, &selected, None, PathEdit::Close, 0.)
        .unwrap();
    assert_eq!(
        close.object(id).unwrap().path.as_ref().unwrap().subpaths[0]
            .anchors
            .len(),
        1
    );
    assert_eq!(
        close.object(id).unwrap().path.as_ref().unwrap().subpaths[0].segments,
        p.subpaths[0].segments
    );
}
