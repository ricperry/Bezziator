// SPDX-License-Identifier: GPL-3.0-or-later
use crate::*;
use std::collections::BTreeMap;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForeignMode {
    Smooth,
    Symmetric,
    Automatic,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NodetypeBinding {
    pub codes: Option<String>,
    pub slots: Vec<AnchorId>,
    pub foreign: BTreeMap<AnchorId, ForeignMode>,
    pub invalid: Option<String>,
}
#[derive(Clone, Debug)]
pub(crate) struct Layout {
    pub aliases: BTreeSet<usize>,
    pub counts: Vec<usize>,
    pub closed: Vec<bool>,
}
pub(crate) fn layout(codes: &str, ops: &[Op]) -> Result<Layout> {
    if !codes.bytes().all(|c| b"csza".contains(&c)) {
        return Err(Error("unknown Inkscape nodetype code".into()));
    }
    let mut groups: Vec<Vec<&Op>> = vec![];
    for op in ops {
        if matches!(op, Op::Move(_)) {
            groups.push(vec![])
        }
        groups
            .last_mut()
            .ok_or_else(|| Error("nodetype path requires M".into()))?
            .push(op);
    }
    let mut aliases = BTreeSet::new();
    let mut counts = vec![];
    let mut closed = vec![];
    let mut cursor = 0;
    for (index, g) in groups.iter().enumerate() {
        let first = match g.first() {
            Some(Op::Move(p)) => *p,
            _ => return Err(Error("nodetype subpath requires M".into())),
        };
        let close = matches!(g.last(), Some(Op::Close));
        let mut n = 1;
        let mut prior = first;
        for op in g.iter().skip(1) {
            if let Op::Line(p) | Op::Cubic(_, _, p) = op {
                if *p == prior {
                    return Err(Error("zero-edge host node indexing is not proven".into()));
                }
                prior = *p;
            }
        }
        if close
            && !matches!(g.get(g.len().saturating_sub(2)),Some(Op::Line(p)|Op::Cubic(_,_,p)) if *p==first)
            && prior == first
        {
            return Err(Error("degenerate closing edge".into()));
        }
        for (i, op) in g.iter().enumerate().skip(1) {
            match op {
                Op::Line(_) | Op::Cubic(..) => n += 1,
                Op::Close if close && i + 1 == g.len() => (),
                _ => return Err(Error("nodetype layout supports M/L/C/Z only".into())),
            }
        }
        if close
            && matches!(g.get(g.len().saturating_sub(2)),Some(Op::Line(p)|Op::Cubic(_,_,p)) if *p==first)
        {
            n -= 1;
            aliases.insert(index);
        }
        if n < 2 || close && n < 3 {
            return Err(Error("degenerate nodetype layout is not proven".into()));
        }
        let slots = n + usize::from(close);
        if cursor + slots > codes.len() {
            return Err(Error("short Inkscape nodetype string".into()));
        }
        if close && codes.as_bytes()[cursor] != codes.as_bytes()[cursor + n] {
            return Err(Error("unequal duplicate closed nodetype slots".into()));
        }
        cursor += slots;
        counts.push(n);
        closed.push(close);
    }
    if cursor != codes.len() {
        return Err(Error(
            "nodetype cardinality differs from logical nodes".into(),
        ));
    }
    Ok(Layout {
        aliases,
        counts,
        closed,
    })
}
fn pair(sub: &Subpath, index: usize) -> Option<(Point<Local>, Point<Local>, Point<Local>)> {
    let a = sub.anchors.get(index)?;
    let incoming = if index > 0 {
        sub.segments.get(index - 1)
    } else if sub.closed {
        sub.segments.last()
    } else {
        None
    }?;
    let outgoing = sub.segments.get(index)?;
    match (&incoming.kind, &outgoing.kind) {
        (SegmentKind::Cubic { second, .. }, SegmentKind::Cubic { first, .. }) => {
            Some((a.point, *second, *first))
        }
        _ => None,
    }
}
pub(crate) fn aligned(a: Point<Local>, i: Point<Local>, o: Point<Local>) -> bool {
    let v = [i.x - a.x, i.y - a.y, o.x - a.x, o.y - a.y];
    if finite(&v).is_err() {
        return false;
    }
    let scale = v.iter().fold(0f64, |m, x| m.max(x.abs()));
    if scale == 0. {
        return false;
    }
    let [ix, iy, ox, oy] = v.map(|x| x / scale);
    let il = ix.hypot(iy);
    let ol = ox.hypot(oy);
    if il == 0. || ol == 0. {
        return false;
    }
    (ix * oy - iy * ox).abs() <= 64. * f64::EPSILON * il * ol && ix * ox + iy * oy < 0.
}
pub(crate) fn symmetric(a: Point<Local>, i: Point<Local>, o: Point<Local>) -> bool {
    let v = [i.x - a.x, i.y - a.y, o.x - a.x, o.y - a.y];
    if finite(&v).is_err() || !aligned(a, i, o) {
        return false;
    }
    let tol = 64. * f64::EPSILON * v.iter().fold(1f64, |m, x| m.max(x.abs()));
    (v[0] + v[2]).abs().max((v[1] + v[3]).abs()) <= tol
}
pub(crate) fn bind(
    codes: Option<&str>,
    ops: &[Op],
    path: &mut Path,
    authoritative: bool,
) -> NodetypeBinding {
    let mut b = NodetypeBinding {
        codes: codes.map(str::to_owned),
        ..Default::default()
    };
    let Some(codes) = codes else { return b };
    let layout = match layout(codes, ops) {
        Ok(l) => l,
        Err(e) => {
            b.invalid = Some(e.to_string());
            return b;
        }
    };
    if path.subpaths.len() != layout.counts.len()
        || path
            .subpaths
            .iter()
            .zip(&layout.counts)
            .any(|(s, n)| s.anchors.len() != *n)
    {
        b.invalid = Some("host binding geometry cardinality mismatch".into());
        return b;
    }
    let mut at = 0;
    for si in 0..path.subpaths.len() {
        let ids = path.subpaths[si]
            .anchors
            .iter()
            .map(|a| a.id)
            .collect::<Vec<_>>();
        for (index, id) in ids.into_iter().enumerate() {
            let code = codes.as_bytes()[at];
            at += 1;
            b.slots.push(id);
            if authoritative {
                continue;
            }
            let pair = if matches!(code, b's' | b'z') {
                pair(&path.subpaths[si], index)
            } else {
                None
            };
            let mode = match (code, pair) {
                (b's', Some((a, i, o))) if aligned(a, i, o) => Some((HandleMode::Aligned, false)),
                (b'z', Some((a, i, o))) if symmetric(a, i, o) => Some((HandleMode::Aligned, true)),
                (b'c', _) => Some((HandleMode::Free, false)),
                _ => None,
            };
            if let Some((mode, sym)) = mode {
                let a = &mut path.subpaths[si].anchors[index];
                a.incoming = mode;
                a.outgoing = mode;
                a.symmetrical = sym;
            } else {
                b.foreign.insert(
                    id,
                    match code {
                        b's' => ForeignMode::Smooth,
                        b'z' => ForeignMode::Symmetric,
                        _ => ForeignMode::Automatic,
                    },
                );
            }
        }
        if layout.closed[si] {
            b.slots.push(path.subpaths[si].anchors[0].id);
            at += 1;
        }
    }
    b
}
pub(crate) fn project(path: &Path) -> Option<String> {
    let mut codes = String::new();
    for s in &path.subpaths {
        if s.anchors.len() < 2
            || s.closed && s.anchors.len() < 3
            || s.segments.iter().any(|s| {
                !matches!(
                    s.kind,
                    SegmentKind::Line | SegmentKind::Cubic { .. } | SegmentKind::Close
                )
            })
        {
            return None;
        }
        let start = codes.len();
        for (index, a) in s.anchors.iter().enumerate() {
            let pair = if a.symmetrical
                || a.incoming == HandleMode::Aligned && a.outgoing == HandleMode::Aligned
            {
                pair(s, index)
            } else {
                None
            };
            let code = if a.symmetrical && pair.is_some_and(|(p, i, o)| symmetric(p, i, o)) {
                'z'
            } else if a.incoming == HandleMode::Aligned
                && a.outgoing == HandleMode::Aligned
                && pair.is_some_and(|(p, i, o)| aligned(p, i, o))
            {
                's'
            } else {
                'c'
            };
            codes.push(code)
        }
        if s.closed {
            codes.push(codes.as_bytes()[start] as char)
        }
    }
    Some(codes)
}
