// SPDX-License-Identifier: GPL-3.0-or-later
//! Explicit retirement of stale private authority; original raw values stay inert and exact.
use crate::*;
use std::collections::BTreeMap;
pub const MAX_ARCHIVES_PER_PATH: usize = 16;
pub const MAX_ARCHIVE_BYTES_PER_PATH: usize = 4 * 1024 * 1024;
pub const MAX_ARCHIVE_BYTES_PER_DOCUMENT: usize = 8 * 1024 * 1024;
const ARCHIVE_PREFIX: &str = "retired-edit-state-";
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrivateStateStatus {
    Absent,
    Authoritative,
    Stale {
        geometry: bool,
        host: bool,
        legacy_projection: bool,
    },
    Invalid {
        reason: String,
    },
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostAdoption {
    pub object: ObjectId,
    pub archive: String,
    pub retired_raw_bytes: usize,
    pub retained_archives: usize,
    pub remaining_foreign: usize,
    pub authored: bool,
}
fn compatible(path: &Path, d: &str, host: Option<&str>) -> Result<()> {
    let (_, ops) = parse_commands(d)?;
    let projected = nodetypes::project(path)
        .ok_or_else(|| Error("adoption requires a proven current M/L/C/Z layout".into()))?;
    let layout = nodetypes::layout(host.unwrap_or(&projected), &ops)?;
    if path
        .subpaths
        .iter()
        .map(|s| s.anchors.len())
        .collect::<Vec<_>>()
        != layout.counts
    {
        return Err(Error(
            "current seam/cardinality binding is not proven for adoption".into(),
        ));
    }
    Ok(())
}
pub(crate) fn classify(
    raw: Option<&str>,
    d: &str,
    host: Option<&str>,
    path: Option<&Path>,
    authoritative: bool,
    reason: Option<&str>,
) -> PrivateStateStatus {
    if authoritative {
        return PrivateStateStatus::Authoritative;
    }
    let Some(raw) = raw else {
        return PrivateStateStatus::Absent;
    };
    let classify = || -> Result<PrivateStateStatus> {
        let value = metadata::parse(raw)?;
        let path = path.ok_or_else(|| Error("opaque current geometry".into()))?;
        metadata::validate_schema(&value, path)?;
        compatible(path, d, host)?;
        let geometry = value["d_sha256"].as_str() != Some(metadata::fingerprint(d).as_str());
        let host_changed = value
            .get("nodetypes_sha256")
            .is_some_and(|v| v.as_str() != Some(metadata::host_fingerprint(host).as_str()));
        let legacy_projection = value.get("nodetypes_sha256").is_none()
            && host.is_some()
            && metadata::stored_mode_projection(&value, path)?.as_deref() != host;
        if geometry || host_changed || legacy_projection {
            Ok(PrivateStateStatus::Stale {
                geometry,
                host: host_changed,
                legacy_projection,
            })
        } else {
            Err(Error(
                reason
                    .unwrap_or("private state is invalid without a recognized fingerprint mismatch")
                    .into(),
            ))
        }
    };
    classify().unwrap_or_else(|e| PrivateStateStatus::Invalid {
        reason: e.to_string(),
    })
}
fn archives(node: &SourceNode) -> Result<Vec<&SourceAttribute>> {
    let mut result = Vec::new();
    for a in &node.attributes {
        if a.namespace.as_deref() == Some(metadata::NS) && a.name.starts_with(ARCHIVE_PREFIX) {
            let suffix = &a.name[ARCHIVE_PREFIX.len()..];
            let n = suffix
                .parse::<usize>()
                .map_err(|_| Error("unsupported private archive suffix".into()))?;
            if n >= MAX_ARCHIVES_PER_PATH || suffix != n.to_string() {
                return Err(Error("unsupported private archive suffix".into()));
            }
            result.push(a);
        }
    }
    Ok(result)
}
fn renamed_attribute(raw: &str, local: &str) -> Result<String> {
    let end = raw
        .find(|c: char| c.is_ascii_whitespace() || c == '=')
        .ok_or_else(|| Error("attribute QName token missing".into()))?;
    let qname = &raw[..end];
    let (prefix, name) = qname
        .rsplit_once(':')
        .ok_or_else(|| Error("private attribute must have a namespace prefix".into()))?;
    if name != "edit-state" {
        return Err(Error("unexpected private attribute token".into()));
    }
    Ok(format!("{prefix}:{local}{}", &raw[end..]))
}
impl SvgDocument {
    /// Retire recognized stale state for selected whole paths; all source patches publish together.
    pub fn adopt_host_state(
        &self,
        targets: &BTreeSet<ObjectId>,
    ) -> Result<(Self, Vec<HostAdoption>)> {
        let objects = self
            .objects
            .iter()
            .map(|o| (o.id, o))
            .collect::<BTreeMap<_, _>>();
        let mut total = 0usize;
        for n in &self.nodes {
            for a in archives(n)? {
                total = total
                    .checked_add(a.value_range.len())
                    .ok_or_else(|| Error("archive byte overflow".into()))?;
            }
        }
        if total > MAX_ARCHIVE_BYTES_PER_DOCUMENT {
            return Err(Error(
                "document private archive byte budget exceeded".into(),
            ));
        }
        let mut patches = Vec::new();
        let mut outcomes = Vec::new();
        let mut expected = BTreeMap::new();
        for id in targets {
            self.check_editable(*id, false)?;
            let o = objects
                .get(id)
                .ok_or_else(|| Error("unknown adoption target".into()))?;
            self.check_action(*id, EditAction::HostAdoption)?;
            match &o.private_state {
                PrivateStateStatus::Absent | PrivateStateStatus::Authoritative => continue,
                PrivateStateStatus::Invalid { reason } => {
                    return Err(Error(format!(
                        "cannot adopt malformed/unsupported private state: {reason}"
                    )));
                }
                PrivateStateStatus::Stale { .. } => (),
            }
            let node = &self.nodes[o.node];
            let attr = node
                .attributes
                .iter()
                .find(|a| a.namespace.as_deref() == Some(metadata::NS) && a.name == "edit-state")
                .ok_or_else(|| Error("missing stale private attribute".into()))?;
            let existing = archives(node)?;
            if existing.len() >= MAX_ARCHIVES_PER_PATH {
                return Err(Error("path private archive count exhausted".into()));
            }
            let bytes = existing.iter().try_fold(attr.value_range.len(), |n, a| {
                n.checked_add(a.value_range.len())
                    .ok_or_else(|| Error("archive byte overflow".into()))
            })?;
            if bytes > MAX_ARCHIVE_BYTES_PER_PATH {
                return Err(Error("path private archive byte budget exceeded".into()));
            }
            total = total
                .checked_add(attr.value_range.len())
                .ok_or_else(|| Error("archive byte overflow".into()))?;
            if total > MAX_ARCHIVE_BYTES_PER_DOCUMENT {
                return Err(Error(
                    "document private archive byte budget exceeded".into(),
                ));
            }
            let local = (0..MAX_ARCHIVES_PER_PATH)
                .map(|n| format!("{ARCHIVE_PREFIX}{n}"))
                .find(|name| {
                    !node
                        .attributes
                        .iter()
                        .any(|a| a.namespace.as_deref() == Some(metadata::NS) && a.name == *name)
                })
                .ok_or_else(|| Error("private archive name exhausted".into()))?;
            let raw = &self.source[attr.range.clone()];
            let renamed = renamed_attribute(raw, &local)?;
            expected.insert(
                *id,
                (
                    local.clone(),
                    renamed.clone(),
                    self.source[attr.value_range.clone()].to_string(),
                ),
            );
            patches.push((attr.range.clone(), renamed));
            let authored = o.nodetypes.foreign.is_empty();
            if authored {
                if node.attributes.len() + 1 > 256 {
                    return Err(Error("post-adoption attribute budget exceeded".into()));
                }
                if o.metadata_prefix.is_empty() {
                    return Err(Error("no safe private prefix for adoption".into()));
                }
                let state = metadata::write(
                    *id,
                    o.path.as_ref().unwrap(),
                    &o.d,
                    None,
                    o.nodetypes.codes.as_deref(),
                )?;
                patches.push((
                    o.insert_transform..o.insert_transform,
                    format!(
                        " xmlns:{}=\"{}\" {}:edit-state=\"{}\"",
                        o.metadata_prefix,
                        metadata::NS,
                        o.metadata_prefix,
                        xml_escape(&state)
                    ),
                ));
            }
            outcomes.push(HostAdoption {
                object: *id,
                archive: local,
                retired_raw_bytes: attr.value_range.len(),
                retained_archives: existing.len() + 1,
                remaining_foreign: o.nodetypes.foreign.len(),
                authored,
            });
        }
        if patches.is_empty() {
            return Ok((self.clone(), outcomes));
        }
        let candidate = self.patch(patches)?;
        if self.nodes.len() != candidate.nodes.len()
            || self.nodes.iter().zip(&candidate.nodes).any(|(a, b)| {
                a.namespace != b.namespace || a.name != b.name || a.parent != b.parent
            })
            || self.objects.len() != candidate.objects.len()
        {
            return Err(Error("adoption changed source hierarchy".into()));
        }
        let actual = candidate
            .objects
            .iter()
            .map(|o| (o.id, o))
            .collect::<BTreeMap<_, _>>();
        for before in &self.objects {
            let after = actual
                .get(&before.id)
                .ok_or_else(|| Error("adoption changed object identity".into()))?;
            if before.path != after.path
                || before.d != after.d
                || before.nodetypes.codes != after.nodetypes.codes
                || before.local_to_document != after.local_to_document
                || before.fill_rule != after.fill_rule
                || before.filled != after.filled
                || before.xml_id != after.xml_id
            {
                return Err(Error(
                    "adoption changed current geometry/style/identity".into(),
                ));
            }
            if let (Some(a), Some(b)) = (&before.d_range, &after.d_range)
                && self.source[a.clone()] != candidate.source[b.clone()]
            {
                return Err(Error("adoption changed raw d".into()));
            }
            if let (Some(a), Some(b)) = (&before.host_range, &after.host_range)
                && self.source[a.clone()] != candidate.source[b.clone()]
            {
                return Err(Error("adoption changed raw host codes".into()));
            }
        }
        for outcome in &outcomes {
            let o = actual[&outcome.object];
            let (name, raw, value) = &expected[&outcome.object];
            let a = candidate.nodes[o.node]
                .attributes
                .iter()
                .find(|a| a.namespace.as_deref() == Some(metadata::NS) && a.name == *name)
                .ok_or_else(|| Error("archive missing after reparse".into()))?;
            if candidate.source[a.range.clone()] != *raw
                || candidate.source[a.value_range.clone()] != *value
                || candidate
                    .first_blocking(o.id, EditAction::ForeignModeRecovery)?
                    .is_some()
                || o.has_authoritative_state() != outcome.authored
                || matches!(
                    o.private_state,
                    PrivateStateStatus::Stale { .. } | PrivateStateStatus::Invalid { .. }
                )
            {
                return Err(Error(
                    "adoption archive/authority postcondition failed".into(),
                ));
            }
        }
        Ok((candidate, outcomes))
    }
}
