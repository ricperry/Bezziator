// SPDX-License-Identifier: GPL-3.0-or-later
//! Offset copies stay siblings; the original source and its private authority are untouched.
use super::*;
use bezziator_core::offset::{OffsetBudget, OffsetResult, OffsetSlots};
impl SvgDocument {
    #[allow(clippy::too_many_arguments)]
    pub fn duplicate_offset_path(
        &self,
        id: ObjectId,
        selected: &BTreeSet<Ref>,
        amount: f64,
        tolerance: f64,
        cleanup: bool,
        slots: &mut OffsetSlots,
        ids: &mut IdAllocator,
        budget: &mut OffsetBudget,
    ) -> Result<(Self, OffsetResult)> {
        self.check_editable(id, true)?;
        let o = self.object(id)?;
        let path = o
            .path
            .as_ref()
            .ok_or_else(|| Error("Opaque offset source".into()))?;
        let result = bezziator_core::offset::offset_selection(
            id,
            path,
            selected,
            o.local_to_document,
            &o.fill_rule,
            amount,
            tolerance,
            cleanup,
            slots,
            ids,
            budget,
        )?;
        let represented = result
            .copy
            .origins
            .values()
            .copied()
            .collect::<BTreeSet<_>>();
        for sub in o
            .metadata
            .iter()
            .flat_map(|v| v["subpaths"].as_array().into_iter().flatten())
        {
            for (key, known) in [
                ("anchors", &["id", "in", "out", "symmetrical"][..]),
                ("segments", &["id"][..]),
            ] {
                for v in sub[key].as_array().into_iter().flatten() {
                    let id = v["id"]
                        .as_str()
                        .and_then(|s| u128::from_str_radix(s, 16).ok())
                        .unwrap();
                    if result.source_ids.contains(&id)
                        && !represented.contains(&id)
                        && v.as_object()
                            .unwrap()
                            .keys()
                            .any(|k| !known.contains(&k.as_str()))
                    {
                        return Err(Error("Offset cleanup/refit would lose copied opaque node/edge metadata; original source is unchanged".into()));
                    }
                }
            }
        }
        let candidate = self.insert_constructed_copy(
            id,
            &result.copy,
            amount == 0. && selected.contains(&Ref::Object(id)),
        )?;
        Ok((candidate, result))
    }
}
