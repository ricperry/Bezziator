// SPDX-License-Identifier: GPL-3.0-or-later
use bezziator_core::*;
use bezziator_svg::*;
use std::collections::BTreeSet;
const PRIVATE: &str = "urn:bezziator:document:1";
const FLAG: &str = include_str!("../../../fixtures/r3b2/host-flag-native-saved.svg");
const GEOMETRY: &str = include_str!("../../../fixtures/r3b2/host-geometry-native-saved.svg");
const AUTO: &str = include_str!("../../../fixtures/r3b2/host-auto-native-saved.svg");
fn attribute<'a>(d: &'a SvgDocument, name: &str) -> &'a SourceAttribute {
    let o = &d.objects()[0];
    d.nodes()[o.node]
        .attributes
        .iter()
        .find(|a| a.namespace.as_deref() == Some(PRIVATE) && a.name == name)
        .unwrap()
}
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
        .replace('<', "&lt;")
}
fn with_state(d: &SvgDocument, change: impl FnOnce(&mut serde_json::Value)) -> SvgDocument {
    let a = attribute(d, "edit-state");
    let mut v = serde_json::from_str(&a.value).unwrap();
    change(&mut v);
    let mut s = d.source().to_string();
    s.replace_range(a.value_range.clone(), &escape(&v.to_string()));
    SvgDocument::parse(s).unwrap()
}
fn seed() -> SvgDocument {
    let d = SvgDocument::parse(format!(
        "<svg xmlns='{SVG_NS}'><path d='M0 0 C10 0 20 0 30 0 C40 0 50 0 60 0'/></svg>"
    ))
    .unwrap();
    let o = &d.objects()[0];
    d.author_geometry(o.id, o.path.as_ref().unwrap()).unwrap()
}
fn stale() -> SvgDocument {
    with_state(&seed(), |v| v["d_sha256"] = "0".repeat(64).into())
}
fn adopt(d: &SvgDocument) -> Result<(SvgDocument, Vec<HostAdoption>)> {
    d.adopt_host_state(&BTreeSet::from([d.objects()[0].id]))
}
#[test]
fn actual_native_flags_geometry_and_auto_adopt_without_changing_current_host() {
    for (input, geometry, host, authored) in [
        (FLAG, false, true, true),
        (GEOMETRY, true, false, true),
        (AUTO, false, true, false),
    ] {
        let d = SvgDocument::parse(input).unwrap();
        let o = &d.objects()[0];
        assert_eq!(
            o.private_state,
            PrivateStateStatus::Stale {
                geometry,
                host,
                legacy_projection: false
            }
        );
        let old = attribute(&d, "edit-state");
        let raw = &d.source()[old.value_range.clone()];
        let (next, outcomes) = adopt(&d).unwrap();
        assert_eq!(outcomes.len(), 1);
        assert_eq!(outcomes[0].authored, authored);
        let a = attribute(&next, "retired-edit-state-0");
        assert_eq!(&next.source()[a.value_range.clone()], raw);
        assert_eq!(next.objects()[0].path, o.path);
        assert_eq!(next.objects()[0].id, o.id);
        assert_eq!(next.allocator(), d.allocator());
        assert_eq!(next.objects()[0].nodetypes.codes, o.nodetypes.codes);
        assert!(next.objects()[0].partial_blocked.is_empty());
        assert_eq!(next.objects()[0].has_authoritative_state(), authored);
        assert!(!next.relocation_issues().is_empty());
        let reopen = SvgDocument::parse(next.source()).unwrap();
        assert_eq!(reopen.objects()[0].has_authoritative_state(), authored);
        assert_eq!(reopen.objects()[0].path, next.objects()[0].path);
        assert_eq!(adopt(&next).unwrap().0, next);
    }
}
#[test]
fn full_schema_rejects_malformed_state_even_when_fingerprint_is_stale() {
    let d = stale();
    for which in 0..17 {
        let bad = with_state(&d, |v| match which {
            0 => v["path_id"] = "0".repeat(32).into(),
            1 => v["path_id"] = "f".repeat(31).into(),
            2 => v["subpaths"][0]["anchors"][0]["id"] = v["path_id"].clone(),
            3 => v["subpaths"][0]["anchors"][0]["in"] = "foreign".into(),
            4 => v["subpaths"][0]["anchors"][0]["symmetrical"] = true.into(),
            5 => v["subpaths"][0]["anchors"][0]
                .as_object_mut()
                .unwrap()
                .remove("out")
                .map(|_| ())
                .unwrap(),
            6 => v["subpaths"][0]["anchors"][0]["symmetrical"] = 1.into(),
            7 => v["subpaths"][0]["closed"] = true.into(),
            8 => v["subpaths"][0]["anchors"]
                .as_array_mut()
                .unwrap()
                .pop()
                .map(|_| ())
                .unwrap(),
            9 => v["subpaths"][0]["segments"][0]["id"] = "oops".into(),
            10 => v["v"] = 2.into(),
            11 => v["v"] = serde_json::json!(1.0),
            12 => v["d_sha256"] = "A".repeat(64).into(),
            13 => v["nodetypes_sha256"] = serde_json::Value::Null,
            14 => v["nodetypes_sha256"] = "g".repeat(64).into(),
            15 => v
                .as_object_mut()
                .unwrap()
                .remove("d_sha256")
                .map(|_| ())
                .unwrap(),
            _ => v["subpaths"] = serde_json::json!({}),
        });
        assert!(
            matches!(
                bad.objects()[0].private_state,
                PrivateStateStatus::Invalid { .. }
            ),
            "case{which}"
        );
        assert!(adopt(&bad).is_err(), "case{which}");
    }
}
#[test]
fn raw_archive_qname_only_preserves_aliases_quotes_entities_and_unknown_json() {
    let d = stale();
    let a = attribute(&d, "edit-state");
    let raw = a.value.replacen(
        '{',
        "{\"unknown\":18446744073709551617,\"text\":\"< & ' exact\",",
        1,
    );
    let replacement = format!("q:edit-state \t =\n '{}'", escape(&raw));
    let mut s = d.source().to_string();
    s.replace_range(a.range.clone(), &replacement);
    s=s.replace("<path ",&format!("<path xmlns:q='{PRIVATE}' xmlns:r='{PRIVATE}' r:retired-edit-state-0='opaque &amp; unchanged' "));
    let d = SvgDocument::parse(s).unwrap();
    let old = attribute(&d, "edit-state");
    let expected =
        d.source()[old.range.clone()].replacen("q:edit-state", "q:retired-edit-state-1", 1);
    let (next, r) = adopt(&d).unwrap();
    assert_eq!(r[0].archive, "retired-edit-state-1");
    let archive = attribute(&next, &r[0].archive);
    assert_eq!(&next.source()[archive.range.clone()], expected);
    assert_eq!(archive.value, old.value);
    assert_eq!(
        attribute(&next, "retired-edit-state-0").value,
        "opaque & unchanged"
    );
    assert!(!attribute(&next, "edit-state").value.contains("unknown"));
    assert!(archive.value.contains("18446744073709551617"));
    assert!(!next.relocation_issues().is_empty());
}
#[test]
fn old_symmetrical_coordinates_are_not_applied_or_checked_during_retirement() {
    let d = seed();
    let id = d.objects()[0].id;
    let mut p = d.objects()[0].path.clone().unwrap();
    p.subpaths[0].anchors[1].incoming = HandleMode::Aligned;
    p.subpaths[0].anchors[1].outgoing = HandleMode::Aligned;
    p.subpaths[0].anchors[1].symmetrical = true;
    let d = d.author_geometry(id, &p).unwrap();
    let stale = with_state(&d, |v| v["d_sha256"] = "0".repeat(64).into());
    let mut text = stale.source().to_string();
    let node = &stale.nodes()[stale.objects()[0].node];
    let host = node
        .attributes
        .iter()
        .find(|a| a.namespace.as_deref() == Some(SODIPODI_NS) && a.name == "nodetypes")
        .unwrap();
    text.replace_range(host.value_range.clone(), "ccc");
    let stale = SvgDocument::parse(text.replace("20 0 30 0", "20 2 30 0")).unwrap();
    assert!(matches!(
        stale.objects()[0].private_state,
        PrivateStateStatus::Stale { .. }
    ));
    let before = stale.objects()[0].path.clone();
    let (next, _) = adopt(&stale).unwrap();
    assert_eq!(next.objects()[0].path, before);
    assert!(!next.objects()[0].path.as_ref().unwrap().subpaths[0].anchors[1].symmetrical);
}
#[test]
fn legacy_projection_and_stale_ids_never_become_current_authority() {
    let d = with_state(&SvgDocument::parse(FLAG).unwrap(), |v| {
        v.as_object_mut().unwrap().remove("nodetypes_sha256");
        v["path_id"] = "ffffffffffffffffffffffffffffffff".into();
    });
    assert!(matches!(
        d.objects()[0].private_state,
        PrivateStateStatus::Stale {
            geometry: false,
            host: false,
            legacy_projection: true
        }
    ));
    assert_ne!(d.objects()[0].id, ObjectId(u128::MAX));
    let (next, _) = adopt(&d).unwrap();
    assert_eq!(next.objects()[0].id, d.objects()[0].id);
    assert_eq!(next.allocator(), d.allocator());
    assert!(
        attribute(&next, "retired-edit-state-0")
            .value
            .contains("ffffffffffffffffffffffffffffffff")
    );
    assert!(
        !attribute(&next, "edit-state")
            .value
            .contains("ffffffffffffffffffffffffffffffff")
    );
    assert_eq!(
        SvgDocument::parse(next.source()).unwrap().objects()[0].path,
        next.objects()[0].path
    );
}
#[test]
fn foreign_archive_only_keeps_guard_then_explicit_free_can_follow() {
    let d = SvgDocument::parse(AUTO).unwrap();
    let (next, r) = adopt(&d).unwrap();
    assert!(!r[0].authored);
    assert_eq!(r[0].remaining_foreign, 1);
    let o = &next.objects()[0];
    assert_eq!(o.private_state, PrivateStateStatus::Absent);
    assert!(next.check_editable(o.id, true).is_err());
    let free = next
        .recover_node_modes(o.id, o.path.as_ref().unwrap(), "ccc")
        .unwrap();
    assert!(free.objects()[0].has_authoritative_state());
    assert_eq!(
        attribute(&free, "retired-edit-state-0").value,
        attribute(&next, "retired-edit-state-0").value
    );
}
#[test]
fn adoption_never_waives_other_guard_classes_or_deduplicates_invalid_json() {
    let d = stale();
    let inputs=[d.source().replace("</svg>","<style/></svg>"),d.source().replace("<path ","<path visibility='hidden' "),d.source().replace("<path ",&format!("<path xmlns:i='{INKSCAPE_NS}' i:original-d='M0 0' ")),d.source().replace("M0 0","M&#48; 0"),d.source().replace("<path ","<path xmlns:s='http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd' s:insensitive='true' ")];
    for input in inputs {
        let d = SvgDocument::parse(input).unwrap();
        assert!(adopt(&d).is_err());
    }
    let a = attribute(&d, "edit-state");
    for raw in [
        a.value.replacen('{', "{\"v\":1,", 1),
        a.value.replacen(
            '{',
            "{\"unknown\":{\"$serde_json::private::Number\":\"123\"},",
            1,
        ),
    ] {
        let mut s = d.source().to_string();
        s.replace_range(a.value_range.clone(), &escape(&raw));
        let d = SvgDocument::parse(s).unwrap();
        assert!(matches!(
            d.objects()[0].private_state,
            PrivateStateStatus::Invalid { .. }
        ));
        assert!(adopt(&d).is_err());
    }
}
#[test]
fn archive_count_byte_attribute_and_repeated_capacity_fail_atomically() {
    let d = stale();
    let full = (0..MAX_ARCHIVES_PER_PATH)
        .map(|i| format!(" a:retired-edit-state-{i}='keep' "))
        .collect::<String>();
    let source = d
        .source()
        .replace("<path ", &format!("<path xmlns:a='{PRIVATE}' {full}"));
    let d = SvgDocument::parse(source).unwrap();
    assert!(adopt(&d).is_err());
    let d = stale();
    let big = (0..5)
        .map(|i| format!(" a:retired-edit-state-{i}='{}' ", "x".repeat(900_000)))
        .collect::<String>();
    let d = SvgDocument::parse(
        d.source()
            .replace("<path ", &format!("<path xmlns:a='{PRIVATE}' {big}")),
    )
    .unwrap();
    assert!(adopt(&d).is_err());
    let d = stale();
    let node = &d.nodes()[d.objects()[0].node];
    let own_namespaces = d.source()[node.range.clone()]
        .split('>')
        .next()
        .unwrap()
        .matches(" xmlns:")
        .count();
    let count = node.attributes.len() + own_namespaces;
    let filler = (0..256 - count)
        .map(|i| format!(" data-x{i}='x'"))
        .collect::<String>();
    let d = SvgDocument::parse(d.source().replace("<path ", &format!("<path {filler} "))).unwrap();
    assert!(adopt(&d).is_err());
    let mut d = stale();
    for i in 0..MAX_ARCHIVES_PER_PATH {
        let (next, r) = adopt(&d).unwrap();
        assert_eq!(r[0].archive, format!("retired-edit-state-{i}"));
        d = with_state(&next, |v| v["d_sha256"] = "0".repeat(64).into());
    }
    let before = d.clone();
    assert!(adopt(&d).is_err());
    assert_eq!(d, before);
}
#[test]
fn document_archive_and_post_source_caps_preserve_original_aggregate() {
    let d = stale();
    let node = &d.nodes()[d.objects()[0].node];
    let raw = &d.source()[node.range.clone()];
    let archives = (0..3)
        .map(|i| format!(" a:retired-edit-state-{i}='{}' ", "x".repeat(900_000)))
        .collect::<String>();
    let path = raw.replacen(
        "<path ",
        &format!("<path xmlns:a='{PRIVATE}' {archives}"),
        1,
    );
    let document = SvgDocument::parse(format!(
        "<svg xmlns='{SVG_NS}'>{path}{path}{path}{path}</svg>"
    ))
    .unwrap();
    let targets = document.objects().iter().map(|o| o.id).collect();
    let before = document.source().to_string();
    assert!(document.adopt_host_state(&targets).is_err());
    assert_eq!(document.source(), before);
    let d = stale();
    let padding = 32 * 1024 * 1024 - d.source().len() - 7 - 64;
    let input = d
        .source()
        .replace("</svg>", &format!("<!--{}--></svg>", "x".repeat(padding)));
    assert_eq!(input.len(), 32 * 1024 * 1024 - 64);
    let d = SvgDocument::parse(input).unwrap();
    let before = d.source().to_string();
    assert!(adopt(&d).is_err());
    assert_eq!(d.source(), before);
}
