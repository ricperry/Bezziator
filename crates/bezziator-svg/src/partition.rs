// SPDX-License-Identifier: GPL-3.0-or-later
//! Split and separate preserve every curve while staging identity transfer atomically.
use super::*;
use bezziator_core::partition::{NodeSplit, Separation};
impl SvgDocument {
    pub fn split_path_nodes(
        &self,
        id: ObjectId,
        targets: &BTreeSet<AnchorId>,
    ) -> Result<(Self, NodeSplit)> {
        self.check_editable(id, true)?;
        let object = self.object(id)?;
        object.local_to_document.inverse()?;
        let path = object
            .path
            .as_ref()
            .ok_or_else(|| Error("Opaque split path".into()))?;
        let result =
            bezziator_core::partition::split_nodes(path, targets, &mut self.allocator.clone())?;
        if result.copies.is_empty() {
            return Ok((self.clone(), result));
        }
        let mut prepared = self.clone();
        if let Some(old) = &object.metadata {
            prepared
                .objects
                .iter_mut()
                .find(|o| o.id == id)
                .unwrap()
                .metadata = Some(
                metadata::copied_extras(Some(old), &result.path, &result.origins)
                    .ok_or_else(|| Error("Cannot map split boundary metadata".into()))?,
            )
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
    pub fn separate_selected_path(
        &self,
        id: ObjectId,
        selected: &BTreeSet<Ref>,
    ) -> Result<(Self, Option<Separation>)> {
        self.check_editable(id, true)?;
        let object = self.object(id)?;
        object.local_to_document.inverse()?;
        let path = object
            .path
            .as_ref()
            .ok_or_else(|| Error("Opaque separation path".into()))?;
        let Some(result) = bezziator_core::partition::separate_parts(
            id,
            path,
            selected,
            &mut self.allocator.clone(),
        )?
        else {
            return Ok((self.clone(), None));
        };
        super::connection::check_reownership_context(self, object, object)?;
        // A preserved incoming reference cannot follow geometry into its new SVG owner.
        let _ = self.removal_patch(&[id].into_iter().collect())?;
        let mut prepared = self.clone();
        if let Some(old) = &object.metadata {
            prepared
                .objects
                .iter_mut()
                .find(|o| o.id == id)
                .unwrap()
                .metadata = Some(
                metadata::copied_extras(Some(old), &result.remaining, &result.remaining_origins)
                    .ok_or_else(|| Error("Cannot map remaining source metadata".into()))?,
            )
        }
        let mut patches = prepared
            .geometry_patch(
                id,
                &result.remaining,
                true,
                None,
                Some(TopologyPatch::Editing),
            )?
            .patches;
        let fragment = self.constructed_copy_source(id, &result.copy, false)?;
        let node = &self.nodes[object.node];
        patches.push((node.range.end..node.range.end, format!("\n{fragment}")));
        let index = self.objects.iter().position(|o| o.id == id).unwrap();
        let mut order = (0..self.objects.len()).map(Some).collect::<Vec<_>>();
        order.insert(index + 1, None);
        // Checked leaf transfer only: remove these identities from the previous source
        // reuse view, without changing parser-wide private authority/collision rules.
        prepared
            .objects
            .iter_mut()
            .find(|o| o.id == id)
            .unwrap()
            .path = Some(result.remaining.clone());
        let candidate = prepared.patch_ordered(patches, Some(&order))?;
        let output = candidate.object(result.copy.object)?;
        if !output.has_authoritative_state()
            || output.path.as_ref() != Some(&result.copy.path)
            || output.local_to_document != object.local_to_document
        {
            return Err(Error(
                "Separated sibling source/geometry disagreement".into(),
            ));
        }
        for old in &self.objects {
            let actual = candidate.object(old.id)?;
            let desired = if old.id == id {
                Some(&result.remaining)
            } else {
                old.path.as_ref()
            };
            if actual.path.as_ref() != desired
                || actual.local_to_document != old.local_to_document
                || (old.id == id && !actual.has_authoritative_state())
            {
                return Err(Error(
                    "Separate changed retained source geometry/identities".into(),
                ));
            }
        }
        Ok((candidate, Some(result)))
    }
}
