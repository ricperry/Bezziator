// SPDX-License-Identifier: GPL-3.0-or-later
use bezziator_core::*;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
pub const NS: &str = "urn:bezziator:document:1";
pub fn fingerprint(d: &str) -> String {
    format!("{:x}", Sha256::digest(d.as_bytes()))
}
pub fn host_fingerprint(host: Option<&str>) -> String {
    let mut h = Sha256::new();
    h.update(b"Bezziator nodetypes v1\0");
    h.update([u8::from(host.is_some())]);
    if let Some(codes) = host {
        h.update(codes.as_bytes());
    }
    format!("{:x}", h.finalize())
}
pub fn check_host(v: &Value, host: Option<&str>) -> Result<()> {
    if let Some(signature) = v.get("nodetypes_sha256")
        && signature.as_str() != Some(host_fingerprint(host).as_str())
    {
        return Err(Error("stale or malformed host nodetype signature".into()));
    }
    Ok(())
}
fn field<'a>(v: &'a Value, key: &str) -> Result<&'a Value> {
    v.get(key)
        .ok_or_else(|| Error(format!("metadata missing {key}")))
}
fn id(v: &Value) -> Result<u128> {
    let s = v
        .as_str()
        .ok_or_else(|| Error("metadata ID must be a string".into()))?;
    if s.len() != 32
        || !s
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(Error("metadata ID must be lowercase32-hex".into()));
    }
    let id = u128::from_str_radix(s, 16).map_err(|_| Error("metadata ID".into()))?;
    if id == 0 {
        return Err(Error("metadata ID must be nonzero".into()));
    }
    Ok(id)
}
fn array<'a>(v: &'a Value, key: &str) -> Result<&'a Vec<Value>> {
    field(v, key)?
        .as_array()
        .ok_or_else(|| Error(format!("metadata {key} must be array")))
}
fn mode(v: &Value) -> Result<HandleMode> {
    Ok(match v.as_str() {
        Some("free") => HandleMode::Free,
        Some("vector") => HandleMode::Vector,
        Some("aligned") => HandleMode::Aligned,
        Some("automatic") => HandleMode::Automatic,
        _ => return Err(Error("metadata handle mode".into())),
    })
}
fn name(m: HandleMode) -> &'static str {
    match m {
        HandleMode::Free => "free",
        HandleMode::Vector => "vector",
        HandleMode::Aligned => "aligned",
        HandleMode::Automatic => "automatic",
    }
}
pub fn ids(v: &Value) -> Result<Vec<u128>> {
    let mut ids = vec![id(field(v, "path_id")?)?];
    for s in array(v, "subpaths")? {
        ids.push(id(field(s, "id")?)?);
        for a in array(s, "anchors")? {
            ids.push(id(field(a, "id")?)?);
        }
        for seg in array(s, "segments")? {
            ids.push(id(field(seg, "id")?)?);
        }
    }
    Ok(ids)
}
/// Validate stored schema/cardinality without granting its IDs/modes any authority.
/// Deliberately does not compare old constraints against current changed geometry.
pub fn validate_schema(v: &Value, path: &Path) -> Result<()> {
    if field(v, "v")?.as_u64() != Some(1) {
        return Err(Error("unsupported metadata version".into()));
    }
    for key in ["d_sha256", "nodetypes_sha256"] {
        if key == "nodetypes_sha256" && v.get(key).is_none() {
            continue;
        }
        let digest = field(v, key)?
            .as_str()
            .ok_or_else(|| Error(format!("metadata {key} must be a digest string")))?;
        if digest.len() != 64
            || !digest
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(Error(format!("metadata {key} must be lowercase64-hex")));
        }
    }
    let identities = ids(v)?;
    if identities.iter().copied().collect::<BTreeSet<_>>().len() != identities.len() {
        return Err(Error("duplicate metadata identities".into()));
    }
    let subs = array(v, "subpaths")?;
    if subs.len() != path.subpaths.len() {
        return Err(Error("metadata subpath cardinality".into()));
    }
    for (sub, value) in path.subpaths.iter().zip(subs) {
        if field(value, "closed")?.as_bool() != Some(sub.closed) {
            return Err(Error("metadata closure mismatch".into()));
        }
        let anchors = array(value, "anchors")?;
        let segments = array(value, "segments")?;
        if anchors.len() != sub.anchors.len() || segments.len() != sub.segments.len() {
            return Err(Error("metadata node cardinality".into()));
        }
        for a in anchors {
            let incoming = mode(field(a, "in")?)?;
            let outgoing = mode(field(a, "out")?)?;
            let symmetrical = field(a, "symmetrical")?
                .as_bool()
                .ok_or_else(|| Error("metadata symmetrical must be boolean".into()))?;
            if symmetrical && (incoming != HandleMode::Aligned || outgoing != HandleMode::Aligned) {
                return Err(Error("symmetrical modes must both be aligned".into()));
            }
        }
    }
    Ok(())
}
/// Legacy projection uses current IDs and coordinates; never installs/reserves stale identities.
pub fn stored_mode_projection(v: &Value, path: &Path) -> Result<Option<String>> {
    let mut copy = path.clone();
    for (s, value) in copy.subpaths.iter_mut().zip(array(v, "subpaths")?) {
        for (a, value) in s.anchors.iter_mut().zip(array(value, "anchors")?) {
            a.incoming = mode(field(value, "in")?)?;
            a.outgoing = mode(field(value, "out")?)?;
            a.symmetrical = field(value, "symmetrical")?
                .as_bool()
                .ok_or_else(|| Error("metadata symmetrical must be boolean".into()))?;
        }
    }
    Ok(crate::nodetypes::project(&copy))
}
pub fn read(v: &Value, d: &str, path: &Path, host: Option<&str>) -> Result<(ObjectId, Path)> {
    validate_schema(v, path)?;
    if field(v, "v")?.as_u64() != Some(1) {
        return Err(Error("unsupported metadata version".into()));
    }
    if field(v, "d_sha256")?.as_str() != Some(fingerprint(d).as_str()) {
        return Err(Error("stale metadata geometry fingerprint".into()));
    }
    check_host(v, host)?;
    let identities = ids(v)?;
    if identities.iter().copied().collect::<BTreeSet<_>>().len() != identities.len() {
        return Err(Error("duplicate metadata identities".into()));
    }
    let subs = array(v, "subpaths")?;
    if subs.len() != path.subpaths.len() {
        return Err(Error("metadata subpath cardinality".into()));
    }
    let mut path = path.clone();
    for (s, value) in path.subpaths.iter_mut().zip(subs) {
        if field(value, "closed")?.as_bool() != Some(s.closed) {
            return Err(Error("metadata closure mismatch".into()));
        }
        let anchors = array(value, "anchors")?;
        let segments = array(value, "segments")?;
        if anchors.len() != s.anchors.len() || segments.len() != s.segments.len() {
            return Err(Error("metadata node cardinality".into()));
        }
        s.id = SubpathId(id(field(value, "id")?)?);
        let mut mapping = std::collections::BTreeMap::new();
        for (a, v) in s.anchors.iter_mut().zip(anchors) {
            let old = a.id;
            a.id = AnchorId(id(field(v, "id")?)?);
            mapping.insert(old, a.id);
            a.incoming = mode(field(v, "in")?)?;
            a.outgoing = mode(field(v, "out")?)?;
            a.symmetrical = field(v, "symmetrical")?
                .as_bool()
                .ok_or_else(|| Error("metadata symmetrical must be boolean".into()))?;
        }
        for (seg, v) in s.segments.iter_mut().zip(segments) {
            seg.id = SegmentId(id(field(v, "id")?)?);
            seg.start = mapping[&seg.start];
            seg.end = mapping[&seg.end];
        }
        for (i, a) in s.anchors.iter().enumerate() {
            if a.symmetrical {
                if a.incoming != HandleMode::Aligned || a.outgoing != HandleMode::Aligned {
                    return Err(Error("symmetrical modes must both be aligned".into()));
                }
                let incoming = if i > 0 {
                    match s.segments[i - 1].kind {
                        SegmentKind::Cubic { second, .. } => second,
                        _ => a.point,
                    }
                } else if s.closed {
                    match s.segments.last().map(|s| &s.kind) {
                        Some(SegmentKind::Cubic { second, .. }) => *second,
                        _ => a.point,
                    }
                } else {
                    a.point
                };
                let outgoing = if i < s.segments.len() {
                    match s.segments[i].kind {
                        SegmentKind::Cubic { first, .. } => first,
                        _ => a.point,
                    }
                } else {
                    a.point
                };
                let ix = incoming.x - a.point.x;
                let iy = incoming.y - a.point.y;
                let ox = outgoing.x - a.point.x;
                let oy = outgoing.y - a.point.y;
                finite(&[ix, iy, ox, oy, ix + ox, iy + oy])?;
                let tol =
                    64. * f64::EPSILON * ix.abs().max(iy.abs()).max(ox.abs()).max(oy.abs()).max(1.);
                if (ix + ox).abs().max((iy + oy).abs()) > tol {
                    return Err(Error("symmetrical geometry is not mirrored".into()));
                }
            }
        }
    }
    path.validate()?;
    Ok((ObjectId(id(field(v, "path_id")?)?), path))
}
fn extras(value: Option<&Value>, known: &[&str]) -> String {
    let Some(map) = value.and_then(Value::as_object) else {
        return String::new();
    };
    map.iter()
        .filter(|(k, _)| !known.contains(&k.as_str()))
        .map(|(k, v)| format!(",{}:{}", serde_json::to_string(k).unwrap(), v))
        .collect()
}
fn indexed(values: Option<&Value>) -> BTreeMap<u128, &Value> {
    values
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| id(v.get("id")?).ok().map(|id| (id, v)))
        .collect()
}
/// Fixed known-key order, preserving unknown nested JSON keys byte-semantically as JSON values.
pub fn write(
    object: ObjectId,
    path: &Path,
    d: &str,
    old: Option<&Value>,
    host: Option<&str>,
) -> Result<String> {
    let mut subs = Vec::new();
    let prior_subpaths = indexed(old.and_then(|v| v.get("subpaths")));
    for s in &path.subpaths {
        let prior = prior_subpaths.get(&s.id.0).copied();
        let prior_anchors = indexed(prior.and_then(|v| v.get("anchors")));
        let prior_segments = indexed(prior.and_then(|v| v.get("segments")));
        let anchors = s
            .anchors
            .iter()
            .map(|a| {
                format!(
                    "{{\"id\":\"{:032x}\",\"in\":\"{}\",\"out\":\"{}\",\"symmetrical\":{}{}}}",
                    a.id.0,
                    name(a.incoming),
                    name(a.outgoing),
                    a.symmetrical,
                    extras(
                        prior_anchors.get(&a.id.0).copied(),
                        &["id", "in", "out", "symmetrical"]
                    )
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let segments = s
            .segments
            .iter()
            .map(|s| {
                format!(
                    "{{\"id\":\"{:032x}\"{}}}",
                    s.id.0,
                    extras(prior_segments.get(&s.id.0).copied(), &["id"])
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        subs.push(format!(
            "{{\"id\":\"{:032x}\",\"closed\":{},\"anchors\":[{}],\"segments\":[{}]{}}}",
            s.id.0,
            s.closed,
            anchors,
            segments,
            extras(prior, &["id", "closed", "anchors", "segments"])
        ));
    }
    let result = format!(
        "{{\"v\":1,\"path_id\":\"{:032x}\",\"d_sha256\":\"{}\",\"nodetypes_sha256\":\"{}\",\"subpaths\":[{}]{}}}",
        object.0,
        fingerprint(d),
        host_fingerprint(host),
        subs.join(","),
        extras(
            old,
            &["v", "path_id", "d_sha256", "nodetypes_sha256", "subpaths"]
        )
    );
    if result.len() > 1024 * 1024 {
        return Err(Error("metadata byte budget exceeded".into()));
    }
    let parsed: Value = serde_json::from_str(&result).map_err(|e| Error(e.to_string()))?;
    read(&parsed, d, path, host)?;
    Ok(result)
}

/// Only fingerprint-matched authored metadata can bind an explicit final endpoint back to M.
pub fn seam_aliases(value: Option<&str>, d: &str, ops: &[crate::Op]) -> BTreeSet<usize> {
    let mut result = BTreeSet::new();
    let Some(v) = value.and_then(|s| parse(s).ok()) else {
        return result;
    };
    if v.get("v").and_then(Value::as_u64) != Some(1)
        || v.get("d_sha256").and_then(Value::as_str) != Some(fingerprint(d).as_str())
    {
        return result;
    }
    let Some(subs) = v.get("subpaths").and_then(Value::as_array) else {
        return result;
    };
    let mut groups: Vec<Vec<&crate::Op>> = Vec::new();
    for op in ops {
        if matches!(op, crate::Op::Move(_)) {
            groups.push(Vec::new());
        }
        if let Some(g) = groups.last_mut() {
            g.push(op);
        }
    }
    for (i, g) in groups.iter().enumerate() {
        let Some(s) = subs.get(i) else { continue };
        if s.get("closed").and_then(Value::as_bool) != Some(true)
            || !matches!(g.last(), Some(crate::Op::Close))
            || g.len() < 3
        {
            continue;
        }
        let first = match g[0] {
            crate::Op::Move(p) => p,
            _ => continue,
        };
        let end = match g[g.len() - 2] {
            crate::Op::Line(p)
            | crate::Op::Cubic(_, _, p)
            | crate::Op::Quadratic(_, p)
            | crate::Op::Arc { end: p, .. } => p,
            _ => continue,
        };
        if first == end
            && s.get("anchors")
                .and_then(Value::as_array)
                .is_some_and(|a| a.len() + 2 == g.len())
            && s.get("segments")
                .and_then(Value::as_array)
                .is_some_and(|a| a.len() + 2 == g.len())
        {
            result.insert(i);
        }
    }
    result
}

/// Strict duplicate-key preflight plus arbitrary-precision values keeps unknown JSON meaningful.
pub fn parse(raw: &str) -> Result<Value> {
    unique(raw, 0)?;
    serde_json::from_str(raw).map_err(|e| Error(format!("metadata JSON: {e}")))
}
fn unique(raw: &str, depth: usize) -> Result<()> {
    if depth > 64 {
        return Err(Error("metadata nesting budget exceeded".into()));
    }
    struct Map(usize);
    impl<'de> serde::de::Visitor<'de> for Map {
        type Value = ();
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("unique JSON object")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            mut map: A,
        ) -> std::result::Result<(), A::Error> {
            let mut keys = BTreeSet::new();
            while let Some(key) = map.next_key::<String>()? {
                if key == "$serde_json::private::Number" || key == "$serde_json::private::RawValue"
                {
                    return Err(serde::de::Error::custom(
                        "reserved JSON key is preserved opaque",
                    ));
                }
                if !keys.insert(key) {
                    return Err(serde::de::Error::custom("duplicate JSON key"));
                }
                let value = map.next_value::<Box<serde_json::value::RawValue>>()?;
                unique(value.get(), self.0 + 1).map_err(serde::de::Error::custom)?;
            }
            Ok(())
        }
    }
    struct Seq(usize);
    impl<'de> serde::de::Visitor<'de> for Seq {
        type Value = ();
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("JSON array")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> std::result::Result<(), A::Error> {
            while let Some(value) = seq.next_element::<Box<serde_json::value::RawValue>>()? {
                unique(value.get(), self.0 + 1).map_err(serde::de::Error::custom)?;
            }
            Ok(())
        }
    }
    let mut de = serde_json::Deserializer::from_str(raw);
    match raw.trim_start().as_bytes().first() {
        Some(b'{') => serde::de::Deserializer::deserialize_map(&mut de, Map(depth))
            .map_err(|e| Error(e.to_string()))?,
        Some(b'[') => serde::de::Deserializer::deserialize_seq(&mut de, Seq(depth))
            .map_err(|e| Error(e.to_string()))?,
        _ => {
            serde_json::from_str::<Value>(raw).map_err(|e| Error(e.to_string()))?;
            return Ok(());
        }
    }
    de.end().map_err(|e| Error(e.to_string()))
}

/// Copy opaque extras by their original stable identity, including split subpaths.
pub(crate) fn copied_extras(
    old: Option<&Value>,
    path: &Path,
    origins: &BTreeMap<u128, u128>,
) -> Option<Value> {
    let mut root = old?.clone();
    let subs = indexed(root.get("subpaths"));
    let mut output = vec![];
    for sub in &path.subpaths {
        let original = subs.get(origins.get(&sub.id.0)?).copied()?;
        let anchors = indexed(original.get("anchors"));
        let segments = indexed(original.get("segments"));
        let mut value = original.clone();
        value["id"] = format!("{:032x}", sub.id.0).into();
        let copy_element = |table: &BTreeMap<u128, &Value>, new: u128| -> Option<Value> {
            let mut value = match origins.get(&new) {
                Some(old) => (*table.get(old)?).clone(),
                None => serde_json::json!({}),
            };
            value["id"] = format!("{new:032x}").into();
            Some(value)
        };
        value["anchors"] = Value::Array(
            sub.anchors
                .iter()
                .map(|a| copy_element(&anchors, a.id.0))
                .collect::<Option<Vec<_>>>()?,
        );
        value["segments"] = Value::Array(
            sub.segments
                .iter()
                .map(|a| copy_element(&segments, a.id.0))
                .collect::<Option<Vec<_>>>()?,
        );
        output.push(value);
    }
    root["subpaths"] = Value::Array(output);
    Some(root)
}

#[cfg(test)]
mod copy_origin_tests {
    use super::*;
    #[test]
    fn generated_connector_has_empty_extras_but_unresolved_origin_rejects() {
        let hex = |n: u128| format!("{n:032x}");
        let old = serde_json::json!({"subpaths":[{"id":hex(1),"anchors":[{"id":hex(3),"note":"retained"}],"segments":[]}]});
        let a = Anchor {
            id: AnchorId(4),
            point: Point::new(0., 0.).unwrap(),
            incoming: HandleMode::Vector,
            outgoing: HandleMode::Vector,
            symmetrical: false,
        };
        let mut b = a.clone();
        b.id = AnchorId(5);
        let path = Path {
            subpaths: vec![Subpath {
                id: SubpathId(2),
                anchors: vec![a, b],
                segments: vec![Segment {
                    id: SegmentId(6),
                    start: AnchorId(4),
                    end: AnchorId(5),
                    kind: SegmentKind::Line,
                }],
                closed: false,
            }],
        };
        let mut origins = BTreeMap::from([(2, 1), (4, 3), (5, 3)]);
        let copied = copied_extras(Some(&old), &path, &origins).unwrap();
        assert_eq!(copied["subpaths"][0]["anchors"][1]["note"], "retained");
        assert!(copied["subpaths"][0]["segments"][0].get("note").is_none());
        origins.insert(6, 99);
        assert!(copied_extras(Some(&old), &path, &origins).is_none());
    }
}
