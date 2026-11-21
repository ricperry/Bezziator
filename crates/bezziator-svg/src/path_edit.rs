// SPDX-License-Identifier: GPL-3.0-or-later
//! Narrow topology commands, retained span lineage and conservative path removal.
use super::*;
use bezziator_core::path_edit::{PathEdit, PathEditResult};
fn decoded_fragment(value: &str) -> Result<String> {
    let mut out = Vec::new();
    let mut bytes = value.as_bytes().iter().copied();
    while let Some(c) = bytes.next() {
        if c == b'%' {
            let hi = bytes.next().and_then(|c| (c as char).to_digit(16));
            let lo = bytes.next().and_then(|c| (c as char).to_digit(16));
            let (Some(hi), Some(lo)) = (hi, lo) else {
                return Err(Error(
                    "Unresolved percent-escaped reference blocks removal".into(),
                ));
            };
            out.push((hi * 16 + lo) as u8);
        } else {
            out.push(c)
        }
    }
    String::from_utf8(out).map_err(|_| Error("Unresolved reference encoding blocks removal".into()))
}
pub(super) struct RemovalPatch {
    pub patches: Vec<(std::ops::Range<usize>, String)>,
    pub order: Vec<Option<usize>>,
}
impl SvgDocument {
    /// Computes its own checked topology; this is not a generic authoring permission.
    pub fn edit_path_topology(
        &self,
        id: ObjectId,
        selection: &BTreeSet<Ref>,
        active: Option<Ref>,
        action: PathEdit,
        tolerance: f64,
    ) -> Result<(Self, PathEditResult)> {
        self.check_editable(id, true)?;
        let o = self.object(id)?;
        let original = o
            .path
            .as_ref()
            .ok_or_else(|| Error("opaque topology target".into()))?;
        o.local_to_document.inverse()?;
        let mut ids = self.allocator.clone();
        let mut result = bezziator_core::path_edit::edit_path(
            id,
            original,
            selection,
            active,
            action,
            o.local_to_document,
            tolerance,
            &mut ids,
        )?;
        // A seam weld must not discard distinct opaque endpoint data. Keep both IDs
        // and add an explicit zero-length seam instead when extras differ.
        if action == PathEdit::Close {
            for old in &original.subpaths {
                let Some(new) = result.path.subpaths.iter_mut().find(|s| s.id == old.id) else {
                    continue;
                };
                if old.closed || !new.closed || new.anchors.len() + 1 != old.anchors.len() {
                    continue;
                }
                if let Some(state) = &o.metadata {
                    let sub = state
                        .get("subpaths")
                        .and_then(|v| v.as_array())
                        .and_then(|a| {
                            a.iter().find(|s| {
                                s.get("id").and_then(|v| v.as_str())
                                    == Some(format!("{:032x}", old.id.0).as_str())
                            })
                        });
                    let values = sub
                        .and_then(|s| s.get("anchors"))
                        .and_then(|v| v.as_array());
                    let extra = |a: AnchorId| {
                        let mut v = values
                            .and_then(|v| {
                                v.iter().find(|v| {
                                    v.get("id").and_then(|v| v.as_str())
                                        == Some(format!("{:032x}", a.0).as_str())
                                })
                            })
                            .cloned()
                            .unwrap_or_default();
                        if let Some(m) = v.as_object_mut() {
                            for k in ["id", "in", "out", "symmetrical"] {
                                m.remove(k);
                            }
                        }
                        v
                    };
                    if extra(old.anchors[0].id) != extra(old.anchors.last().unwrap().id) {
                        let mut end = old.anchors.last().unwrap().clone();
                        end.symmetrical = false;
                        if end.incoming == HandleMode::Automatic {
                            end.incoming = HandleMode::Aligned
                        }
                        if end.outgoing == HandleMode::Automatic {
                            end.outgoing = HandleMode::Aligned
                        }
                        new.anchors[0].incoming = old.anchors[0].incoming;
                        if new.anchors[0].incoming == HandleMode::Automatic {
                            new.anchors[0].incoming = HandleMode::Aligned;
                        }
                        new.segments.last_mut().unwrap().end = end.id;
                        new.segments.push(Segment {
                            id: SegmentId(ids.allocate()?),
                            start: end.id,
                            end: new.anchors[0].id,
                            kind: SegmentKind::Line,
                        });
                        new.anchors.push(end);
                    }
                }
            }
        }
        if result.path == *original {
            return Ok((self.clone(), result));
        }
        if result.path.subpaths.is_empty() {
            return Ok((self.remove_paths(&BTreeSet::from([id]))?, result));
        }
        let mut prepared = self.clone();
        if let Some(old) = &o.metadata {
            let remapped = metadata::copied_extras(Some(old), &result.path, &result.origins)
                .ok_or_else(|| Error("cannot preserve retained topology metadata extras".into()))?;
            prepared
                .objects
                .iter_mut()
                .find(|o| o.id == id)
                .unwrap()
                .metadata = Some(remapped);
        }
        let candidate = prepared.replace_geometry_inner(
            id,
            &result.path,
            true,
            None,
            Some(TopologyPatch::Editing),
        )?;
        Ok((candidate, result))
    }
    /// Remove complete path elements only after checking preserved incoming references.
    pub fn remove_paths(&self, ids: &BTreeSet<ObjectId>) -> Result<Self> {
        if ids.is_empty() {
            return Ok(self.clone());
        }
        let RemovalPatch { patches, order } = self.removal_patch(ids)?;
        let candidate = self.patch_ordered(patches, Some(&order))?;
        for old in self.objects.iter().filter(|o| !ids.contains(&o.id)) {
            let new = candidate.object(old.id)?;
            if new.path != old.path || new.local_to_document != old.local_to_document {
                return Err(Error(
                    "path removal changed retained identities or geometry".into(),
                ));
            }
        }
        Ok(candidate)
    }
    pub(super) fn removal_patch(&self, ids: &BTreeSet<ObjectId>) -> Result<RemovalPatch> {
        let mut selected_nodes = BTreeSet::new();
        for id in ids {
            self.check_editable(*id, false)?;
            selected_nodes.insert(self.object(*id)?.node);
        }
        let mut removed = vec![false; self.nodes.len()];
        let mut ranges = vec![];
        for (i, node) in self.nodes.iter().enumerate() {
            let parent_removed = node.parent.is_some_and(|p| removed[p]);
            removed[i] = parent_removed || selected_nodes.contains(&i);
            if !parent_removed && selected_nodes.contains(&i) {
                ranges.push(node.range.clone());
            }
        }
        let names = self
            .nodes
            .iter()
            .enumerate()
            .filter(|(i, _)| removed[*i])
            .flat_map(|(_, n)| &n.attributes)
            .filter(|a| {
                a.name == "id"
                    && (a.namespace.is_none()
                        || a.namespace.as_deref() == Some("http://www.w3.org/XML/1998/namespace"))
            })
            .map(|a| a.value.as_str())
            .collect::<BTreeSet<_>>();
        for (_, node) in self.nodes.iter().enumerate().filter(|(i, _)| !removed[*i]) {
            for attr in &node.attributes {
                let href = attr.name == "href"
                    && (attr.namespace.is_none()
                        || attr.namespace.as_deref() == Some("http://www.w3.org/1999/xlink"));
                if !names.is_empty()
                    && attr.value.contains('\\')
                    && (href
                        || attr.name == "style"
                        || attr.value.to_ascii_lowercase().contains("url("))
                {
                    return Err(Error(
                        "Unresolved escaped resource reference blocks path removal".into(),
                    ));
                }
                let aria = attr.namespace.is_none()
                    && matches!(
                        attr.name.as_str(),
                        "aria-labelledby"
                            | "aria-describedby"
                            | "aria-controls"
                            | "aria-owns"
                            | "aria-flowto"
                            | "aria-activedescendant"
                            | "aria-details"
                            | "aria-errormessage"
                    );
                if aria && attr.value.split_whitespace().any(|v| names.contains(v)) {
                    return Err(Error(
                        "Preserved accessibility reference blocks path removal".into(),
                    ));
                }
                let value = if href && attr.value.contains('%') {
                    decoded_fragment(&attr.value)?
                } else {
                    attr.value.clone()
                };
                // Conservatively recognize decoded fragment tokens even in unknown URI attributes.
                for fragment in value.split('#').skip(1) {
                    let end = fragment
                        .char_indices()
                        .find(|(_, c)| {
                            c.is_whitespace() || matches!(c, '\'' | '"' | ')' | '(' | ';' | ',')
                        })
                        .map(|(i, _)| i)
                        .unwrap_or(fragment.len());
                    let token = &fragment[..end];
                    let decoded = if token.contains('%') {
                        decoded_fragment(token)?
                    } else {
                        token.to_owned()
                    };
                    let name = decoded.as_str();
                    if names.contains(name) {
                        return Err(Error(format!(
                            "Cannot delete path: preserved {} attribute references #{name}",
                            attr.name
                        )));
                    }
                }
            }
        }
        let order = self
            .objects
            .iter()
            .enumerate()
            .filter(|(_, o)| !removed[o.node])
            .map(|(i, _)| Some(i))
            .collect::<Vec<_>>();
        Ok(RemovalPatch {
            patches: ranges.into_iter().map(|r| (r, String::new())).collect(),
            order,
        })
    }
}
