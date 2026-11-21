// SPDX-License-Identifier: GPL-3.0-or-later
use bezziator_svg::*;
fn doc(inner: &str) -> SvgDocument {
    SvgDocument::parse(format!(
        "<svg xmlns='{SVG_NS}' xmlns:x='http://www.w3.org/1999/xlink'>{inner}</svg>"
    ))
    .unwrap()
}
#[test]
fn base_independent_supported_payload_and_absolute_references() {
    let s = doc(
        "<defs><linearGradient id='g'/></defs><path id='p' fill='url(#g)' d='M0 0 L1 1'/><image href='data:image/png;base64,a'/><image x:href='https://example.invalid/a.png'/><use href='#p'/>",
    );
    assert!(
        s.relocation_issues().is_empty(),
        "{:?}",
        s.relocation_issues()
    );
}
#[test]
fn node_aware_relative_css_xmlbase_and_foreign_issues_preserve_source() {
    for content in [
        "<image id='p' href='relative.png'/>",
        "<g xml:base='file:///tmp/'><path d='M0 0'/></g>",
        "<style>path{fill:url(other.svg#g)}</style>",
        "<path style='fill:red' d='M0 0'/>",
        "<g xmlns:f='urn:foreign'><f:payload>relative.png</f:payload></g>",
        "<path fill='url(other.svg#g)' d='M0 0'/>",
        "<unknown>relative.png</unknown>",
    ] {
        let s = doc(content);
        let original = s.source().to_owned();
        assert!(!s.relocation_issues().is_empty(), "{content}");
        assert_eq!(s.source(), original);
    }
    let s = SvgDocument::parse(format!(
        "<?xml-stylesheet href='a.css'?><svg xmlns='{SVG_NS}'/>"
    ))
    .unwrap();
    assert!(s.relocation_issues().iter().any(|i| i.node.is_none()));
    let s = doc("<image id='resource' href='relative.png'/>");
    assert_eq!(s.relocation_issues()[0].xml_id.as_deref(), Some("resource"));
}
#[test]
fn authored_known_state_is_safe_but_unknown_nested_extension_is_guarded() {
    let s = doc("<path d='M0 0 C1 0 2 0 3 0'/>");
    let object = &s.objects()[0];
    let s = s
        .author_geometry(object.id, object.path.as_ref().unwrap())
        .unwrap();
    assert!(
        s.relocation_issues().is_empty(),
        "{:?}",
        s.relocation_issues()
    );
    // Inject an unknown JSON key into the encoded state without changing geometry fingerprint.
    let source = s.source().replace(
        "&quot;v&quot;:1,",
        "&quot;v&quot;:1,&quot;foreign&quot;:{&quot;href&quot;:&quot;relative.png&quot;},",
    );
    assert_ne!(source, s.source());
    let unknown = SvgDocument::parse(source).unwrap();
    assert!(!unknown.relocation_issues().is_empty());
}
