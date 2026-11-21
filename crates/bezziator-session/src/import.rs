// SPDX-License-Identifier: GPL-3.0-or-later
//! Import is one source/geometry transaction, preserving the document binding and prior history.
use super::*;
impl Session {
    pub fn import_svg(&mut self, incoming: &SvgDocument) -> Result<usize> {
        if self.operation.is_some() {
            return Err(Error(
                "Finish or cancel the active operation before importing".into(),
            ));
        }
        let placement = self.current.document.import_placement(incoming)?;
        let imported = self.current.document.import_svg(incoming, placement)?;
        let count = imported.objects.len();
        let mut selection = self.current.selection.clone();
        selection.selected = imported.objects.iter().copied().map(Ref::Object).collect();
        selection.active = imported.objects.first().copied().map(Ref::Object);
        if self.current.edit_mode {
            selection
                .edit_scope
                .extend(imported.objects.iter().copied());
        }
        let focus_adoption = selection.selected.clone();
        self.operation = Some(Operation {
            reference_transform: false,
            captured: self.current.clone(),
            seed: self.current.document.clone(),
            selection,
            preview: Arc::new(imported.document),
            validation_error: None,
            drawing: None,
            reshape: None,
            refinement: None,
            snap: None,
            construction_move: false,
            reversed_handles: BTreeSet::new(),
            relocated_refs: BTreeMap::new(),
            focus_adoption: Some(focus_adoption),
            visibility_copies: BTreeMap::new(),
        });
        self.confirm()?;
        Ok(count)
    }
}
