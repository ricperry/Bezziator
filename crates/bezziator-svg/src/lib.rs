// SPDX-License-Identifier: GPL-3.0-or-later
//! Preserved SVG source and typed bindings. Only validated local patches may create a new document.
mod accounting;
mod arc_conversion;
pub use arc_conversion::ArcConversionReport;
mod import;
pub use import::ImportedSvg;
mod reference;
pub use reference::{
    REFERENCE_DIMENSION_LIMIT, REFERENCE_PIXEL_LIMIT, REFERENCE_PNG_LIMIT, ReferenceImage,
    ReferencePose, validate_reference_png,
};
mod adoption;
mod connection;
pub use connection::EndpointJoin;
mod copying;
mod offset;
mod partition;
mod path_edit;
mod path_text;
pub use path_text::PathText;
mod quadratic_conversion;
mod refinement;
pub use accounting::{
    EXPANDED_OWNED_STRING_LIMIT, PARSER_ATTRIBUTE_ALLOWANCE, PARSER_NODE_ALLOWANCE,
    PARSER_RESERVATION_LIMIT, QT_FIXED_RESERVE, QT_TEMPORARY_LIMIT, QuadraticResources,
    parser_reservation_estimate,
};
pub use quadratic_conversion::*;
mod compatibility;
mod guards;
pub use compatibility::*;
use guards::GuardPool;
pub use guards::{EditAction, FindingId, GuardCode, GuardFact, GuardOrigin, GuardScope};
mod metadata;
pub use adoption::{
    HostAdoption, MAX_ARCHIVE_BYTES_PER_DOCUMENT, MAX_ARCHIVE_BYTES_PER_PATH,
    MAX_ARCHIVES_PER_PATH, PrivateStateStatus,
};
mod nodetypes;
pub use nodetypes::{ForeignMode, NodetypeBinding};
mod path;
mod relocation;
use bezziator_core::*;
pub use path::{CommandSpan, Op, parse_commands};
pub use relocation::RelocationIssue;
use roxmltree::Node;
use std::{
    collections::{BTreeSet, HashMap},
    ops::Range,
};
pub const SVG_NS: &str = "http://www.w3.org/2000/svg";
pub const INKSCAPE_NS: &str = "http://www.inkscape.org/namespaces/inkscape";
pub const SODIPODI_NS: &str = "http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd";
#[derive(Clone, Debug, PartialEq)]
pub struct SourceAttribute {
    pub namespace: Option<String>,
    pub name: String,
    pub range: Range<usize>,
    pub value_range: Range<usize>,
    pub value: String,
}
#[derive(Clone, Debug, PartialEq)]
pub struct SourceNode {
    pub namespace: Option<String>,
    pub name: String,
    pub range: Range<usize>,
    pub parent: Option<usize>,
    pub attributes: Vec<SourceAttribute>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct BoundPath {
    pub id: ObjectId,
    pub xml_id: Option<String>,
    pub node: usize,
    pub path: Option<Path>,
    pub commands: Vec<CommandSpan>,
    pub local_to_document: Affine<Local, Document>,
    pub own_transform: Affine<Local, Local>,
    pub ancestor_transform: Affine<Local, Document>,
    pub fill_rule: String,
    pub filled: bool,
    pub blocked: Vec<String>,
    pub partial_blocked: Vec<String>,
    pub visible: bool,
    pub locked: bool,
    pub nodetypes: NodetypeBinding,
    pub private_state: PrivateStateStatus,
    pub guard_ids: Vec<FindingId>,
    host_range: Option<Range<usize>>,
    host_prefix: String,
    d_range: Option<Range<usize>>,
    d: String,
    transform_range: Option<Range<usize>>,
    insert_transform: usize,
    metadata: Option<serde_json::Value>,
    metadata_range: Option<Range<usize>>,
    metadata_prefix: String,
}
#[derive(Clone, Debug, PartialEq)]
pub struct SvgDocument {
    source: String,
    reference: reference::ReferenceState,
    nodes: Vec<SourceNode>,
    objects: Vec<BoundPath>,
    allocator: IdAllocator,
    document_to_viewport: Option<Affine<Document, Viewport>>,
    reports: Vec<String>,
    guards: GuardPool,
}
/// Raster data URLs eligible for the renderer's independent decoding/resource checks.
fn embedded_raster_href(value: &str) -> bool {
    [
        "data:image/png;base64,",
        "data:image/jpeg;base64,",
        "data:image/jpg;base64,",
        "data:image/webp;base64,",
    ]
    .iter()
    .any(|prefix| value.trim().starts_with(prefix))
}
fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('\"', "&quot;")
        .replace('\'', "&apos;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
fn attr<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Option<&'a str> {
    n.attributes()
        .find(|a| a.namespace().is_none() && a.name() == name)
        .map(|a| a.value())
}
fn value_range(source: &str, full: Range<usize>) -> Result<Range<usize>> {
    let raw = &source[full.clone()];
    let eq = raw
        .find('=')
        .ok_or_else(|| Error("attribute missing equals".into()))?;
    let q = raw.as_bytes()[eq + 1..]
        .iter()
        .position(|x| !x.is_ascii_whitespace())
        .ok_or_else(|| Error("attribute missing value".into()))?
        + eq
        + 1;
    let quote = raw.as_bytes()[q];
    if !matches!(quote, b'\'' | b'"') || raw.as_bytes().last() != Some(&quote) {
        return Err(Error("invalid parsed attribute range".into()));
    }
    Ok(full.start + q + 1..full.end - 1)
}
fn matrix(raw: Option<&str>) -> Result<Affine<Local, Local>> {
    let t = raw
        .unwrap_or("")
        .parse::<svgtypes::Transform>()
        .map_err(|e| Error(format!("transform syntax: {e}")))?;
    Affine::new([t.a, t.b, t.c, t.d, t.e, t.f])
}
fn length(raw: Option<&str>, default: f64) -> Result<f64> {
    let Some(raw) = raw else { return Ok(default) };
    let l = raw
        .parse::<svgtypes::Length>()
        .map_err(|e| Error(format!("viewport length: {e}")))?;
    use svgtypes::LengthUnit::*;
    let factor = match l.unit {
        None | Px => 1.,
        In => 96.,
        Cm => 96. / 2.54,
        Mm => 96. / 25.4,
        Pt => 96. / 72.,
        Pc => 16.,
        _ => return Err(Error("relative viewport units unresolved".into())),
    };
    let value = l.number * factor;
    finite(&[value])?;
    if value <= 0. {
        return Err(Error("nonpositive viewport".into()));
    }
    Ok(value)
}
fn viewport(root: Node<'_, '_>) -> Result<Affine<Document, Viewport>> {
    let w = length(attr(root, "width"), 300.)?;
    let h = length(attr(root, "height"), 150.)?;
    let Some(raw) = attr(root, "viewBox") else {
        return Ok(Affine::identity());
    };
    let mut numbers = svgtypes::NumberListParser::from(raw);
    let mut values = [0.; 4];
    for value in &mut values {
        *value = numbers
            .next()
            .ok_or_else(|| Error("viewBox needs four numbers".into()))?
            .map_err(|e| Error(format!("viewBox: {e}")))?;
    }
    if numbers.next().is_some() {
        return Err(Error("viewBox has trailing tokens".into()));
    }
    let v = svgtypes::ViewBox::new(values[0], values[1], values[2], values[3]);
    if v.w <= 0. || v.h <= 0. {
        return Err(Error("nonpositive viewBox".into()));
    }
    finite(&[v.x, v.y, v.w, v.h])?;
    let sx = w / v.w;
    let sy = h / v.h;
    let par = attr(root, "preserveAspectRatio").unwrap_or("xMidYMid meet");
    par.parse::<svgtypes::AspectRatio>()
        .map_err(|e| Error(format!("preserveAspectRatio: {e}")))?;
    let parts = par.split_whitespace().collect::<Vec<_>>();
    let parts = if parts.first() == Some(&"defer") {
        &parts[1..]
    } else {
        &parts[..]
    };
    if parts.is_empty() || parts.len() > 2 {
        return Err(Error("invalid preserveAspectRatio token count".into()));
    }
    if parts
        .get(1)
        .is_some_and(|mode| !matches!(*mode, "meet" | "slice"))
    {
        return Err(Error("invalid preserveAspectRatio mode".into()));
    }
    let align = parts.first().copied().unwrap_or("xMidYMid");
    if align == "none" {
        return Affine::new([sx, 0., 0., sy, -v.x * sx, -v.y * sy]);
    }
    let (ax, ay) = match align {
        "xMinYMin" => (0., 0.),
        "xMidYMin" => (0.5, 0.),
        "xMaxYMin" => (1., 0.),
        "xMinYMid" => (0., 0.5),
        "xMidYMid" => (0.5, 0.5),
        "xMaxYMid" => (1., 0.5),
        "xMinYMax" => (0., 1.),
        "xMidYMax" => (0.5, 1.),
        "xMaxYMax" => (1., 1.),
        _ => return Err(Error("unsupported preserveAspectRatio".into())),
    };
    let s = match parts.get(1).copied().unwrap_or("meet") {
        "meet" => sx.min(sy),
        "slice" => sx.max(sy),
        _ => return Err(Error("invalid preserveAspectRatio mode".into())),
    };
    Affine::new([
        s,
        0.,
        0.,
        s,
        (w - v.w * s) * ax - v.x * s,
        (h - v.h * s) * ay - v.y * s,
    ])
}
fn insertion(source: &str, start: usize) -> Result<usize> {
    let mut quote = None;
    for (off, b) in source.as_bytes()[start..].iter().copied().enumerate() {
        if let Some(q) = quote {
            if b == q {
                quote = None;
            }
            continue;
        }
        if matches!(b, b'\'' | b'"') {
            quote = Some(b);
        } else if b == b'>' {
            let i = start + off;
            return Ok(if source.as_bytes().get(i.wrapping_sub(1)) == Some(&b'/') {
                i - 1
            } else {
                i
            });
        }
    }
    Err(Error("missing start-tag boundary".into()))
}
// Iterative lexical preflight prevents deep input reaching the recursive semantic parser.
// It supplies no editing truth: roxmltree still validates namespaces/entities/full XML afterwards.
fn preflight(source: &str) -> Result<usize> {
    accounting::admit_parser(source)?;
    use quick_xml::{Reader, events::Event};
    let mut reader = Reader::from_str(source);
    let mut depth = 0;
    let mut maximum_depth = 0;
    let mut nodes = 0;
    loop {
        let event = reader
            .read_event()
            .map_err(|e| Error(format!("XML preflight: {e}")))?;
        if matches!(event, Event::Eof) {
            break;
        }
        nodes += 1;
        if nodes > 250_000 {
            return Err(Error("XML node budget exceeded".into()));
        }
        match event {
            Event::Start(ref tag) | Event::Empty(ref tag) => {
                let element_depth = depth + 1;
                maximum_depth = maximum_depth.max(element_depth);
                if element_depth > 256 {
                    return Err(Error("XML depth budget exceeded".into()));
                }
                if matches!(event, Event::Start(_)) {
                    depth = element_depth;
                }
                let mut count = 0;
                for attribute in tag.attributes() {
                    let attribute = attribute.map_err(|e| Error(format!("XML attribute: {e}")))?;
                    count += 1;
                    if count > 256 || attribute.value.len() > 1024 * 1024 {
                        return Err(Error("XML attribute budget exceeded".into()));
                    }
                }
            }
            Event::End(_) => {
                if depth == 0 {
                    return Err(Error("unbalanced XML close".into()));
                }
                depth -= 1;
            }
            Event::DocType(_) => return Err(Error("DTD is disabled".into())),
            Event::Decl(declaration) => {
                if let Some(encoding) = declaration.encoding() {
                    let encoding = encoding.map_err(|e| Error(format!("XML encoding: {e}")))?;
                    if !encoding.eq_ignore_ascii_case("UTF-8") {
                        return Err(Error("only UTF-8 SVG input is supported".into()));
                    }
                }
            }
            _ => (),
        }
    }
    if depth != 0 {
        return Err(Error("unbalanced XML depth".into()));
    }
    Ok(maximum_depth)
}
fn semantic_parse(source: &str, depth: usize) -> Result<roxmltree::Document<'_>> {
    let parse = || {
        roxmltree::Document::parse_with_options(
            source,
            roxmltree::ParsingOptions {
                allow_dtd: false,
                nodes_limit: 250_000,
                ..Default::default()
            },
        )
        .map_err(|e| Error(format!("XML: {e}")))
    };
    if depth <= 32 {
        return parse();
    }
    // The upstream semantic tokenizer recurses per element. Give accepted deep input a
    // bounded stack rather than inheriting an arbitrary GTK/test caller's small stack.
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("bezziator-xml".into())
            .stack_size(16 * 1024 * 1024)
            .spawn_scoped(scope, parse)
            .map_err(|e| Error(format!("XML parser worker: {e}")))?
            .join()
            .map_err(|_| Error("XML parser worker panicked".into()))?
    })
}
#[derive(Clone)]
struct Authority {
    value: serde_json::Value,
    object: ObjectId,
    path: Path,
}
fn prepare_metadata(
    nodes: &[Node<'_, '_>],
    previous: Option<&SvgDocument>,
    previous_order: Option<&[Option<usize>]>,
) -> Result<(HashMap<usize, Authority>, HashMap<usize, String>)> {
    let mut valid = HashMap::new();
    let mut invalid = HashMap::new();
    let mut counts = std::collections::BTreeMap::<u128, usize>::new();
    for n in nodes {
        let Some(raw) = n.attribute((metadata::NS, "edit-state")) else {
            continue;
        };
        let d = attr(*n, "d").unwrap_or("");
        let candidate: Result<Authority> = (|| {
            let value = metadata::parse(raw)?;
            let (_, ops) = parse_commands(d)?;
            let host = n.attribute((SODIPODI_NS, "nodetypes"));
            metadata::check_host(&value, host)?;
            let aliases = if let Some(codes) = host {
                nodetypes::layout(codes, &ops)?.aliases
            } else {
                metadata::seam_aliases(Some(raw), d, &ops)
            };
            let mut temp = IdAllocator::default();
            let path = path::to_geometry(&ops, &mut temp, None, &aliases)?;
            let (object, path) = metadata::read(&value, d, &path, host)?;
            if host.is_some() && nodetypes::project(&path).as_deref() != host {
                return Err(Error(
                    "private modes disagree with host nodetype projection".into(),
                ));
            }
            Ok(Authority {
                value,
                object,
                path,
            })
        })();
        match candidate {
            Ok(authority) => {
                for id in metadata::ids(&authority.value)? {
                    *counts.entry(id).or_default() += 1;
                }
                valid.insert(n.range().start, authority);
            }
            Err(error) => {
                invalid.insert(n.range().start, error.to_string());
            }
        }
    }
    for (index, n) in nodes.iter().enumerate() {
        let Some(authority) = valid.get(&n.range().start) else {
            continue;
        };
        let ids = metadata::ids(&authority.value)?
            .into_iter()
            .collect::<BTreeSet<_>>();
        let duplicate = ids.iter().any(|id| counts.get(id) != Some(&1));
        let retained_collision = previous.is_some_and(|previous| {
            previous.objects.iter().enumerate().any(|(other, obj)| {
                Some(other)
                    != previous_order
                        .map(|order| order[index])
                        .unwrap_or(Some(index))
                    && (ids.contains(&obj.id.0)
                        || obj.path.as_ref().is_some_and(|p| {
                            p.subpaths.iter().any(|s| {
                                ids.contains(&s.id.0)
                                    || s.anchors.iter().any(|a| ids.contains(&a.id.0))
                                    || s.segments.iter().any(|seg| ids.contains(&seg.id.0))
                            })
                        }))
            })
        });
        if duplicate || retained_collision {
            valid.remove(&n.range().start);
            invalid.insert(
                n.range().start,
                "metadata IDs collide with other authoritative/retained IDs".into(),
            );
        }
    }
    Ok((valid, invalid))
}
impl BoundPath {
    pub fn has_authoritative_state(&self) -> bool {
        self.metadata.is_some()
    }
}
#[derive(Clone, Copy, PartialEq)]
enum TopologyPatch {
    Drawing,
    Extrusion,
    Editing,
}
struct GeometryPatch {
    patches: Vec<(Range<usize>, String)>,
    ops: Vec<Op>,
    host: Option<String>,
    write_state: bool,
}
impl SvgDocument {
    pub fn parse(source: impl Into<String>) -> Result<Self> {
        Self::parse_reusing(source.into(), None)
    }
    fn parse_reusing(source: String, previous: Option<&Self>) -> Result<Self> {
        Self::parse_reusing_order(source, previous, None)
    }
    fn parse_reusing_order(
        source: String,
        previous: Option<&Self>,
        previous_order: Option<&[Option<usize>]>,
    ) -> Result<Self> {
        if source.len() > 32 * 1024 * 1024 {
            return Err(Error("SVG source budget exceeded".into()));
        }
        let depth = preflight(&source)?;
        let parsed = semantic_parse(&source, depth)?;
        let root = parsed.root_element();
        let reference = reference::read(&parsed, previous);
        if !root.has_tag_name((SVG_NS, "svg")) {
            return Err(Error("root must be namespace-correct SVG".into()));
        }
        accounting::admit_expanded_strings(&parsed)?;
        let mut guards = GuardPool::default();
        let mut reports = Vec::new();
        let mut ids = HashMap::<&str, Range<usize>>::new();
        let owned_reference_node = if let reference::ReferenceState::Ready { node, .. } = &reference
        {
            parsed.descendants().filter(Node::is_element).nth(*node)
        } else {
            None
        };
        for n in parsed.descendants() {
            if n.ancestors().take(258).count() > 257 {
                return Err(Error("XML depth budget exceeded".into()));
            }
            if n.attributes().len() > 256 {
                return Err(Error("XML attribute budget exceeded".into()));
            }
            for a in n.attributes() {
                let owned_png = owned_reference_node == Some(n)
                    && a.namespace().is_none()
                    && a.name() == "href";
                if !owned_png
                    && (a.value().len() > 1024 * 1024 || a.range().len() > 1024 * 1024 + 1024)
                {
                    return Err(Error("attribute byte budget exceeded".into()));
                }
            }
            if let Some(id) = attr(n, "id") {
                if let Some(first) = ids.get(id).cloned() {
                    guards.add(
                        GuardCode::DuplicateXmlId,
                        GuardScope::DocumentGeometry,
                        "duplicate SVG IDs make dependencies unresolved".into(),
                        GuardOrigin::node(n, Some("id")),
                    );
                    guards.add(
                        GuardCode::DuplicateXmlId,
                        GuardScope::DocumentGeometry,
                        "duplicate SVG IDs make dependencies unresolved".into(),
                        GuardOrigin {
                            start: first.start,
                            end: first.end,
                            attribute: Some("id".into()),
                        },
                    );
                } else {
                    ids.insert(id, n.range());
                }
            }
            if n.is_element()
                && n.tag_name().namespace() == Some(SVG_NS)
                && matches!(
                    n.tag_name().name(),
                    "style"
                        | "link"
                        | "animate"
                        | "animateMotion"
                        | "animateTransform"
                        | "set"
                        | "use"
                )
            {
                guards.add(
                    GuardCode::UnresolvedDocumentFeature,
                    GuardScope::DocumentGeometry,
                    format!(
                        "{} geometry/style/reference dependencies are not resolved",
                        n.tag_name().name()
                    ),
                    GuardOrigin::node(n, None),
                );
            }
            if n.pi().is_some_and(|p| p.target == "xml-stylesheet") {
                guards.add(
                    GuardCode::ExternalStylesheet,
                    GuardScope::DocumentGeometry,
                    "external stylesheet dependencies unresolved".into(),
                    GuardOrigin::node(n, None),
                );
            }
            if n.attributes().any(|a| {
                a.namespace() == Some(INKSCAPE_NS)
                    && matches!(a.name(), "path-effect" | "original-d")
            }) {
                guards.add(GuardCode::LpeStateUnresolved,GuardScope::DocumentGeometry,"active or original LPE state: conservative document geometry guard (direct/ancestor/reverse dependencies unresolved)".into(),GuardOrigin::node(n,None));
            }
        }
        guards.sort_global();
        let view = match viewport(root)
            .and_then(|v| v.then(matrix(attr(root, "transform"))?.cast::<Viewport, Viewport>()))
        {
            Ok(v) => Some(v),
            Err(e) => {
                guards.add(
                    GuardCode::RootCoordinates,
                    GuardScope::DocumentGeometry,
                    e.to_string(),
                    GuardOrigin::node(root, None),
                );
                None
            }
        };
        let mut nodes = Vec::new();
        let mut indices = HashMap::new();
        for n in parsed.descendants().filter(Node::is_element) {
            let parent = n
                .parent_element()
                .and_then(|p| indices.get(&p.range().start).copied());
            let index = nodes.len();
            indices.insert(n.range().start, index);
            let mut attributes = Vec::new();
            for a in n.attributes() {
                attributes.push(SourceAttribute {
                    namespace: a.namespace().map(str::to_owned),
                    name: a.name().into(),
                    range: a.range(),
                    value_range: value_range(&source, a.range())?,
                    value: a.value().into(),
                });
            }
            nodes.push(SourceNode {
                namespace: n.tag_name().namespace().map(str::to_owned),
                name: n.tag_name().name().into(),
                range: n.range(),
                parent,
                attributes,
            });
        }
        let mut allocator = previous.map(|p| p.allocator.clone()).unwrap_or_default();
        // Count all path work before allocating metadata candidates or editable geometry.
        let path_nodes = parsed
            .descendants()
            .filter(|n| n.has_tag_name((SVG_NS, "path")))
            .collect::<Vec<_>>();
        let mut command_count = 0;
        for n in &path_nodes {
            for command in svgtypes::PathParser::from(attr(*n, "d").unwrap_or("")) {
                command_count += 1;
                if command_count > 1_000_000 {
                    return Err(Error("document path-command budget exceeded".into()));
                }
                if command.is_err() {
                    break;
                }
            }
        }
        if previous_order.is_some_and(|o| o.len() != path_nodes.len()) {
            return Err(Error("copy source-order lineage mismatch".into()));
        }
        let (authorities, invalid_metadata) =
            prepare_metadata(&path_nodes, previous, previous_order)?;
        for authority in authorities.values() {
            for id in metadata::ids(&authority.value)? {
                allocator.observe(id)?;
            }
        }
        let mut objects = Vec::new();
        for n in parsed
            .descendants()
            .filter(|n| n.has_tag_name((SVG_NS, "path")))
        {
            let old = previous.and_then(|p| {
                previous_order
                    .map(|order| order[objects.len()])
                    .unwrap_or(Some(objects.len()))
                    .and_then(|i| p.objects.get(i))
            });
            let authority = authorities.get(&n.range().start);
            let id = if let Some(authority) = authority {
                authority.object
            } else if let Some(o) = old {
                o.id
            } else {
                ObjectId(allocator.allocate()?)
            };
            let node = indices[&n.range().start];
            let data = nodes[node]
                .attributes
                .iter()
                .find(|a| a.namespace.is_none() && a.name == "d");
            let d = data.map(|a| a.value.clone()).unwrap_or_default();
            let d_range = data.map(|a| a.value_range.clone());
            let mut guard_ids = Vec::new();
            let mut guard_seen = BTreeSet::new();
            let mut emit = |code, scope, detail, origin| {
                let id = guards.add(code, scope, detail, origin);
                if guard_seen.insert(id) {
                    guard_ids.push(id)
                }
            };
            let mut ancestor = Affine::<Local, Document>::identity();
            let mut displayed = true;
            let mut visibility = true;
            let mut locked = false;
            let mut fill_rule = "nonzero".to_string();
            let mut filled = true;
            let chain = n.ancestors().filter(Node::is_element).collect::<Vec<_>>();
            for a in chain.iter().rev() {
                if *a != n && *a != root {
                    match matrix(attr(*a, "transform")) {
                        Ok(m) => ancestor = m.then(ancestor)?,
                        Err(e) => emit(
                            GuardCode::AncestorTransform,
                            GuardScope::ObjectGeometry,
                            e.to_string(),
                            GuardOrigin::node(*a, Some("transform")),
                        ),
                    }
                }
                if *a != root && a.has_tag_name((SVG_NS, "svg")) {
                    emit(
                        GuardCode::NestedViewport,
                        GuardScope::ObjectGeometry,
                        "nested SVG viewport not resolved".into(),
                        GuardOrigin::node(*a, None),
                    );
                }
                if *a != n
                    && *a != root
                    && !(a.tag_name().namespace() == Some(SVG_NS)
                        && matches!(a.tag_name().name(), "g" | "a"))
                {
                    emit(
                        GuardCode::UnsupportedAncestor,
                        GuardScope::ObjectGeometry,
                        format!("unsupported ancestor context {}", a.tag_name().name()),
                        GuardOrigin::node(*a, None),
                    );
                }
                if let Some(fill) = attr(*a, "fill")
                    && fill != "inherit"
                {
                    filled = fill != "none";
                }
                let mut own_display = attr(*a, "display").map(str::to_owned);
                let mut own_visibility = attr(*a, "visibility").map(str::to_owned);
                if a.attribute((SODIPODI_NS, "insensitive")) == Some("true") {
                    locked = true;
                }
                if let Some(fill) = attr(*a, "fill-rule") {
                    if !matches!(fill, "nonzero" | "evenodd") {
                        emit(
                            GuardCode::FillRule,
                            GuardScope::ObjectGeometry,
                            "unresolved fill-rule".into(),
                            GuardOrigin::node(*a, Some("fill-rule")),
                        );
                    } else {
                        fill_rule = fill.into();
                    }
                }
                if let Some(style) = attr(*a, "style") {
                    for declaration in style.split(';').filter(|s| !s.trim().is_empty()) {
                        let Some((name, value)) = declaration.split_once(':') else {
                            emit(
                                GuardCode::MalformedInlineStyle,
                                GuardScope::ObjectGeometry,
                                "malformed inline style".into(),
                                GuardOrigin::node(*a, Some("style")),
                            );
                            continue;
                        };
                        match name.trim() {
                            "fill" => {
                                if value.trim() != "inherit" {
                                    filled = value.trim() != "none";
                                }
                            }
                            "stroke" | "stroke-width" | "opacity" | "fill-opacity"
                            | "stroke-opacity" | "stroke-linejoin" | "stroke-linecap"
                            | "stroke-dasharray" | "stroke-dashoffset" | "stroke-miterlimit"
                            | "marker-start" | "marker-mid" | "marker-end" | "vector-effect"
                            | "paint-order" => (),
                            "fill-rule" if matches!(value.trim(), "evenodd" | "nonzero") => {
                                fill_rule = value.trim().into()
                            }
                            "display" => own_display = Some(value.trim().into()),
                            "visibility" => own_visibility = Some(value.trim().into()),
                            _ => emit(
                                GuardCode::InlineProperty,
                                GuardScope::ObjectGeometry,
                                format!("inline style {} is not resolved", name.trim()),
                                GuardOrigin::node(*a, Some("style")),
                            ),
                        }
                    }
                }
                if let Some(display) = own_display {
                    match display.as_str() {
                        "none" => displayed = false,
                        "inline" => (),
                        _ => emit(
                            GuardCode::Display,
                            GuardScope::ObjectGeometry,
                            "unresolved display property".into(),
                            GuardOrigin::node(*a, Some("display")),
                        ),
                    }
                }
                if let Some(value) = own_visibility {
                    match value.as_str() {
                        "visible" => visibility = true,
                        "hidden" | "collapse" => visibility = false,
                        _ => emit(
                            GuardCode::Visibility,
                            GuardScope::ObjectGeometry,
                            "unresolved visibility property".into(),
                            GuardOrigin::node(*a, Some("visibility")),
                        ),
                    }
                }
            }
            let visible = displayed && visibility;
            let own = match matrix(attr(n, "transform")) {
                Ok(m) => m,
                Err(e) => {
                    emit(
                        GuardCode::ObjectTransform,
                        GuardScope::ObjectGeometry,
                        e.to_string(),
                        GuardOrigin::node(n, Some("transform")),
                    );
                    Affine::identity()
                }
            };
            let local_to_document = own.then(ancestor)?;
            if !visible {
                emit(
                    GuardCode::Hidden,
                    GuardScope::ObjectGeometry,
                    "hidden object".into(),
                    GuardOrigin::node(n, None),
                );
            }
            if locked {
                emit(
                    GuardCode::Locked,
                    GuardScope::ObjectGeometry,
                    "locked object".into(),
                    GuardOrigin::node(n, None),
                );
            }
            if data.is_some_and(|a| source[a.value_range.clone()] != a.value) {
                emit(GuardCode::RawDecodedPath,GuardScope::PartialGeometry,"raw/decoded d offsets differ (entities or XML whitespace normalization); partial edit blocked".into(),GuardOrigin::node(n,Some("d")));
            }
            let host = n.attribute((SODIPODI_NS, "nodetypes"));
            let (commands, path, nodetypes) =
                match parse_commands(&d).and_then(|(commands, ops)| {
                    let aliases = host
                        .and_then(|h| nodetypes::layout(h, &ops).ok())
                        .map(|l| l.aliases)
                        .unwrap_or_default();
                    let mut geometry = if let Some(authority) = authority {
                        authority.path.clone()
                    } else {
                        path::to_geometry(
                            &ops,
                            &mut allocator,
                            old.and_then(|o| o.path.as_ref()),
                            &aliases,
                        )?
                    };
                    let binding = nodetypes::bind(host, &ops, &mut geometry, authority.is_some());
                    Ok((commands, geometry, binding))
                }) {
                    Ok((c, p, b)) => (c, Some(p), b),
                    Err(error) => {
                        emit(
                            GuardCode::OpaquePath,
                            GuardScope::ObjectGeometry,
                            format!("preserved opaque path: {error}"),
                            GuardOrigin::node(n, Some("d")),
                        );
                        (vec![], None, NodetypeBinding::default())
                    }
                };
            if let Some(reason) = &nodetypes.invalid {
                emit(
                    GuardCode::HostLayout,
                    GuardScope::PartialGeometry,
                    format!("unproven host nodetype layout: {reason}"),
                    GuardOrigin::node(n, Some("nodetypes")),
                );
            }
            let metadata_attribute = nodes[node]
                .attributes
                .iter()
                .find(|a| a.namespace.as_deref() == Some(metadata::NS) && a.name == "edit-state");

            let private_state = adoption::classify(
                metadata_attribute.map(|a| a.value.as_str()),
                &d,
                host,
                path.as_ref(),
                authority.is_some(),
                invalid_metadata.get(&n.range().start).map(String::as_str),
            );
            if let Some(reason) = invalid_metadata.get(&n.range().start) {
                emit(
                    GuardCode::PrivateState,
                    GuardScope::PartialGeometry,
                    format!("preserved nonauthoritative Bezziator state: {reason}"),
                    GuardOrigin::node(n, Some("edit-state")),
                );
            }
            if !nodetypes.foreign.is_empty() {
                emit(GuardCode::ForeignNodeMode,GuardScope::ForeignModeRecovery,"imported node behavior requires explicit Free conversion or smooth-pair adoption".into(),GuardOrigin::node(n,Some("nodetypes")));
            }
            let blocked = guards
                .global
                .iter()
                .chain(guard_ids.iter())
                .filter(|i| {
                    matches!(
                        guards.facts[i.0].scope,
                        GuardScope::DocumentGeometry | GuardScope::ObjectGeometry
                    )
                })
                .map(|i| guards.facts[i.0].detail.clone())
                .collect();
            let partial_blocked = guard_ids
                .iter()
                .filter(|i| guards.facts[i.0].scope == GuardScope::PartialGeometry)
                .map(|i| guards.facts[i.0].detail.clone())
                .collect();
            let metadata = authority.map(|a| a.value.clone());
            let mut metadata_prefix = String::new();
            for i in 0..256 {
                let prefix = format!("bzstate{i}");
                if n.lookup_namespace_uri(Some(&prefix)).is_none() {
                    metadata_prefix = prefix;
                    break;
                }
            }
            let host_prefix = (0..256)
                .map(|i| format!("bznode{i}"))
                .find(|p| n.lookup_namespace_uri(Some(p)).is_none())
                .unwrap_or_default();
            objects.push(BoundPath {
                id,
                xml_id: attr(n, "id").map(str::to_owned),
                node,
                path,
                commands,
                local_to_document,
                own_transform: own,
                ancestor_transform: ancestor,
                fill_rule,
                filled,
                blocked,
                partial_blocked,
                visible,
                locked,
                d_range,
                d,
                transform_range: nodes[node]
                    .attributes
                    .iter()
                    .find(|a| a.namespace.is_none() && a.name == "transform")
                    .map(|a| a.value_range.clone()),
                insert_transform: insertion(&source, n.range().start)?,
                metadata,
                metadata_range: metadata_attribute.map(|a| a.value_range.clone()),
                metadata_prefix,
                nodetypes,
                private_state,
                guard_ids,
                host_range: nodes[node]
                    .attributes
                    .iter()
                    .find(|a| a.namespace.as_deref() == Some(SODIPODI_NS) && a.name == "nodetypes")
                    .map(|a| a.value_range.clone()),
                host_prefix,
            });
        }
        if command_count > 1_000_000 {
            return Err(Error("document path-command budget exceeded".into()));
        }
        for o in &objects {
            if !o.nodetypes.foreign.is_empty() {
                reports.push(format!("object {}: {} imported node modes require explicit adoption before partial editing",o.id.0,o.nodetypes.foreign.len()));
            }
            for reason in o.blocked.iter().chain(&o.partial_blocked) {
                reports.push(format!(
                    "object {} ({}): {reason}",
                    o.id.0,
                    o.xml_id.as_deref().unwrap_or("no SVG id")
                ));
            }
        }
        drop(parsed);
        Ok(Self {
            source,
            reference,
            nodes,
            objects,
            allocator,
            document_to_viewport: view,
            reports,
            guards,
        })
    }
    /// Derived renderer input only: neutralize root transform and return its outside-viewBox affine.
    /// usvg0.48 applies this transform inside the viewBox; native source is never changed here.
    pub fn preview_projection(&self) -> Result<(String, Affine<Viewport, Viewport>)> {
        self.preview_projection_hidden(&BTreeSet::new())
    }
    /// Disposable editor-object suppression; original source/IDs/references are untouched.
    /// All patches share ORIGINAL source ranges, before root-transform neutralization.
    /// Identity for a static backdrop: changes wholly inside excluded path elements
    /// do not invalidate it. All ancestors, styles, resources and other source stay keyed.
    pub fn preview_backdrop_key(&self, hidden: &BTreeSet<ObjectId>) -> [u8; 32] {
        use sha2::{Digest, Sha256};
        let mut ranges = self
            .objects
            .iter()
            .filter(|o| hidden.contains(&o.id))
            .map(|o| self.nodes[o.node].range.clone())
            .collect::<Vec<_>>();
        ranges.sort_by_key(|r| r.start);
        let mut hash = Sha256::new();
        let mut cursor = 0;
        for range in ranges {
            if range.start >= cursor {
                hash.update(&self.source.as_bytes()[cursor..range.start]);
                cursor = range.end;
            }
        }
        hash.update(&self.source.as_bytes()[cursor..]);
        for id in hidden {
            hash.update(id.0.to_le_bytes());
        }
        hash.finalize().into()
    }
    pub fn preview_projection_hidden(
        &self,
        hidden: &BTreeSet<ObjectId>,
    ) -> Result<(String, Affine<Viewport, Viewport>)> {
        let root = self
            .nodes
            .first()
            .ok_or_else(|| Error("missing SVG root".into()))?;
        let attribute = root
            .attributes
            .iter()
            .find(|a| a.namespace.is_none() && a.name == "transform");
        let transform = matrix(attribute.map(|a| a.value.as_str()))?.cast();
        let mut patches = Vec::new();
        if let Some(a) = attribute {
            patches.push((a.value_range.clone(), String::new()));
        }
        // Embedded rasters are admitted by the bounded renderer. Linked resources
        // and nested SVG remain source-only; this disposable projection never saves.
        for (i, node) in self.nodes.iter().enumerate() {
            if node.namespace.as_deref() == Some(SVG_NS)
                && matches!(node.name.as_str(), "image" | "feImage")
                && self.reference_node() != Some(i)
            {
                for a in &node.attributes {
                    if a.name == "href"
                        && (a.namespace.is_none()
                            || a.namespace.as_deref() == Some("http://www.w3.org/1999/xlink"))
                        && !embedded_raster_href(&a.value)
                        && (node.name != "feImage" || !a.value.trim().starts_with('#'))
                    {
                        patches.push((a.value_range.clone(), String::new()));
                    }
                }
            }
        }
        for id in hidden {
            let o = self.object(*id)?;
            let node = &self.nodes[o.node];
            // usvg0.48 lets an earlier stylesheet !important outrank inline !important.
            // Empty disposable geometry also suppresses that case while retaining the
            // element, author ID and reference strings. This never reaches native Save.
            if let Some(range) = &o.d_range {
                patches.push((range.clone(), String::new()));
            }
            if let Some(style) = node
                .attributes
                .iter()
                .find(|a| a.namespace.is_none() && a.name == "style")
            {
                patches.push((
                    style.value_range.clone(),
                    xml_escape(&format!("{};display:none!important", style.value)),
                ));
            } else {
                patches.push((
                    o.insert_transform..o.insert_transform,
                    r#" style="display:none!important""#.into(),
                ));
            }
        }
        patches.sort_by_key(|(r, _)| std::cmp::Reverse(r.start));
        let mut source = self.source.clone();
        for (range, value) in patches {
            source.replace_range(range, &value);
        }
        if source.len() > 32 * 1024 * 1024 {
            return Err(Error("editor preview source exceeds size limit".into()));
        }
        Ok((source, transform))
    }
    pub fn source(&self) -> &str {
        &self.source
    }
    /// Center in root user units, independent of root transform and GTK zoom.
    pub fn document_center(&self) -> Result<Point<Document>> {
        let root = self
            .nodes
            .first()
            .ok_or_else(|| Error("missing root".into()))?;
        let get = |name: &str| {
            root.attributes
                .iter()
                .find(|a| a.namespace.is_none() && a.name == name)
                .map(|a| a.value.as_str())
        };
        if let Some(raw) = get("viewBox") {
            let v = raw
                .parse::<svgtypes::ViewBox>()
                .map_err(|_| Error("unresolved viewBox".into()))?;
            return Point::new(v.x + v.w / 2., v.y + v.h / 2.);
        }
        Point::new(
            length(get("width"), 300.)? / 2.,
            length(get("height"), 150.)? / 2.,
        )
    }
    pub fn document_to_viewport(&self) -> Option<Affine<Document, Viewport>> {
        self.document_to_viewport
    }
    pub fn reports(&self) -> &[String] {
        &self.reports
    }
    pub fn nodes(&self) -> &[SourceNode] {
        &self.nodes
    }
    pub fn objects(&self) -> &[BoundPath] {
        &self.objects
    }
    pub fn allocator(&self) -> &IdAllocator {
        &self.allocator
    }
    pub fn object(&self, id: ObjectId) -> Result<&BoundPath> {
        self.objects
            .iter()
            .find(|o| o.id == id)
            .ok_or_else(|| Error("unknown object identity".into()))
    }
    pub fn check_editable(&self, id: ObjectId, partial: bool) -> Result<()> {
        self.check_action(
            id,
            if partial {
                EditAction::PartialGeometry
            } else {
                EditAction::ObjectAffine
            },
        )
    }

    fn patch(&self, patches: Vec<(Range<usize>, String)>) -> Result<Self> {
        self.patch_ordered(patches, None)
    }
    fn patch_ordered(
        &self,
        mut patches: Vec<(Range<usize>, String)>,
        previous_order: Option<&[Option<usize>]>,
    ) -> Result<Self> {
        patches.sort_by_key(|p| p.0.start);
        let mut result = String::new();
        let mut cursor = 0;
        for (range, value) in patches {
            if range.start < cursor
                || range.end > self.source.len()
                || !self.source.is_char_boundary(range.start)
                || !self.source.is_char_boundary(range.end)
            {
                return Err(Error("overlapping/invalid source patch".into()));
            }
            result.push_str(&self.source[cursor..range.start]);
            result.push_str(&value);
            cursor = range.end;
        }
        result.push_str(&self.source[cursor..]);
        Self::parse_reusing_order(result, Some(self), previous_order)
    }
    /// Atomically stage absolute document-space affine edits. Local d spelling is unchanged.
    pub fn transform_objects(
        &self,
        ids: &BTreeSet<ObjectId>,
        delta: Affine<Document, Document>,
    ) -> Result<Self> {
        let mut patches = Vec::new();
        for id in ids {
            self.check_editable(*id, false)?;
            let o = self.object(*id)?;
            let geometry = o.path.as_ref().ok_or_else(|| Error("opaque path".into()))?;
            geometry.validate()?;
            for subpath in &geometry.subpaths {
                for anchor in &subpath.anchors {
                    let p = o.own_transform.point(anchor.point)?;
                    checked_document_point(o.ancestor_transform, p)?;
                }
            }

            if delta.values() == Affine::<Document, Document>::identity().values() {
                continue;
            }
            let own = o
                .own_transform
                .then(o.ancestor_transform)?
                .then(delta)?
                .then(o.ancestor_transform.inverse()?)?;
            let candidate_map = own.then(o.ancestor_transform)?;
            let validate_point = |point: Point<Local>| -> Result<()> {
                let old = o.local_to_document.point(point)?;
                let expected = apply_document_transform(delta, old)?;
                let actual = candidate_map.point(point)?;
                let tolerance = 128.
                    * f64::EPSILON
                    * (expected.x - old.x)
                        .abs()
                        .max((expected.y - old.y).abs())
                        .max(1.);
                if (actual.x - expected.x)
                    .abs()
                    .max((actual.y - expected.y).abs())
                    > tolerance
                {
                    return Err(Error(
                        "object transform conjugation exceeds numeric envelope".into(),
                    ));
                }
                Ok(())
            };
            for subpath in &geometry.subpaths {
                for anchor in &subpath.anchors {
                    validate_point(anchor.point)?;
                }
                for segment in &subpath.segments {
                    match segment.kind {
                        SegmentKind::Cubic { first, second } => {
                            validate_point(first)?;
                            validate_point(second)?;
                        }
                        SegmentKind::Quadratic { control } => {
                            validate_point(control)?;
                        }
                        SegmentKind::Arc { rx, ry, .. } => {
                            let v = candidate_map.values();
                            let bound =
                                (v[0].abs() + v[2].abs()).max(v[1].abs() + v[3].abs()) * rx.max(ry);
                            finite(&[bound])?;
                        }
                        _ => (),
                    }
                }
            }

            let v = own.values();
            let value = format!(
                "matrix({} {} {} {} {} {})",
                v[0], v[1], v[2], v[3], v[4], v[5]
            );
            if v == o.own_transform.values() {
                continue;
            }
            if let Some(range) = &o.transform_range {
                patches.push((range.clone(), value));
            } else {
                patches.push((
                    o.insert_transform..o.insert_transform,
                    format!(" transform=\"{value}\""),
                ));
            }
        }
        if patches.is_empty() {
            return Ok(self.clone());
        }
        self.patch(patches)
    }
    /// Stage a same-topology geometry edit and reparse; opaque source outside changed d is retained exactly.
    pub fn replace_geometry(&self, id: ObjectId, desired: &Path) -> Result<Self> {
        self.replace_geometry_inner(id, desired, false, None, None)
    }
    /// Explicit mode authoring may materialize line controls exactly; IDs/topology stay fixed.
    pub fn author_geometry(&self, id: ObjectId, desired: &Path) -> Result<Self> {
        self.replace_geometry_inner(id, desired, true, None, None)
    }
    /// Explicit host-mode recovery waives only the foreign-mode guard, never opaque/private/LPE guards.
    pub fn recover_node_modes(&self, id: ObjectId, desired: &Path, codes: &str) -> Result<Self> {
        self.replace_geometry_inner(id, desired, true, Some(codes), None)
    }
    pub fn projected_nodetypes(path: &Path) -> Option<String> {
        nodetypes::project(path)
    }
    /// Drawing alone may extend/prepend one originally-open line/cubic subpath.
    /// Retained points/IDs/source direction and all other subpaths are preserved.
    pub fn author_subpath_drawing(
        &self,
        id: ObjectId,
        subpath: SubpathId,
        desired: &Path,
    ) -> Result<Self> {
        self.author_open_extension(id, subpath, desired, false)
    }
    /// Endpoint construction owns one new Vector cubic and its formerly-unused connecting side.
    pub fn author_endpoint_extrusion(
        &self,
        id: ObjectId,
        subpath: SubpathId,
        desired: &Path,
    ) -> Result<Self> {
        self.author_open_extension(id, subpath, desired, true)
    }
    fn author_open_extension(
        &self,
        id: ObjectId,
        subpath: SubpathId,
        desired: &Path,
        extrusion: bool,
    ) -> Result<Self> {
        self.check_editable(id, true)?;
        desired.validate()?;
        let original = self
            .object(id)?
            .path
            .as_ref()
            .ok_or_else(|| Error("opaque drawing target".into()))?;
        if original == desired {
            return Ok(self.clone());
        }
        if original.subpaths.len() != desired.subpaths.len() {
            return Err(Error("drawing cannot replace compound structure".into()));
        }
        let mut found = false;
        for (old, new) in original.subpaths.iter().zip(&desired.subpaths) {
            if old.id != subpath {
                if old != new {
                    return Err(Error("drawing changed an untouched subpath".into()));
                }
                continue;
            }
            found = true;
            if old.id != new.id
                || old.closed
                || old
                    .segments
                    .iter()
                    .chain(&new.segments)
                    .any(|s| !matches!(s.kind, SegmentKind::Line | SegmentKind::Cubic { .. }))
            {
                return Err(Error("continue requires an open line/cubic subpath".into()));
            }
            let offset = new
                .anchors
                .iter()
                .position(|a| a.id == old.anchors[0].id)
                .ok_or_else(|| Error("drawing lost retained nodes".into()))?;
            if new.anchors.len() < old.anchors.len()
                || offset + old.anchors.len() > new.anchors.len()
                || offset != 0 && offset + old.anchors.len() != new.anchors.len()
            {
                return Err(Error("drawing may extend only one endpoint".into()));
            }
            let prepend = offset > 0;
            let boundary = if prepend { 0 } else { old.anchors.len() - 1 };
            if extrusion {
                if new.closed || new.anchors.len() != old.anchors.len() + 1 {
                    return Err(Error("extrusion adds exactly one open endpoint".into()));
                }
                let added = if prepend {
                    &new.anchors[0]
                } else {
                    new.anchors.last().unwrap()
                };
                let edge = if prepend {
                    &new.segments[0]
                } else {
                    new.segments.last().unwrap()
                };
                let point = old.anchors[boundary].point;
                if added.point != point
                    || added.incoming != HandleMode::Vector
                    || added.outgoing != HandleMode::Vector
                    || added.symmetrical
                    || !matches!(edge.kind,SegmentKind::Cubic{first,second}if first==point&&second==point)
                {
                    return Err(Error(
                        "extrusion seed must be a coincident straight Vector cubic".into(),
                    ));
                }
            }
            for (i, (a, b)) in old.anchors.iter().zip(&new.anchors[offset..]).enumerate() {
                if a.id != b.id
                    || a.point != b.point
                    || i != boundary
                        && !(new.closed && (i == 0 || i + 1 == old.anchors.len()))
                        && a != b
                {
                    return Err(Error("drawing changed retained nodes or modes".into()));
                }
                if i == boundary || new.closed && (i == 0 || i + 1 == old.anchors.len()) {
                    let compatible = |side: Side, from: HandleMode, to: HandleMode| {
                        from == to
                            || extrusion
                                && side
                                    == if prepend {
                                        Side::Incoming
                                    } else {
                                        Side::Outgoing
                                    }
                                && to == HandleMode::Vector
                            || from == HandleMode::Automatic && to == HandleMode::Aligned
                            || (side
                                == if prepend {
                                    Side::Incoming
                                } else {
                                    Side::Outgoing
                                }
                                || new.closed
                                    && (side == Side::Incoming && i == 0
                                        || side == Side::Outgoing && i + 1 == old.anchors.len()))
                                && from == HandleMode::Vector
                                && to == HandleMode::Free
                    };
                    if (a.symmetrical != b.symmetrical && !(extrusion && !b.symmetrical))
                        || !compatible(Side::Incoming, a.incoming, b.incoming)
                        || !compatible(Side::Outgoing, a.outgoing, b.outgoing)
                    {
                        return Err(Error("drawing changed unrelated endpoint modes".into()));
                    }
                }
            }
            for (i, a) in old.segments.iter().enumerate() {
                let b = new
                    .segments
                    .get(offset + i)
                    .ok_or_else(|| Error("drawing lost retained segments".into()))?;
                if a.id != b.id || a.start != b.start || a.end != b.end {
                    return Err(Error("drawing reordered retained segments".into()));
                }
                match (&a.kind, &b.kind) {
                    (SegmentKind::Line, SegmentKind::Line) => (),
                    (
                        SegmentKind::Cubic {
                            first: a1,
                            second: a2,
                        },
                        SegmentKind::Cubic {
                            first: b1,
                            second: b2,
                        },
                    ) => {
                        let allow_first = !extrusion
                            && (prepend || new.closed)
                            && i == 0
                            && old.anchors[0].outgoing != HandleMode::Free;
                        let allow_second = !extrusion
                            && (!prepend || new.closed)
                            && i + 1 == old.segments.len()
                            && old.anchors.last().unwrap().incoming != HandleMode::Free;
                        if !allow_first && a1 != b1 || !allow_second && a2 != b2 {
                            return Err(Error(
                                "drawing changed an unrelated retained control".into(),
                            ));
                        }
                    }
                    _ => return Err(Error("drawing changed retained segment family".into())),
                }
            }
            if new.anchors.len() == old.anchors.len() && !new.closed {
                return Err(Error("drawing has no new stroke geometry".into()));
            }
        }
        if !found {
            return Err(Error("unknown continuation subpath".into()));
        }
        self.replace_geometry_inner(
            id,
            desired,
            true,
            None,
            Some(if extrusion {
                TopologyPatch::Extrusion
            } else {
                TopologyPatch::Drawing
            }),
        )
    }
    fn replace_geometry_inner(
        &self,
        id: ObjectId,
        desired: &Path,
        author: bool,
        recovery: Option<&str>,
        topology: Option<TopologyPatch>,
    ) -> Result<Self> {
        let staged = self.geometry_patch(id, desired, author, recovery, topology)?;
        if staged.patches.is_empty() {
            return Ok(self.clone());
        }
        let GeometryPatch {
            patches,
            ops,
            host,
            write_state,
        } = staged;
        let candidate = self.patch(patches)?;
        let actual = candidate
            .object(id)?
            .path
            .as_ref()
            .ok_or_else(|| Error("staged path became opaque".into()))?;
        if (write_state && !candidate.object(id)?.has_authoritative_state())
            || candidate
                .first_blocking(id, EditAction::ForeignModeRecovery)?
                .is_some()
            || path::from_geometry(actual)? != ops
            || actual != desired
            || candidate.object(id)?.nodetypes.codes != host
        {
            return Err(Error("staged geometry/source mismatch".into()));
        }
        Ok(candidate)
    }
    fn geometry_patch(
        &self,
        id: ObjectId,
        desired: &Path,
        author: bool,
        recovery: Option<&str>,
        topology: Option<TopologyPatch>,
    ) -> Result<GeometryPatch> {
        self.check_editable(id, recovery.is_none())?;
        if recovery.is_some() {
            self.check_action(id, EditAction::ForeignModeRecovery)?;
        }
        desired.validate()?;
        let o = self.object(id)?;
        let original = o
            .path
            .as_ref()
            .ok_or_else(|| Error("opaque original path".into()))?;
        let same_layout = original.subpaths.len() == desired.subpaths.len()
            && original
                .subpaths
                .iter()
                .zip(&desired.subpaths)
                .all(|(a, b)| {
                    a.id == b.id
                        && a.closed == b.closed
                        && a.anchors.len() == b.anchors.len()
                        && a.anchors.iter().zip(&b.anchors).all(|(x, y)| x.id == y.id)
                        && a.segments.len() == b.segments.len()
                        && a.segments.iter().zip(&b.segments).all(|(x, y)| {
                            x.id == y.id
                                && x.start == y.start
                                && x.end == y.end
                                && (std::mem::discriminant(&x.kind)
                                    == std::mem::discriminant(&y.kind)
                                    || (author
                                        && matches!(x.kind, SegmentKind::Line)
                                        && matches!(y.kind, SegmentKind::Cubic { .. })))
                        })
                });
        if !same_layout && topology.is_none() {
            return Err(Error("same-topology patch cannot change IDs, segment types or adjacency; explicit remap required".into()));
        }
        let ops = path::from_geometry(desired)?;
        let rewritten = if topology.is_some() {
            let old = path::drawing_keys(original);
            if old.len() != o.commands.len() {
                return Err(Error("unresolved continuation source spans".into()));
            }
            let indices = old
                .iter()
                .enumerate()
                .map(|(i, key)| (*key, i))
                .collect::<std::collections::BTreeMap<_, _>>();
            let keys = path::drawing_keys(desired);
            let mapping = keys
                .iter()
                .map(|key| indices.get(key).copied())
                .collect::<Vec<_>>();
            if topology == Some(TopologyPatch::Editing) {
                path::rewrite_topology(&o.d, &o.commands, &ops, &mapping)?
            } else {
                path::rewrite_drawing(&o.d, &o.commands, &ops, &mapping)?
            }
        } else {
            path::rewrite(&o.d, &o.commands, &ops)?
        };
        let mut host = if let Some(codes) = recovery {
            Some(codes.to_owned())
        } else if author || o.metadata.is_some() || o.nodetypes.codes.is_some() {
            nodetypes::project(desired)
        } else {
            None
        };
        let mut checked = desired.clone();
        let mut binding = nodetypes::bind(host.as_deref(), &ops, &mut checked, false);
        if (matches!(
            topology,
            Some(TopologyPatch::Extrusion | TopologyPatch::Editing)
        ) || o.has_authoritative_state() && o.nodetypes.codes.is_none())
            && binding.invalid.is_some()
        {
            host = None;
            checked = desired.clone();
            binding = nodetypes::bind(None, &ops, &mut checked, false);
        }
        if let Some(error) = binding.invalid {
            return Err(Error(error));
        }
        let write_state = (author || o.metadata.is_some()) && binding.foreign.is_empty();
        if o.metadata.is_some() && !write_state {
            return Err(Error(
                "recovery cannot invalidate accepted private state".into(),
            ));
        }
        for sub in &desired.subpaths {
            for a in &sub.anchors {
                checked_document_point(o.local_to_document, a.point)?;
            }
            for seg in &sub.segments {
                if let SegmentKind::Cubic { first, second } = seg.kind {
                    checked_document_point(o.local_to_document, first)?;
                    checked_document_point(o.local_to_document, second)?;
                }
            }
        }
        if desired == original && host == o.nodetypes.codes && (!author || o.metadata.is_some()) {
            return Ok(GeometryPatch {
                patches: vec![],
                ops,
                host,
                write_state,
            });
        }
        let mut patches = Vec::new();
        if rewritten != o.d {
            patches.push((
                o.d_range
                    .clone()
                    .ok_or_else(|| Error("missing d binding".into()))?,
                rewritten.clone(),
            ));
        }
        let mut insertion = String::new();
        if host != o.nodetypes.codes {
            if let Some(codes) = &host {
                if let Some(range) = &o.host_range {
                    patches.push((range.clone(), xml_escape(codes)));
                } else {
                    if o.host_prefix.is_empty() {
                        return Err(Error("no safe host prefix".into()));
                    }
                    insertion.push_str(&format!(
                        " xmlns:{}=\"{SODIPODI_NS}\" {}:nodetypes=\"{}\"",
                        o.host_prefix,
                        o.host_prefix,
                        xml_escape(codes)
                    ));
                }
            } else if o.host_range.is_some() {
                // Explicit drawing topology can leave the proven host slot subset
                // (e.g. a two-node closed loop). Retain all modes in signed v1;
                // remove only the previously validated expanded-name host attribute.
                if topology.is_some()
                    && write_state
                    && o.nodetypes.invalid.is_none()
                    && o.nodetypes.foreign.is_empty()
                {
                    let attribute = self.nodes[o.node]
                        .attributes
                        .iter()
                        .find(|a| {
                            a.namespace.as_deref() == Some(SODIPODI_NS) && a.name == "nodetypes"
                        })
                        .ok_or_else(|| Error("missing validated host attribute".into()))?;
                    patches.push((attribute.range.clone(), String::new()));
                } else {
                    return Err(Error(
                        "cannot discard existing host binding implicitly".into(),
                    ));
                }
            }
        }
        if write_state {
            let state = metadata::write(
                id,
                desired,
                &rewritten,
                o.metadata.as_ref(),
                host.as_deref(),
            )?;
            let escaped = xml_escape(&state);
            if let Some(range) = &o.metadata_range {
                patches.push((range.clone(), escaped));
            } else {
                if o.metadata_prefix.is_empty() {
                    return Err(Error("no safe metadata prefix".into()));
                }
                let prefix = &o.metadata_prefix;
                insertion.push_str(&format!(
                    " xmlns:{prefix}=\"{}\" {prefix}:edit-state=\"{escaped}\"",
                    metadata::NS
                ));
            }
        }
        if !insertion.is_empty() {
            patches.push((o.insert_transform..o.insert_transform, insertion));
        }
        if patches.is_empty() {
            return Ok(GeometryPatch {
                patches: vec![],
                ops,
                host,
                write_state,
            });
        }
        Ok(GeometryPatch {
            patches,
            ops,
            host,
            write_state,
        })
    }
    fn fresh_xml_id(&self, base: &str) -> Result<String> {
        let occupied = self
            .nodes
            .iter()
            .flat_map(|n| &n.attributes)
            .filter(|a| a.namespace.is_none() && a.name == "id")
            .map(|a| a.value.as_str())
            .collect::<BTreeSet<_>>();
        for suffix in 0..=self.nodes.len() {
            let candidate = if suffix == 0 {
                base.to_string()
            } else {
                format!("{base}-{suffix}")
            };
            if !occupied.contains(candidate.as_str()) {
                return Ok(candidate);
            }
        }
        Err(Error("SVG ID allocation failed".into()))
    }
    fn insert_root_child(&self, element: String) -> Result<Self> {
        let root = self
            .nodes
            .first()
            .ok_or_else(|| Error("missing root".into()))?;
        let raw = &self.source[root.range.clone()];
        if raw.ends_with("/>") {
            let qname = raw[1..]
                .split(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>')
                .next()
                .ok_or_else(|| Error("root QName missing".into()))?;
            let at = root.range.end - 2;
            self.patch(vec![(at..root.range.end, format!(">{element}</{qname}>"))])
        } else {
            let close = root.range.start
                + raw
                    .rfind("</")
                    .ok_or_else(|| Error("root closing tag missing".into()))?;
            self.patch(vec![(close..close, element)])
        }
    }
    /// Authored root-space geometry, including a shared-anchor cubic seam, plus v1 state atomically.
    pub fn append_authored_path(&self, id: ObjectId, path: &Path) -> Result<Self> {
        self.check_append()?;
        let ops = path::from_geometry(path)?;
        let d = ops
            .iter()
            .map(path::canonical)
            .collect::<Vec<_>>()
            .join(" ");
        let state = metadata::write(id, path, &d, None, nodetypes::project(path).as_deref())?;
        let xml_id = self.fresh_xml_id(&format!("bezziator-path-{:032x}", id.0))?;
        let host = nodetypes::project(path)
            .map(|c| format!(" xmlns:bznode=\"{SODIPODI_NS}\" bznode:nodetypes=\"{c}\""))
            .unwrap_or_default();
        let element = format!(
            "<path{host} xmlns=\"{SVG_NS}\" xmlns:bzstate=\"{}\" bzstate:edit-state=\"{}\" id=\"{xml_id}\" fill=\"none\" stroke=\"#315caa\" stroke-width=\"2\" d=\"{}\"/>\n",
            metadata::NS,
            xml_escape(&state),
            xml_escape(&d)
        );
        let next = self.insert_root_child(element)?;
        if next.object(id)?.path.as_ref() != Some(path) {
            return Err(Error("authored path/state/source disagree".into()));
        }
        Ok(next)
    }
    /// Append an ordinary root-space path; existing source and identities remain intact.
    pub fn append_path(&self, d: &str) -> Result<(Self, ObjectId)> {
        self.check_append()?;
        parse_commands(d)?;
        let xml_id = self.fresh_xml_id(&format!("bezziator-path-{}", self.allocator.next()))?;
        let element = format!(
            "<path xmlns=\"{SVG_NS}\" id=\"{xml_id}\" fill=\"none\" stroke=\"#315caa\" stroke-width=\"2\" d=\"{}\"/>\n",
            xml_escape(d)
        );
        let next = self.insert_root_child(element)?;
        let id = next
            .objects
            .last()
            .ok_or_else(|| Error("new binding missing".into()))?
            .id;
        Ok((next, id))
    }
    /// R1 provisional endpoint creation: one open line/cubic subpath, endpoint only. No approximation.
    pub fn extrude_endpoint(&self, id: ObjectId, anchor: AnchorId) -> Result<(Self, AnchorId)> {
        self.check_editable(id, true)?;
        let o = self.object(id)?;
        let p = o.path.as_ref().unwrap();
        if o.metadata.is_some() {
            return Err(Error("authored-path extrusion requires metadata topology update; use Pen until supported".into()));
        }
        if p.subpaths.len() != 1
            || p.subpaths[0].closed
            || p.subpaths[0].anchors.last().map(|a| a.id) != Some(anchor)
            || p.subpaths[0]
                .segments
                .iter()
                .any(|s| !matches!(s.kind, SegmentKind::Line | SegmentKind::Cubic { .. }))
        {
            return Err(Error(
                "extrude requires the last endpoint of one open line/cubic subpath".into(),
            ));
        }
        let point = p.anchor(anchor).unwrap().point;
        let d = format!("{} L{} {}", o.d, point.x, point.y);
        let next = self.patch(vec![(
            o.d_range.clone().ok_or_else(|| Error("missing d".into()))?,
            d,
        )])?;
        let new = next.object(id)?.path.as_ref().unwrap().subpaths[0]
            .anchors
            .last()
            .unwrap()
            .id;
        Ok((next, new))
    }
}
