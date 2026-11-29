// SPDX-License-Identifier: GPL-3.0-or-later
//! Current-snapshot capabilities only. No operation outcomes or renderer-owned truth.
use crate::*;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreviewProfile {
    pub id: String,
    pub text_enabled: bool,
    pub images_denied: bool,
}
impl PreviewProfile {
    pub fn cpu() -> Self {
        Self {
            id: "resvg-0.48.1/system-text/bounded-embedded-raster/v2".into(),
            text_enabled: true,
            images_denied: true,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreviewToken {
    pub text_enabled: bool,
    pub images_denied: bool,
    pub source_sha256: [u8; 32],
    pub profile: String,
    pub generation: u64,
}
#[derive(Clone, Debug, PartialEq)]
pub enum PreviewIssue {
    TextDisabled,
    UninterpretedPathGeometry,
    ImageResourceDenied,
    EmbeddedRasterLimits,
    ExternalFilterImageDenied,
    ForeignRenderingUnverified,
    ExternalStyleUnverified,
    FontResourcesUnverified,
    RootClip,
    Downsample { scale: f64 },
    ParseFailure(String),
    PrecisionFailure(String),
    PixelBudget(String),
    AllocationFailure(String),
    WorkerFailure(String),
}
impl PreviewIssue {
    pub fn detail(&self) -> String {
        match self {
            Self::UninterpretedPathGeometry=>"This path geometry could not be interpreted; its preview is unverified. SVG source is preserved.".into(),
            Self::TextDisabled => {
                "Text is not drawn in this preview; SVG text is preserved.".into()
            }
            Self::ImageResourceDenied => {
                "Linked or unsupported image is preserved but not drawn. Embed PNG, JPEG or WebP to preview it, or use Import reference image for a tracing resource.".into()
            }
            Self::EmbeddedRasterLimits => "Embedded PNG/JPEG/WebP is previewed within 8 MiB per image, 16384 per side and 16 megapixels total. Invalid/over-budget resources are omitted; source is preserved.".into(),
            Self::ExternalFilterImageDenied => {
                "This preview does not load external filter images; internal element references may render."
                    .into()
            }
            Self::ForeignRenderingUnverified => {
                "Element or ancestor rendering context is unverified under this preview profile"
                    .into()
            }
            Self::ExternalStyleUnverified => {
                "External stylesheets/resource grammars are unverified; source is preserved".into()
            }
            Self::FontResourcesUnverified => {
                "External font/resource behavior is unverified; no complete URL grammar is claimed"
                    .into()
            }
            Self::RootClip => {
                "Root-transform/page clipping is limited; affected overlay/picking is disabled"
                    .into()
            }
            Self::Downsample { scale } => format!(
                "Preview raster downsampled to {:.4}% for the pixel budget",
                scale * 100.
            ),
            Self::ParseFailure(e) => format!("Renderer parse failed: {e}"),
            Self::PrecisionFailure(e) => format!("Renderer precision limit: {e}"),
            Self::PixelBudget(e) => format!("Preview pixel budget: {e}"),
            Self::AllocationFailure(e) => format!("Preview allocation failed: {e}"),
            Self::WorkerFailure(e) => format!("Preview worker failed: {e}"),
        }
    }
    fn unavailable(&self) -> bool {
        matches!(
            self,
            Self::ParseFailure(_)
                | Self::PrecisionFailure(_)
                | Self::PixelBudget(_)
                | Self::AllocationFailure(_)
                | Self::WorkerFailure(_)
        )
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewSubject {
    Document,
    Node(usize),
    Object(ObjectId),
}
#[derive(Clone, Debug, PartialEq)]
pub struct PreviewObservation {
    pub token: PreviewToken,
    pub subject: PreviewSubject,
    pub issue: PreviewIssue,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Retention {
    BoundPath,
    PreservedOpaque,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewCapability {
    NoKnownLimitation,
    Limited,
    Unavailable,
    NotApplicable,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotLocator {
    pub node: usize,
    pub namespace: Option<String>,
    pub name: String,
    pub range: Range<usize>,
    pub line: usize,
    pub xml_id: Option<String>,
    pub object: Option<ObjectId>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct CompatibilityRow {
    pub locator: SnapshotLocator,
    pub retention: Retention,
    pub object_affine: bool,
    pub partial_geometry: bool,
    /// Whole-path Q/A restriction used by node Move/Rotate/Scale, distinct from source guards.
    pub node_transform_notice: Option<&'static str>,
    pub local_guards: Vec<FindingId>,
    pub preview: PreviewCapability,
    pub preview_issues: Vec<PreviewIssue>,
    search: String,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CompatibilityCounts {
    pub elements: usize,
    pub bound_paths: usize,
    pub opaque_elements: usize,
    pub object_editable: usize,
    pub partial_editable: usize,
    pub preview_limited: usize,
    pub preview_unavailable: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportFilter {
    All,
    Editing,
    Preview,
}
#[derive(Clone, Debug, PartialEq)]
pub struct CompatibilityReport {
    pub token: PreviewToken,
    pub profile: PreviewProfile,
    pub rows: Vec<CompatibilityRow>,
    pub guards: Vec<GuardFact>,
    pub global_guards: Vec<FindingId>,
    pub document_preview: Vec<PreviewIssue>,
    pub counts: CompatibilityCounts,
    object_rows: BTreeMap<ObjectId, usize>,
    guard_search: Vec<String>,
}
impl CompatibilityReport {
    /// Full matching totals; callers materialize only the returned bounded page.
    pub fn page(
        &self,
        filter: ReportFilter,
        query: &str,
        page: usize,
        page_size: usize,
    ) -> (usize, Vec<usize>) {
        let query = query.to_lowercase();
        let size = page_size.clamp(1, 100);
        let start = page.saturating_mul(size);
        let mut total = 0;
        let mut rows = Vec::new();
        let guard_matches = self
            .guard_search
            .iter()
            .map(|s| s.contains(&query))
            .collect::<Vec<_>>();
        let global_search = self.global_guards.iter().any(|i| guard_matches[i.0]);
        let preview_search = self
            .document_preview
            .iter()
            .any(|i| i.detail().to_lowercase().contains(&query));
        for (index, row) in self.rows.iter().enumerate() {
            let editing =
                !row.object_affine || !row.partial_geometry || row.node_transform_notice.is_some();
            let preview = matches!(
                self.effective_preview(row),
                PreviewCapability::Limited | PreviewCapability::Unavailable
            );
            if (filter == ReportFilter::Editing && !editing)
                || (filter == ReportFilter::Preview && !preview)
            {
                continue;
            }
            if !query.is_empty()
                && !row.search.contains(&query)
                && !row.local_guards.iter().any(|i| guard_matches[i.0])
                && !(row.locator.object.is_some() && global_search)
                && !(preview_search && row.preview != PreviewCapability::NotApplicable)
            {
                continue;
            }
            if total >= start && rows.len() < size {
                rows.push(index)
            }
            total += 1;
        }
        (total, rows)
    }
    pub fn effective_preview(&self, row: &CompatibilityRow) -> PreviewCapability {
        if row.preview == PreviewCapability::NotApplicable {
            return row.preview;
        }
        if self.document_preview.iter().any(PreviewIssue::unavailable) {
            return PreviewCapability::Unavailable;
        }
        if row.preview == PreviewCapability::Unavailable {
            return row.preview;
        }
        if !self.document_preview.is_empty() {
            return PreviewCapability::Limited;
        }
        row.preview
    }
    pub fn origin_details(&self, origin: &GuardOrigin) -> String {
        let position = self
            .rows
            .binary_search_by_key(&origin.start, |r| r.locator.range.start)
            .ok();
        if let Some(i) = position {
            let l = &self.rows[i].locator;
            format!(
                "{} · line {} · node {} · attribute {:?}",
                l.name, l.line, l.node, origin.attribute
            )
        } else {
            format!(
                "Document markup bytes {}..{} · attribute {:?}",
                origin.start, origin.end, origin.attribute
            )
        }
    }
    pub fn row_details(&self, index: usize) -> String {
        let r = &self.rows[index];
        let l = &r.locator;
        let mut s = format!(
            "{} · line {} · {}\nSource: {:?}. Object affine: {}; partial geometry: {}. Preview: {:?}.",
            l.name,
            l.line,
            l.xml_id.as_deref().unwrap_or("anonymous"),
            r.retention,
            if r.object_affine {
                "available"
            } else {
                "blocked or unsupported"
            },
            if r.partial_geometry {
                "available"
            } else {
                "blocked or unsupported"
            },
            self.effective_preview(r)
        );
        if let Some(notice) = r.node_transform_notice {
            s.push_str(&format!("\n{notice}"));
        }
        for id in &r.local_guards {
            let f = &self.guards[id.0];
            s.push_str(&format!("\n{:?}: {} [finding {}]", f.code, f.detail, id.0));
            if let Some(origin) = f.origins.first() {
                s.push_str(&format!("\nOrigin: {}", self.origin_details(origin)));
            }
        }
        if l.object.is_some() && !self.global_guards.is_empty() {
            s.push_str("\nShared document guards apply; see global findings above.");
        }
        for issue in &r.preview_issues {
            s.push_str(&format!("\n{}", issue.detail()));
        }
        s.push_str(&format!(
            "\nLocator: snapshot node {} · bytes {}..{} · {{{}}}{} · object {:?}",
            l.node,
            l.range.start,
            l.range.end,
            l.namespace.as_deref().unwrap_or(""),
            l.name,
            l.object
        ));
        s
    }
    /// Pure merge. Invalid subjects and stale source/profile/generation never enter the report.
    pub fn merge(&mut self, observation: PreviewObservation) -> bool {
        let accepted = self.merge_inner(observation);
        if accepted {
            self.recount()
        }
        accepted
    }
    pub fn merge_many(
        &mut self,
        observations: impl IntoIterator<Item = PreviewObservation>,
    ) -> usize {
        let mut accepted = 0;
        for o in observations {
            accepted += usize::from(self.merge_inner(o))
        }
        if accepted > 0 {
            self.recount()
        }
        accepted
    }
    fn merge_inner(&mut self, observation: PreviewObservation) -> bool {
        if observation.token != self.token {
            return false;
        }
        let issue = observation.issue;
        if let PreviewIssue::Downsample { scale } = issue
            && (!scale.is_finite() || scale <= 0. || scale >= 1.)
        {
            return false;
        }
        match observation.subject {
            PreviewSubject::Document => {
                if !self.document_preview.contains(&issue) {
                    self.document_preview.push(issue)
                }
            }
            subject => {
                let row = match subject {
                    PreviewSubject::Node(i) => self.rows.get_mut(i),
                    PreviewSubject::Object(id) => self
                        .object_rows
                        .get(&id)
                        .and_then(|i| self.rows.get_mut(*i)),
                    _ => None,
                };
                let Some(row) = row else { return false };
                row.preview =
                    if row.preview == PreviewCapability::Unavailable || issue.unavailable() {
                        PreviewCapability::Unavailable
                    } else {
                        PreviewCapability::Limited
                    };
                if !row.preview_issues.contains(&issue) {
                    row.search.push_str(&issue.detail().to_lowercase());
                    row.preview_issues.push(issue)
                }
            }
        }
        true
    }
    fn recount(&mut self) {
        self.counts = CompatibilityCounts {
            elements: self.rows.len(),
            ..Default::default()
        };
        for row in &self.rows {
            if row.retention == Retention::BoundPath {
                self.counts.bound_paths += 1
            } else {
                self.counts.opaque_elements += 1
            }
            self.counts.object_editable += usize::from(row.object_affine);
            self.counts.partial_editable +=
                usize::from(row.partial_geometry && row.node_transform_notice.is_none());
            match self.effective_preview(row) {
                PreviewCapability::Limited => self.counts.preview_limited += 1,
                PreviewCapability::Unavailable => self.counts.preview_unavailable += 1,
                _ => (),
            }
        }
    }
}
impl SvgDocument {
    pub fn preview_token(&self, profile: &PreviewProfile, generation: u64) -> PreviewToken {
        PreviewToken {
            text_enabled: profile.text_enabled,
            images_denied: profile.images_denied,
            source_sha256: Sha256::digest(self.source.as_bytes()).into(),
            profile: profile.id.clone(),
            generation,
        }
    }
    pub fn compatibility_report(
        &self,
        profile: PreviewProfile,
        generation: u64,
    ) -> CompatibilityReport {
        let token = self.preview_token(&profile, generation);
        let object_by_node = self
            .objects
            .iter()
            .map(|o| (o.node, o))
            .collect::<BTreeMap<_, _>>();
        let mut lines = vec![0];
        for (i, b) in self.source.bytes().enumerate() {
            if b == b'\n' || (b == b'\r' && self.source.as_bytes().get(i + 1) != Some(&b'\n')) {
                lines.push(i + 1)
            }
        }
        let mut rows = Vec::with_capacity(self.nodes.len());
        let mut nonpainted = Vec::with_capacity(self.nodes.len());
        let mut metadata_context = Vec::with_capacity(self.nodes.len());
        let mut unverified_context = Vec::with_capacity(self.nodes.len());
        for (index, n) in self.nodes.iter().enumerate() {
            let get = |name: &str| {
                n.attributes
                    .iter()
                    .find(|a| a.namespace.is_none() && a.name == name)
                    .map(|a| a.value.as_str())
            };
            let o = object_by_node.get(&index).copied();
            let local_guards = o.map(|o| o.guard_ids.clone()).unwrap_or_default();
            let ancestor_nonpainted = n.parent.is_some_and(|p| nonpainted[p]);
            let own_nonpainted = n.namespace.as_deref() == Some(SVG_NS)
                && matches!(n.name.as_str(), "defs" | "metadata" | "title" | "desc");
            nonpainted.push(ancestor_nonpainted || own_nonpainted);
            let mut issues = Vec::new();
            if o.is_some_and(|o| o.path.is_none()) {
                issues.push(PreviewIssue::UninterpretedPathGeometry);
            }
            let standard = n.namespace.as_deref() == Some(SVG_NS);
            if standard {
                if !profile.text_enabled && matches!(n.name.as_str(), "text" | "tspan" | "textPath")
                {
                    issues.push(PreviewIssue::TextDisabled)
                }
                if profile.images_denied
                    && n.name == "image"
                    && self.reference_node() != Some(index)
                {
                    issues.push(
                        if n.attributes
                            .iter()
                            .any(|a| a.name == "href" && embedded_raster_href(&a.value))
                        {
                            PreviewIssue::EmbeddedRasterLimits
                        } else {
                            PreviewIssue::ImageResourceDenied
                        },
                    )
                }
                if profile.images_denied && n.name == "feImage" {
                    let href = get("href").or_else(|| {
                        n.attributes
                            .iter()
                            .find(|a| {
                                a.namespace.as_deref() == Some("http://www.w3.org/1999/xlink")
                                    && a.name == "href"
                            })
                            .map(|a| a.value.as_str())
                    });
                    if href.is_some_and(|h| !h.trim().starts_with('#') && !embedded_raster_href(h))
                    {
                        issues.push(PreviewIssue::ExternalFilterImageDenied)
                    } else if href.is_some_and(embedded_raster_href) {
                        issues.push(PreviewIssue::EmbeddedRasterLimits)
                    }
                }
                if n.name == "link" {
                    issues.push(PreviewIssue::ExternalStyleUnverified)
                }
                if n.name == "style" && self.source[n.range.clone()].contains("@font-face") {
                    issues.push(PreviewIssue::FontResourcesUnverified)
                }
                if n.name == "style" && self.source[n.range.clone()].contains("@import") {
                    issues.push(PreviewIssue::ExternalStyleUnverified)
                }
            } else if !own_nonpainted {
                issues.push(PreviewIssue::ForeignRenderingUnverified)
            }
            let known_metadata = (n.namespace.as_deref() == Some(INKSCAPE_NS)
                && matches!(n.name.as_str(), "namedview" | "path-effect"))
                || (n.namespace.as_deref() == Some(SODIPODI_NS) && n.name == "namedview");
            let known_svg = standard
                && matches!(
                    n.name.as_str(),
                    "svg"
                        | "g"
                        | "a"
                        | "path"
                        | "rect"
                        | "circle"
                        | "ellipse"
                        | "line"
                        | "polyline"
                        | "polygon"
                        | "text"
                        | "tspan"
                        | "textPath"
                        | "image"
                        | "use"
                        | "defs"
                        | "symbol"
                        | "marker"
                        | "clipPath"
                        | "mask"
                        | "linearGradient"
                        | "radialGradient"
                        | "stop"
                        | "pattern"
                        | "filter"
                        | "feBlend"
                        | "feColorMatrix"
                        | "feComponentTransfer"
                        | "feComposite"
                        | "feConvolveMatrix"
                        | "feDiffuseLighting"
                        | "feDisplacementMap"
                        | "feDistantLight"
                        | "feDropShadow"
                        | "feFlood"
                        | "feFuncA"
                        | "feFuncB"
                        | "feFuncG"
                        | "feFuncR"
                        | "feGaussianBlur"
                        | "feImage"
                        | "feMerge"
                        | "feMergeNode"
                        | "feMorphology"
                        | "feOffset"
                        | "fePointLight"
                        | "feSpecularLighting"
                        | "feSpotLight"
                        | "feTile"
                        | "feTurbulence"
                        | "style"
                        | "link"
                        | "metadata"
                        | "title"
                        | "desc"
                );
            let unverified =
                (!known_svg && !known_metadata) || n.parent.is_some_and(|p| unverified_context[p]);
            unverified_context.push(unverified);
            if unverified && !issues.contains(&PreviewIssue::ForeignRenderingUnverified) {
                issues.push(PreviewIssue::ForeignRenderingUnverified);
            }

            let metadata_only = known_metadata
                || n.parent.is_some_and(|p| metadata_context[p])
                || (standard && matches!(n.name.as_str(), "metadata" | "title" | "desc"));
            metadata_context.push(metadata_only);
            if metadata_only {
                issues.clear();
            }
            let preview = if metadata_only {
                PreviewCapability::NotApplicable
            } else if !issues.is_empty() {
                PreviewCapability::Limited
            } else if ancestor_nonpainted || own_nonpainted {
                PreviewCapability::NotApplicable
            } else {
                PreviewCapability::NoKnownLimitation
            };
            let locator = SnapshotLocator {
                node: index,
                namespace: n.namespace.clone(),
                name: n.name.clone(),
                range: n.range.clone(),
                line: lines.partition_point(|x| *x <= n.range.start),
                xml_id: get("id").map(str::to_owned),
                object: o.map(|o| o.id),
            };
            let mut search = format!(
                "{} {} {} {:?}",
                n.name,
                n.namespace.as_deref().unwrap_or(""),
                get("id").unwrap_or(""),
                locator.object
            )
            .to_lowercase();
            for issue in &issues {
                search.push_str(&issue.detail().to_lowercase())
            }
            let object_affine = o.is_some_and(|o| {
                self.blocking_for(o, EditAction::ObjectAffine).is_none() && o.path.is_some()
            });
            let partial_geometry = o.is_some_and(|o| {
                self.blocking_for(o, EditAction::PartialGeometry).is_none() && o.path.is_some()
            });
            let node_transform_notice = o.and_then(|o| o.path.as_ref()).and_then(|p| {
                let mut arcs = false;
                let mut quadratics = false;
                for segment in p.subpaths.iter().flat_map(|sub| &sub.segments) {
                    arcs |= matches!(segment.kind, SegmentKind::Arc { .. });
                    quadratics |= matches!(segment.kind, SegmentKind::Quadratic { .. });
                }
                match (arcs, quadratics) {
                    (true, true) => Some("Edit independent line/cubic nodes and actual cubic handles directly. Native SVG arcs and quadratics stay exact, with their endpoints fixed during node transforms. No curve conversion is needed. Arc approximation is optional and shape-changing."),
                    (true, false) => Some("Edit line/cubic nodes and actual cubic handles directly; native SVG arcs stay exact, with their endpoints fixed during node transforms. No arc conversion is needed. Optional arc-to-cubic approximation changes shape."),
                    (false, true) => Some("Edit independent line/cubic nodes and actual cubic handles directly; native quadratics stay exact, with their endpoints fixed during node transforms. No quadratic conversion is needed."),
                    _ => None,
                }
            });
            if let Some(notice) = node_transform_notice {
                search.push_str(&notice.to_lowercase());
            }
            rows.push(CompatibilityRow {
                locator,
                retention: if o.is_some_and(|o| o.path.is_some()) {
                    Retention::BoundPath
                } else {
                    Retention::PreservedOpaque
                },
                object_affine,
                partial_geometry,
                node_transform_notice,
                local_guards,
                preview,
                preview_issues: issues,
                search,
            });
        }
        let object_rows = rows
            .iter()
            .enumerate()
            .filter_map(|(i, r)| r.locator.object.map(|id| (id, i)))
            .collect();
        let guard_search = self
            .guards
            .facts
            .iter()
            .map(|f| format!("{:?} {}", f.code, f.detail).to_lowercase())
            .collect();
        let mut report = CompatibilityReport {
            guard_search,
            token,
            profile,
            rows,
            object_rows,
            guards: self.guards.facts.clone(),
            global_guards: self.guards.global.clone(),
            document_preview: Vec::new(),
            counts: Default::default(),
        };
        for id in &self.guards.global {
            if self.guards.facts[id.0].code == GuardCode::ExternalStylesheet {
                report
                    .document_preview
                    .push(PreviewIssue::ExternalStyleUnverified);
                break;
            }
        }
        report.recount();
        report
    }
}
