// SPDX-License-Identifier: GPL-3.0-or-later
//! Typed preservation guards. Messages are presentation, never authorization input.
use crate::*;
use std::collections::{BTreeMap, BTreeSet};
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FindingId(pub usize);
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GuardCode {
    DuplicateXmlId,
    UnresolvedDocumentFeature,
    ExternalStylesheet,
    LpeStateUnresolved,
    RootCoordinates,
    AncestorTransform,
    NestedViewport,
    UnsupportedAncestor,
    FillRule,
    MalformedInlineStyle,
    InlineProperty,
    Display,
    Visibility,
    ObjectTransform,
    Hidden,
    Locked,
    RawDecodedPath,
    OpaquePath,
    HostLayout,
    PrivateState,
    ForeignNodeMode,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum GuardScope {
    DocumentGeometry,
    ObjectGeometry,
    PartialGeometry,
    ForeignModeRecovery,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct GuardOrigin {
    pub start: usize,
    pub end: usize,
    pub attribute: Option<String>,
}
impl GuardOrigin {
    pub(crate) fn node(n: Node<'_, '_>, attribute: Option<&str>) -> Self {
        let r = n.range();
        Self {
            start: r.start,
            end: r.end,
            attribute: attribute.map(str::to_owned),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuardFact {
    pub code: GuardCode,
    pub scope: GuardScope,
    pub detail: String,
    pub origins: BTreeSet<GuardOrigin>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditAction {
    ObjectAffine,
    PartialGeometry,
    ForeignModeRecovery,
    HostAdoption,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct GuardPool {
    pub facts: Vec<GuardFact>,
    pub global: Vec<FindingId>,
    keys: BTreeMap<(GuardCode, GuardScope, String, Option<GuardOrigin>), FindingId>,
}
impl GuardPool {
    pub fn add(
        &mut self,
        code: GuardCode,
        scope: GuardScope,
        detail: String,
        origin: GuardOrigin,
    ) -> FindingId {
        let key = (
            code,
            scope,
            detail.clone(),
            if scope == GuardScope::DocumentGeometry {
                None
            } else {
                Some(origin.clone())
            },
        );
        if let Some(id) = self.keys.get(&key).copied() {
            self.facts[id.0].origins.insert(origin);
            return id;
        }
        let id = FindingId(self.facts.len());
        self.facts.push(GuardFact {
            code,
            scope,
            detail,
            origins: BTreeSet::from([origin]),
        });
        self.keys.insert(key, id);
        if scope == GuardScope::DocumentGeometry {
            self.global.push(id)
        }
        id
    }
    pub fn sort_global(&mut self) {
        self.global
            .sort_by(|a, b| self.facts[a.0].detail.cmp(&self.facts[b.0].detail))
    }
}
impl SvgDocument {
    pub fn guard_facts(&self) -> &[GuardFact] {
        &self.guards.facts
    }
    pub fn global_guard_ids(&self) -> &[FindingId] {
        &self.guards.global
    }
    pub fn first_blocking(&self, id: ObjectId, action: EditAction) -> Result<Option<&GuardFact>> {
        Ok(self.blocking_for(self.object(id)?, action))
    }
    pub(crate) fn blocking_for(&self, o: &BoundPath, action: EditAction) -> Option<&GuardFact> {
        let all = || {
            self.guards
                .global
                .iter()
                .chain(o.guard_ids.iter())
                .map(|i| &self.guards.facts[i.0])
        };
        if let Some(f) = all().find(|f| {
            matches!(
                f.scope,
                GuardScope::DocumentGeometry | GuardScope::ObjectGeometry
            )
        }) {
            return Some(f);
        }
        all().find(|f| match f.scope {
            GuardScope::PartialGeometry => {
                action != EditAction::ObjectAffine
                    && !(action == EditAction::HostAdoption && f.code == GuardCode::PrivateState)
            }
            GuardScope::ForeignModeRecovery => action == EditAction::PartialGeometry,
            _ => false,
        })
    }

    pub fn check_action(&self, id: ObjectId, action: EditAction) -> Result<()> {
        if let Some(f) = self.first_blocking(id, action)? {
            return Err(Error(format!("object {} blocked: {}", id.0, f.detail)));
        }
        if self.object(id)?.path.is_none() {
            return Err(Error("opaque path is not editable".into()));
        }
        Ok(())
    }
    pub(crate) fn check_append(&self) -> Result<()> {
        if let Some(id) = self.guards.global.first() {
            return Err(Error(format!(
                "new path blocked: {}",
                self.guards.facts[id.0].detail
            )));
        }
        Ok(())
    }
}
