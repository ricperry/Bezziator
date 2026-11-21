// SPDX-License-Identifier: GPL-3.0-or-later
//! Read-only source snippets, deliberately not a standalone export or geometry conversion.
use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathText {
    Element,
    LocalData,
}
impl SvgDocument {
    /// Copies the complete owning source path. Element snippets retain their own attributes
    /// but may depend on parent namespaces/style/transforms/resources. Local d excludes them.
    pub fn path_text(&self, id: ObjectId, kind: PathText) -> Result<String> {
        let o = self.object(id)?;
        Ok(match kind {
            PathText::Element => self.source[self.nodes[o.node].range.clone()].into(),
            PathText::LocalData => o.d.clone(),
        })
    }
}
