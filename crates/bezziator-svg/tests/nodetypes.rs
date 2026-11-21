// SPDX-License-Identifier: GPL-3.0-or-later
use bezziator_svg::*;
fn svg(d: &str, c: &str) -> SvgDocument {
    SvgDocument::parse(format!(
        "<svg xmlns='{SVG_NS}' xmlns:n='{SODIPODI_NS}'><path n:nodetypes='{c}' d='{d}'/></svg>"
    ))
    .unwrap()
}
fn state(d: &SvgDocument) -> String {
    let x = roxmltree::Document::parse(d.source()).unwrap();
    x.descendants()
        .find_map(|n| n.attribute(("urn:bezziator:document:1", "edit-state")))
        .unwrap()
        .to_string()
}
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
        .replace('<', "&lt;")
}
fn alter(d: &SvgDocument, f: impl FnOnce(&mut serde_json::Value)) -> SvgDocument {
    let raw = state(d);
    let mut v = serde_json::from_str(&raw).unwrap();
    f(&mut v);
    SvgDocument::parse(d.source().replace(&escape(&raw), &escape(&v.to_string()))).unwrap()
}
fn authored() -> SvgDocument {
    let d = svg("M0 0 C10 0 20 0 30 0 C40 0 50 0 60 0", "ccc");
    let o = &d.objects()[0];
    d.author_geometry(o.id, o.path.as_ref().unwrap()).unwrap()
}
#[test]
fn all_native_cubic_and_line_sources_preserved_with_logical_slots() {
    let fixtures = [
        include_str!(
            "../../../docs/evidence/r3/research/native-inkscape-1.4.4/fixtures/open-corner-native.svg"
        ),
        include_str!(
            "../../../docs/evidence/r3/research/native-inkscape-1.4.4/fixtures/open-smooth-native.svg"
        ),
        include_str!(
            "../../../docs/evidence/r3/research/native-inkscape-1.4.4/fixtures/open-symmetric-native.svg"
        ),
        include_str!(
            "../../../docs/evidence/r3/research/native-inkscape-1.4.4/fixtures/open-auto-native.svg"
        ),
        include_str!(
            "../../../docs/evidence/r3/research/native-inkscape-1.4.4/fixtures/closed-corner-native.svg"
        ),
        include_str!(
            "../../../docs/evidence/r3/research/native-inkscape-1.4.4/fixtures/closed-first-smooth-native.svg"
        ),
        include_str!(
            "../../../docs/evidence/r3/research/native-inkscape-1.4.4/fixtures/closed-first-symmetric-native.svg"
        ),
        include_str!(
            "../../../docs/evidence/r3/research/native-inkscape-1.4.4/fixtures/closed-first-auto-native.svg"
        ),
        include_str!(
            "../../../docs/evidence/r3/research/native-inkscape-1.4.4/fixtures/compound-corner-native.svg"
        ),
        include_str!(
            "../../../docs/evidence/r3/research/native-inkscape-1.4.4/fixtures/compound-closed-first-smooth-native.svg"
        ),
        include_str!(
            "../../../docs/evidence/r3/research/native-inkscape-1.4.4/fixtures/compound-open-middle-symmetric-native.svg"
        ),
        include_str!(
            "../../../docs/evidence/r3/research/native-inkscape-lines-1.4.4/fixtures/open-lines-native.svg"
        ),
        include_str!(
            "../../../docs/evidence/r3/research/native-inkscape-lines-1.4.4/fixtures/closed-lines-native.svg"
        ),
        include_str!(
            "../../../docs/evidence/r3/research/native-inkscape-lines-1.4.4/fixtures/explicit-return-lines-native.svg"
        ),
    ];
    for (i, src) in fixtures.iter().enumerate() {
        let d = SvgDocument::parse(*src).unwrap();
        assert_eq!(d.source(), *src);
        let o = d
            .objects()
            .iter()
            .find(|o| o.nodetypes.codes.is_some())
            .unwrap();
        assert!(o.nodetypes.invalid.is_none(), "{i}: {:?}", o.nodetypes);
        let p = o.path.as_ref().unwrap();
        assert_eq!(
            p.subpaths.iter().map(|s| s.anchors.len()).sum::<usize>(),
            if (8..=10).contains(&i) { 6 } else { 3 }
        );
        let mut offset = 0;
        for s in &p.subpaths {
            if s.closed {
                assert_eq!(
                    o.nodetypes.slots[offset],
                    o.nodetypes.slots[offset + s.anchors.len()]
                );
                assert_eq!(s.segments.last().unwrap().end, s.anchors[0].id);
            }
            offset += s.anchors.len() + usize::from(s.closed);
        }
        if o.nodetypes.foreign.is_empty() {
            let same = d.replace_geometry(o.id, p).unwrap();
            assert_eq!(same.source(), *src);
        }
    }
}
#[test]
fn signature_presence_legacy_projection_and_namespace_semantics() {
    let d = authored();
    assert!(d.objects()[0].has_authoritative_state());
    let changed =
        SvgDocument::parse(d.source().replace("n:nodetypes='ccc'", "n:nodetypes='csc'")).unwrap();
    assert!(!changed.objects()[0].has_authoritative_state());
    assert!(!changed.objects()[0].partial_blocked.is_empty());
    let missing = SvgDocument::parse(d.source().replace("n:nodetypes='ccc'", "")).unwrap();
    assert!(!missing.objects()[0].has_authoritative_state());
    let entity = SvgDocument::parse(
        d.source()
            .replace("n:nodetypes='ccc'", "n:nodetypes='c&#99;c'"),
    )
    .unwrap();
    assert!(entity.objects()[0].has_authoritative_state());
    let legacy = alter(&d, |v| {
        v.as_object_mut().unwrap().remove("nodetypes_sha256");
    });
    assert!(legacy.objects()[0].has_authoritative_state());
    let disagree = SvgDocument::parse(
        legacy
            .source()
            .replace("n:nodetypes='ccc'", "n:nodetypes='csc'"),
    )
    .unwrap();
    assert!(!disagree.objects()[0].has_authoritative_state());
    for value in [
        serde_json::Value::Null,
        serde_json::json!({}),
        serde_json::json!("bad"),
    ] {
        assert!(
            !alter(&d, |v| v["nodetypes_sha256"] = value).objects()[0].has_authoritative_state()
        );
    }
    let wrong = SvgDocument::parse(format!(
        "<svg xmlns='{SVG_NS}' xmlns:n='urn:wrong'><path n:nodetypes='a' d='M0 0L1 1'/></svg>"
    ))
    .unwrap();
    assert!(wrong.objects()[0].nodetypes.codes.is_none());
    assert!(wrong.check_editable(wrong.objects()[0].id, true).is_ok());
}
#[test]
fn host_alias_independent_of_rejected_private_and_degenerate_layouts_guarded() {
    let d = svg(
        "M0 0 C10 0 20 10 20 20 C10 30 -10 30 -20 20 C-20 0 -10 0 0 0 Z",
        "cccc",
    );
    let o = &d.objects()[0];
    let d = d.author_geometry(o.id, o.path.as_ref().unwrap()).unwrap();
    let rejected = alter(&d, |v| {
        v["nodetypes_sha256"] = serde_json::json!("0".repeat(64))
    });
    assert_eq!(
        rejected.objects()[0].path.as_ref().unwrap().subpaths[0]
            .anchors
            .len(),
        3
    );
    assert!(!rejected.objects()[0].has_authoritative_state());
    for (path, codes) in [
        ("M0 0L0 0L1 1", "ccc"),
        ("M0 0L1 1Z", "ccc"),
        ("M0 0L1 1L2 2Z", "cccs"),
        ("M0 0Q1 1 2 0", "cc"),
        ("M0 0L1 1ZL2 2", "cccc"),
    ] {
        let d = svg(path, codes);
        assert!(d.check_editable(d.objects()[0].id, true).is_err());
        assert_eq!(d.source(), svg(path, codes).source());
    }
}
#[test]
fn combined_namespace_patches_relocation_and_large_indexed_free_path() {
    let d=SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' xmlns:bznode0='urn:wrong' xmlns:bzstate0='urn:wrong'><g xmlns:bznode1='urn:shadow'><path d='M0 0L1 1'/></g></svg>")).unwrap();
    let o = &d.objects()[0];
    let d = d.author_geometry(o.id, o.path.as_ref().unwrap()).unwrap();
    assert!(d.source().contains("xmlns:bznode2="));
    assert!(d.source().contains("xmlns:bzstate1="));
    assert!(d.relocation_issues().is_empty());
    let opaque = alter(&d, |v| v["unknown"] = serde_json::json!("relative/path"));
    assert!(!opaque.relocation_issues().is_empty());
    let count = 20000;
    let mut raw = "M0 0".to_string();
    for i in 1..count {
        raw.push_str(&format!("L{i} 1"));
    }
    let d = svg(&raw, &"c".repeat(count));
    assert_eq!(d.objects()[0].nodetypes.slots.len(), count);
    assert!(d.objects()[0].nodetypes.foreign.is_empty());
    assert_eq!(
        SvgDocument::projected_nodetypes(d.objects()[0].path.as_ref().unwrap())
            .unwrap()
            .len(),
        count
    );
}

#[test]
fn recovery_cannot_leave_an_accepted_private_state_stale() {
    let d = authored();
    let o = &d.objects()[0];
    assert!(
        d.recover_node_modes(o.id, o.path.as_ref().unwrap(), "cac")
            .is_err()
    );
    assert!(o.has_authoritative_state());
}
#[test]
fn invalid_host_signature_does_not_reserve_ids_or_poison_valid_authority() {
    let d = authored();
    let o = &d.objects()[0];
    let raw = &d.source()[d.nodes()[o.node].range.clone()];
    let duplicate = raw.replace("n:nodetypes='ccc'", "n:nodetypes='csc'");
    let x =
        SvgDocument::parse(d.source().replace("</svg>", &format!("{duplicate}</svg>"))).unwrap();
    assert!(x.objects()[0].has_authoritative_state());
    assert_eq!(x.objects()[0].id, o.id);
    assert!(!x.objects()[1].has_authoritative_state());
    assert_ne!(x.objects()[1].id, o.id);
}
#[test]
fn unknown_json_large_integer_and_flag_only_state_signature_remain_atomic() {
    let d = authored();
    let raw = state(&d);
    let json = raw.replacen("{", "{\"extension\":18446744073709551617,", 1);
    let d = SvgDocument::parse(d.source().replace(&escape(&raw), &escape(&json))).unwrap();
    let o = &d.objects()[0];
    let mut p = o.path.clone().unwrap();
    let a = &mut p.subpaths[0].anchors[1];
    a.incoming = bezziator_core::HandleMode::Aligned;
    a.outgoing = bezziator_core::HandleMode::Aligned;
    let changed = d.author_geometry(o.id, &p).unwrap();
    assert_eq!(changed.objects()[0].nodetypes.codes.as_deref(), Some("csc"));
    assert!(state(&changed).contains("18446744073709551617"));
    assert!(changed.objects()[0].has_authoritative_state());
    assert_eq!(changed.objects()[0].commands, o.commands);
    assert_eq!(changed.objects()[0].path, Some(p));
    let again = changed
        .author_geometry(o.id, changed.objects()[0].path.as_ref().unwrap())
        .unwrap();
    assert_eq!(again, changed);
}
