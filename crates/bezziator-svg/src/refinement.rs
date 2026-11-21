// SPDX-License-Identifier: GPL-3.0-or-later
//! Explicit exact subdivision and sampled refit, preserving untouched source spans.
use super::*;
use bezziator_core::refinement::{self, Simplified, SimplifyBudget, SubdivisionSlots};
impl SvgDocument {
    pub fn subdivide_path(
        &self,
        id: ObjectId,
        targets: &BTreeSet<SegmentId>,
        count: usize,
        slots: &SubdivisionSlots,
    ) -> Result<Self> {
        self.check_editable(id, true)?;
        let o = self.object(id)?;
        o.local_to_document.inverse()?;
        let path = o
            .path
            .as_ref()
            .ok_or_else(|| Error("Opaque subdivision path".into()))?;
        let desired = refinement::subdivide(path, targets, count, slots)?;
        self.replace_geometry_inner(id, &desired, true, None, Some(TopologyPatch::Editing))
    }
    pub fn simplify_path(
        &self,
        id: ObjectId,
        targets: &BTreeSet<SubpathId>,
        tolerance: f64,
        budget: &mut SimplifyBudget,
    ) -> Result<(Self, Simplified)> {
        self.check_editable(id, true)?;
        let o = self.object(id)?;
        let path = o
            .path
            .as_ref()
            .ok_or_else(|| Error("Opaque simplification path".into()))?;
        let mut protected = BTreeSet::new();
        // Only opaque payloads pin landmarks, not ordinary author IDs and handle modes.
        for sub in o
            .metadata
            .iter()
            .flat_map(|old| old["subpaths"].as_array().into_iter().flatten())
        {
            for id in sub["anchors"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|a| unknown(a, &["id", "in", "out", "symmetrical"]))
                .filter_map(identity)
            {
                protected.insert(AnchorId(id));
            }
            for edge in sub["segments"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|e| unknown(e, &["id"]))
                .filter_map(|e| identity(e).and_then(|id| path.segment(SegmentId(id))))
            {
                protected.extend([edge.start, edge.end]);
            }
        }

        let result = refinement::simplify(
            id,
            path,
            targets,
            &protected,
            o.local_to_document,
            tolerance,
            budget,
        )?;
        if result.removed == 0 {
            return Ok((self.clone(), result));
        }
        let candidate = self.replace_geometry_inner(
            id,
            &result.path,
            true,
            None,
            Some(TopologyPatch::Editing),
        )?;
        Ok((candidate, result))
    }
}
fn unknown(v: &serde_json::Value, known: &[&str]) -> bool {
    v.as_object()
        .is_some_and(|m| m.keys().any(|k| !known.contains(&k.as_str())))
}
fn identity(v: &serde_json::Value) -> Option<u128> {
    u128::from_str_radix(v["id"].as_str()?, 16).ok()
}
