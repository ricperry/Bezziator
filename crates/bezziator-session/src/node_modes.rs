// SPDX-License-Identifier: GPL-3.0-or-later
//! Explicit, immutable adoption plans. GTK owns only presentation of the report.
use crate::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeModeRecovery {
    Free,
    Normalize,
}
#[derive(Clone, Debug)]
pub struct NodeModeChange {
    pub object: ObjectId,
    pub anchor: AnchorId,
    pub code: char,
    pub driver: Side,
    pub control_displacement: f64,
}
#[derive(Clone, Debug, Default)]
pub struct NodeModeReport {
    pub changes: Vec<NodeModeChange>,
    pub paths: usize,
    pub max_control_displacement: f64,
    pub curve_deviation_bound: f64,
    pub remaining_foreign: usize,
}
#[derive(Clone, Debug)]
pub struct NodeModePlan {
    session: u64,
    nonce: u64,
    captured: Snapshot,
    candidate: Arc<SvgDocument>,
    pub report: NodeModeReport,
}
impl NodeModePlan {
    pub fn changed(&self) -> bool {
        self.candidate.source() != self.captured.document.source()
    }
}
// IEEE-754 round-to-nearest results padded upward after EACH positive operation.
// L1 encloses Euclidean norm; translations cancel in a displacement vector.
fn up_add(a: f64, b: f64) -> Result<f64> {
    let v = if a == 0. && b == 0. {
        0.
    } else {
        (a + b).next_up()
    };
    finite(&[v])?;
    Ok(v)
}
fn up_mul(a: f64, b: f64) -> Result<f64> {
    let v = if a == 0. || b == 0. {
        0.
    } else {
        (a * b).next_up()
    };
    finite(&[v])?;
    Ok(v)
}
fn displacement(map: Affine<Local, Document>, a: Point<Local>, b: Point<Local>) -> Result<f64> {
    if a == b {
        return Ok(0.);
    }
    let x = b.x - a.x;
    let y = b.y - a.y;
    finite(&[x, y])?;
    let x = if a.x == b.x { 0. } else { x.abs().next_up() };
    let y = if a.y == b.y { 0. } else { y.abs().next_up() };
    let m = map.values();
    up_add(
        up_add(up_mul(m[0].abs(), x)?, up_mul(m[2].abs(), y)?)?,
        up_add(up_mul(m[1].abs(), x)?, up_mul(m[3].abs(), y)?)?,
    )
}
impl Session {
    pub fn prepare_node_modes(&self, kind: NodeModeRecovery) -> Result<NodeModePlan> {
        if self.operation.is_some() {
            return Err(Error("cancel current operation before adoption".into()));
        }
        let objects = self
            .current
            .document
            .objects()
            .iter()
            .map(|o| (o.id, o))
            .collect::<BTreeMap<_, _>>();
        let mut targets: BTreeMap<ObjectId, BTreeSet<AnchorId>> = BTreeMap::new();
        for r in &self.current.selection.selected {
            let o = objects
                .get(&r.object())
                .ok_or_else(|| Error("stale selected object".into()))?;
            let p = o.path.as_ref().ok_or_else(|| Error("opaque path".into()))?;
            let ids = targets.entry(o.id).or_default();
            match *r {
                Ref::Object(_) if !self.current.edit_mode => {
                    ids.extend(
                        p.subpaths
                            .iter()
                            .flat_map(|s| s.anchors.iter().map(|a| a.id)),
                    );
                }
                Ref::Anchor(_, a) | Ref::Handle(_, a, _)
                    if self.current.edit_mode
                        && self.current.selection.edit_scope.contains(&o.id) =>
                {
                    ids.insert(a);
                }
                _ => {
                    return Err(Error(
                        "select paths in Object Mode or anchors/handles in Edit Mode".into(),
                    ));
                }
            }
        }
        if targets.is_empty() {
            return Err(Error("select imported paths or nodes".into()));
        }
        let mut candidate = (*self.current.document).clone();
        let mut report = NodeModeReport::default();
        for (id, ids) in targets {
            let o = candidate.object(id)?;
            candidate.check_editable(id, false)?;
            candidate.check_action(id, bezziator_svg::EditAction::ForeignModeRecovery)?;
            if o.has_authoritative_state() {
                continue;
            }
            let Some(codes) = o.nodetypes.codes.as_ref() else {
                continue;
            };
            let before = o.path.as_ref().unwrap();
            let mut path = before.clone();
            let mut slots: BTreeMap<AnchorId, Vec<usize>> = BTreeMap::new();
            for (slot, id) in o.nodetypes.slots.iter().enumerate() {
                slots.entry(*id).or_default().push(slot);
            }
            let mut anchors = BTreeMap::new();
            let mut controls = BTreeMap::new();
            for (si, sub) in before.subpaths.iter().enumerate() {
                for (ai, anchor) in sub.anchors.iter().enumerate() {
                    anchors.insert(anchor.id, (si, ai));
                }
                for (gi, segment) in sub.segments.iter().enumerate() {
                    if let SegmentKind::Cubic { first, second } = segment.kind {
                        controls.insert((segment.start, Side::Outgoing), (si, gi, first));
                        controls.insert((segment.end, Side::Incoming), (si, gi, second));
                    }
                }
            }
            let mut codes = codes.as_bytes().to_vec();
            let map = o.local_to_document;
            let mut count = 0;
            for a in ids {
                let owned_slots = slots
                    .get(&a)
                    .ok_or_else(|| Error("unresolved host node slot".into()))?;
                let code = codes[owned_slots[0]];
                let &(si, ai) = anchors
                    .get(&a)
                    .ok_or_else(|| Error("stale selected node".into()))?;
                if code == b'c' {
                    continue;
                }
                let driver = match self.current.selection.active {
                    Some(Ref::Handle(obj, anchor, side))
                        if obj == id
                            && anchor == a
                            && self
                                .current
                                .selection
                                .selected
                                .contains(&Ref::Handle(obj, anchor, side)) =>
                    {
                        side
                    }
                    _ => Side::Incoming,
                };
                let mut bound = 0.;
                if kind == NodeModeRecovery::Normalize {
                    if code == b'a' {
                        return Err(Error("Inkscape automatic cannot be adopted as Bezziator Automatic; convert to Free".into()));
                    }
                    let anchor = before.subpaths[si].anchors[ai].point;
                    let fixed = controls
                        .get(&(a, driver))
                        .ok_or_else(|| {
                            Error("normalization requires two actual cubic sides".into())
                        })?
                        .2;
                    let opposite = if driver == Side::Incoming {
                        Side::Outgoing
                    } else {
                        Side::Incoming
                    };
                    let &(cs, cg, old) = controls.get(&(a, opposite)).ok_or_else(|| {
                        Error("normalization requires two actual cubic sides".into())
                    })?;
                    let dx = fixed.x - anchor.x;
                    let dy = fixed.y - anchor.y;
                    let length = dx.hypot(dy);
                    finite(&[dx, dy, length])?;
                    if length == 0. {
                        return Err(Error(
                            "collapsed driver has no normalization direction".into(),
                        ));
                    }
                    let new = if code == b'z' {
                        Point::new(anchor.x - dx, anchor.y - dy)?
                    } else {
                        let l = (old.x - anchor.x).hypot(old.y - anchor.y);
                        finite(&[l])?;
                        if l == 0. {
                            return Err(Error(
                                "collapsed opposite has no smooth-pair direction".into(),
                            ));
                        }
                        Point::new(anchor.x - (dx / length) * l, anchor.y - (dy / length) * l)?
                    };
                    bound = displacement(map, old, new)?;
                    let SegmentKind::Cubic { first, second } =
                        &mut path.subpaths[cs].segments[cg].kind
                    else {
                        unreachable!()
                    };
                    if opposite == Side::Outgoing {
                        *first = new
                    } else {
                        *second = new
                    }
                }
                let anchor = &mut path.subpaths[si].anchors[ai];
                anchor.incoming = if kind == NodeModeRecovery::Free {
                    HandleMode::Free
                } else {
                    HandleMode::Aligned
                };
                anchor.outgoing = anchor.incoming;
                anchor.symmetrical = kind == NodeModeRecovery::Normalize && code == b'z';
                for slot in owned_slots {
                    codes[*slot] = if kind == NodeModeRecovery::Free {
                        b'c'
                    } else {
                        code
                    };
                }
                report.max_control_displacement = report.max_control_displacement.max(bound);
                report.changes.push(NodeModeChange {
                    object: id,
                    anchor: a,
                    code: code as char,
                    driver,
                    control_displacement: bound,
                });
                count += 1;
            }
            if count == 0 {
                continue;
            }
            // Both controls may change when adjacent pairs are adopted in one plan.
            for (original_sub, sub) in before.subpaths.iter().zip(&path.subpaths) {
                for (original_seg, seg) in original_sub.segments.iter().zip(&sub.segments) {
                    if let SegmentKind::Cubic { first, second } = seg.kind {
                        let SegmentKind::Cubic {
                            first: old_first,
                            second: old_second,
                        } = original_seg.kind
                        else {
                            unreachable!()
                        };
                        let sum = up_add(
                            displacement(map, old_first, first)?,
                            displacement(map, old_second, second)?,
                        )?;
                        let bound = up_mul(sum, (4f64 / 9.).next_up())?;
                        report.curve_deviation_bound = report
                            .curve_deviation_bound
                            .max(if sum == 0. { 0. } else { bound });
                    }
                }
            }
            path.validate()?;
            candidate =
                candidate.recover_node_modes(id, &path, std::str::from_utf8(&codes).unwrap())?;
            report.paths += 1;
        }
        report.remaining_foreign = candidate
            .objects()
            .iter()
            .map(|o| o.nodetypes.foreign.len())
            .sum();
        Ok(NodeModePlan {
            session: self.id,
            nonce: self.state_nonce,
            captured: self.current.clone(),
            candidate: Arc::new(candidate),
            report,
        })
    }
    pub fn commit_node_modes(&mut self, plan: NodeModePlan) -> Result<bool> {
        if plan.session != self.id
            || plan.nonce != self.state_nonce
            || plan.captured != self.current
            || self.operation.is_some()
        {
            return Err(Error("adoption plan is stale; prepare again".into()));
        }
        if !plan.changed() {
            return Ok(false);
        }
        self.operation = Some(Operation {
            reference_transform: false,
            captured: self.current.clone(),
            seed: self.current.document.clone(),
            preview: plan.candidate,
            selection: self.current.selection.clone(),
            validation_error: None,
            drawing: None,
            reshape: None,
            refinement: None,
            snap: None,
            construction_move: false,
            reversed_handles: BTreeSet::new(),
            relocated_refs: BTreeMap::new(),
            focus_adoption: None,
            visibility_copies: BTreeMap::new(),
        });
        self.confirm()
    }
}
