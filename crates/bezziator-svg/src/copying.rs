// SPDX-License-Identifier: GPL-3.0-or-later
//! One sibling path copy in its existing inheritance context.
use super::*;
use bezziator_core::extrusion::{ExtrusionCopy, ExtrusionKind, extrude_selection};
use bezziator_core::topology::{PathCopy, duplicate_parts};
impl SvgDocument {
    pub fn duplicate_selected_path(
        &self,
        id: ObjectId,
        selected: &BTreeSet<Ref>,
    ) -> Result<(Self, PathCopy)> {
        self.check_editable(id, true)?;
        let source = self.object(id)?;
        let original = source
            .path
            .as_ref()
            .ok_or_else(|| Error("opaque copy source".into()))?;
        let copy = duplicate_parts(id, original, selected, &mut self.allocator.clone())?;
        let candidate =
            self.insert_constructed_copy(id, &copy, selected.contains(&Ref::Object(id)))?;
        Ok((candidate, copy))
    }
    pub fn extrude_selected_path(
        &self,
        id: ObjectId,
        selected: &BTreeSet<Ref>,
        kind: ExtrusionKind,
    ) -> Result<(Self, ExtrusionCopy)> {
        self.check_editable(id, true)?;
        let source = self.object(id)?;
        let original = source
            .path
            .as_ref()
            .ok_or_else(|| Error("opaque construction source".into()))?;
        let extrusion =
            extrude_selection(id, original, selected, kind, &mut self.allocator.clone())?;
        let candidate = self.insert_constructed_copy(id, &extrusion.copy, false)?;
        Ok((candidate, extrusion))
    }
    pub(super) fn constructed_copy_source(
        &self,
        id: ObjectId,
        copy: &PathCopy,
        preserve_d: bool,
    ) -> Result<String> {
        self.check_editable(id, true)?;
        let source = self.object(id)?;
        source.local_to_document.inverse()?;
        let node = &self.nodes[source.node];
        if node.attributes.iter().any(|a| {
            a.name == "id" && a.namespace.as_deref() == Some("http://www.w3.org/XML/1998/namespace")
        }) || self.nodes.iter().enumerate().any(|(i, n)| {
            i != source.node
                && n.range.start > node.range.start
                && n.range.end <= node.range.end
                && (n.namespace.as_deref() == Some(SVG_NS) && n.name == "path"
                    || n.attributes.iter().any(|a| a.name == "id"))
        }) {
            return Err(Error(
                "Duplicate cannot yet copy identity-bearing child payloads; source is unchanged"
                    .into(),
            ));
        }
        let ops = path::from_geometry(&copy.path)?;
        let d = if preserve_d {
            source.d.clone()
        } else {
            ops.iter()
                .map(path::canonical)
                .collect::<Vec<_>>()
                .join(" ")
        };
        let host =
            nodetypes::project(&copy.path).filter(|codes| nodetypes::layout(codes, &ops).is_ok());
        let extras = metadata::copied_extras(source.metadata.as_ref(), &copy.path, &copy.origins);
        if source.metadata.is_some() && extras.is_none() {
            return Err(Error("cannot map copied private extras".into()));
        }
        let state = metadata::write(
            copy.object,
            &copy.path,
            &d,
            extras.as_ref(),
            host.as_deref(),
        )?;
        let xml_id = self.fresh_xml_id(&format!("bezziator-copy-{:032x}", copy.object.0))?;
        let mut patches = vec![(
            source
                .d_range
                .clone()
                .ok_or_else(|| Error("missing copy d".into()))?,
            xml_escape(&d),
        )];
        let mut insertion = String::new();
        if let Some(a) = node
            .attributes
            .iter()
            .find(|a| a.namespace.is_none() && a.name == "id")
        {
            patches.push((a.value_range.clone(), xml_escape(&xml_id)));
        } else {
            insertion.push_str(&format!(" id=\"{xml_id}\""));
        }
        if let Some(codes) = &host {
            if let Some(r) = &source.host_range {
                patches.push((r.clone(), xml_escape(codes)));
            } else {
                let p = &source.host_prefix;
                if p.is_empty() {
                    return Err(Error("no safe copied host prefix".into()));
                }
                insertion.push_str(&format!(
                    " xmlns:{p}=\"{SODIPODI_NS}\" {p}:nodetypes=\"{codes}\""
                ));
            }
        } else if source.host_range.is_some() {
            let a = node
                .attributes
                .iter()
                .find(|a| a.namespace.as_deref() == Some(SODIPODI_NS) && a.name == "nodetypes")
                .unwrap();
            patches.push((a.range.clone(), String::new()));
        }
        if let Some(r) = &source.metadata_range {
            patches.push((r.clone(), xml_escape(&state)));
        } else {
            let p = &source.metadata_prefix;
            if p.is_empty() {
                return Err(Error("no safe copied state prefix".into()));
            }
            insertion.push_str(&format!(
                " xmlns:{p}=\"{}\" {p}:edit-state=\"{}\"",
                metadata::NS,
                xml_escape(&state)
            ));
        }
        if !insertion.is_empty() {
            patches.push((source.insert_transform..source.insert_transform, insertion));
        }
        patches.sort_by_key(|p| p.0.start);
        let mut clone = String::new();
        let mut cursor = node.range.start;
        for (range, value) in patches {
            if range.start < cursor || range.end > node.range.end {
                return Err(Error("invalid copied source patch".into()));
            }
            clone.push_str(&self.source[cursor..range.start]);
            clone.push_str(&value);
            cursor = range.end;
        }
        clone.push_str(&self.source[cursor..node.range.end]);
        Ok(clone)
    }
    pub(super) fn insert_constructed_copy(
        &self,
        id: ObjectId,
        copy: &PathCopy,
        preserve_d: bool,
    ) -> Result<Self> {
        let clone = self.constructed_copy_source(id, copy, preserve_d)?;
        let source = self.object(id)?;
        let node = &self.nodes[source.node];
        let index = self.objects.iter().position(|o| o.id == id).unwrap();
        let mut order = (0..self.objects.len()).map(Some).collect::<Vec<_>>();
        order.insert(index + 1, None);
        let candidate = self.patch_ordered(
            vec![(node.range.end..node.range.end, format!("\n{clone}"))],
            Some(&order),
        )?;
        let added = candidate.object(copy.object)?;
        if !added.has_authoritative_state()
            || added.path.as_ref() != Some(&copy.path)
            || added.local_to_document != source.local_to_document
        {
            return Err(Error("copied geometry/source disagreement".into()));
        }
        for old in &self.objects {
            let actual = candidate.object(old.id)?;
            if actual.path != old.path || actual.local_to_document != old.local_to_document {
                return Err(Error("copy changed retained geometry identities".into()));
            }
        }
        Ok(candidate)
    }
}
