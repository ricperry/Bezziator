// SPDX-License-Identifier: GPL-3.0-or-later
use bezziator_core::*;
use bezziator_svg::*;
use std::collections::BTreeSet;
#[test]
fn derived_hiding_uses_original_ranges_keeps_source_refs_and_root_order() {
    let source = format!(
        "<svg xmlns='{SVG_NS}' transform='translate(3 4)' xmlns:k='urn:keep'><style>path{{display:block!important}}</style><defs><linearGradient id='g'><stop stop-color='red'/></linearGradient></defs><path id='one' style=\"fill:url(&apos;#g&apos;);display:inline!important\" d='M0 0H10V10H0Z'/><path id='two' d='M20 0H30V10H20Z'/><k:opaque href='#one'>same</k:opaque></svg>"
    );
    let doc = SvgDocument::parse(source.clone()).unwrap();
    let ids = doc.objects().iter().map(|o| o.id).collect::<BTreeSet<_>>();
    let (preview, root) = doc.preview_projection_hidden(&ids).unwrap();
    assert_eq!(root.values(), [1., 0., 0., 1., 3., 4.]);
    assert_eq!(doc.source(), source);
    assert!(preview.contains("<k:opaque href='#one'>same</k:opaque>"));
    let parsed = SvgDocument::parse(preview).unwrap();
    for id in ["one", "two"] {
        let object = parsed
            .objects()
            .iter()
            .find(|o| o.xml_id.as_deref() == Some(id))
            .unwrap();
        let node = &parsed.nodes()[object.node];
        assert!(
            node.attributes
                .iter()
                .find(|a| a.name == "style")
                .unwrap()
                .value
                .ends_with("display:none!important")
        );
    }
    assert!(
        doc.preview_projection_hidden(&BTreeSet::from([ObjectId(u128::MAX)]))
            .is_err()
    );
}
