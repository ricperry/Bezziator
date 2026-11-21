// SPDX-License-Identifier: GPL-3.0-or-later
use bezziator_core::*;
use std::ops::Range;
use svgtypes::PathSegment as Raw;

#[derive(Clone, Debug, PartialEq)]
pub struct CommandSpan {
    pub range: Range<usize>,
    pub operands: Vec<Range<usize>>,
    pub explicit: bool,
    pub raw: Raw,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    Move(Point<Local>),
    Line(Point<Local>),
    Quadratic(Point<Local>, Point<Local>),
    Cubic(Point<Local>, Point<Local>, Point<Local>),
    Arc {
        rx: f64,
        ry: f64,
        rotation: f64,
        large: bool,
        sweep: bool,
        end: Point<Local>,
    },
    Close,
}
#[derive(Clone, Debug)]
pub(crate) struct State {
    current: Point<Local>,
    start: Point<Local>,
    cubic: Option<Point<Local>>,
    quad: Option<Point<Local>>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            current: Point::new(0., 0.).unwrap(),
            start: Point::new(0., 0.).unwrap(),
            cubic: None,
            quad: None,
        }
    }
}
impl State {
    pub(crate) fn resolve(&self, r: Raw) -> Result<Op> {
        let p = |x, y| {
            if r.is_abs() {
                Point::new(x, y)
            } else {
                Point::new(self.current.x + x, self.current.y + y)
            }
        };
        Ok(match r {
            Raw::MoveTo { x, y, .. } => Op::Move(p(x, y)?),
            Raw::LineTo { x, y, .. } => Op::Line(p(x, y)?),
            Raw::HorizontalLineTo { x, abs } => Op::Line(Point::new(
                if abs { x } else { self.current.x + x },
                self.current.y,
            )?),
            Raw::VerticalLineTo { y, abs } => Op::Line(Point::new(
                self.current.x,
                if abs { y } else { self.current.y + y },
            )?),
            Raw::CurveTo {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
                ..
            } => Op::Cubic(p(x1, y1)?, p(x2, y2)?, p(x, y)?),
            Raw::SmoothCurveTo { x2, y2, x, y, .. } => Op::Cubic(
                self.cubic
                    .map(|c| Point::new(2. * self.current.x - c.x, 2. * self.current.y - c.y))
                    .transpose()?
                    .unwrap_or(self.current),
                p(x2, y2)?,
                p(x, y)?,
            ),
            Raw::Quadratic { x1, y1, x, y, .. } => Op::Quadratic(p(x1, y1)?, p(x, y)?),
            Raw::SmoothQuadratic { x, y, .. } => Op::Quadratic(
                self.quad
                    .map(|c| Point::new(2. * self.current.x - c.x, 2. * self.current.y - c.y))
                    .transpose()?
                    .unwrap_or(self.current),
                p(x, y)?,
            ),
            Raw::EllipticalArc {
                rx,
                ry,
                x_axis_rotation,
                large_arc,
                sweep,
                x,
                y,
                ..
            } => {
                finite(&[rx, ry, x_axis_rotation])?;
                Op::Arc {
                    rx,
                    ry,
                    rotation: x_axis_rotation,
                    large: large_arc,
                    sweep,
                    end: p(x, y)?,
                }
            }
            Raw::ClosePath { .. } => Op::Close,
        })
    }
    pub(crate) fn advance(&mut self, op: &Op) {
        self.cubic = None;
        self.quad = None;
        match *op {
            Op::Move(p) => {
                self.current = p;
                self.start = p
            }
            Op::Line(p) => self.current = p,
            Op::Quadratic(c, p) => {
                self.quad = Some(c);
                self.current = p
            }
            Op::Cubic(_, c, p) => {
                self.cubic = Some(c);
                self.current = p
            }
            Op::Arc { end, .. } => self.current = end,
            Op::Close => self.current = self.start,
        }
    }
}
fn skip(raw: &[u8], i: &mut usize) {
    while *i < raw.len() && (raw[*i].is_ascii_whitespace() || raw[*i] == b',') {
        *i += 1;
    }
}
fn number(raw: &[u8], i: &mut usize, flag: bool) -> Result<Range<usize>> {
    skip(raw, i);
    let start = *i;
    if flag {
        if raw.get(*i).is_some_and(|c| matches!(c, b'0' | b'1')) {
            *i += 1;
        } else {
            return Err(Error("invalid arc flag span".into()));
        }
    } else {
        if raw.get(*i).is_some_and(|c| matches!(c, b'+' | b'-')) {
            *i += 1;
        }
        while raw.get(*i).is_some_and(u8::is_ascii_digit) {
            *i += 1;
        }
        if raw.get(*i) == Some(&b'.') {
            *i += 1;
            while raw.get(*i).is_some_and(u8::is_ascii_digit) {
                *i += 1;
            }
        }
        if raw.get(*i).is_some_and(|c| matches!(c, b'e' | b'E')) {
            *i += 1;
            if raw.get(*i).is_some_and(|c| matches!(c, b'+' | b'-')) {
                *i += 1;
            }
            while raw.get(*i).is_some_and(u8::is_ascii_digit) {
                *i += 1;
            }
        }
    }
    if start == *i {
        return Err(Error("missing path operand span".into()));
    }
    Ok(start..*i)
}
/// Namespace-decoded d is validated by svgtypes; this second pass retains original command/operand ranges.
pub fn parse_commands(d: &str) -> Result<(Vec<CommandSpan>, Vec<Op>)> {
    let mut raw = Vec::new();
    for segment in svgtypes::PathParser::from(d) {
        if raw.len() == 1_000_000 {
            return Err(Error("path command budget exceeded".into()));
        }
        raw.push(segment.map_err(|e| Error(format!("path syntax: {e}")))?);
    }
    if raw.len() > 1_000_000 {
        return Err(Error("path command budget exceeded".into()));
    }
    let mut spans = Vec::with_capacity(raw.len());
    let mut ops = Vec::with_capacity(raw.len());
    let mut i = 0;
    let mut state = State::default();
    for seg in raw {
        skip(d.as_bytes(), &mut i);
        let start = i;
        let explicit = d.as_bytes().get(i).is_some_and(u8::is_ascii_alphabetic);
        if explicit {
            if d.as_bytes()[i] != seg.command() {
                return Err(Error("path lexical/semantic command mismatch".into()));
            }
            i += 1;
        }
        let count = match seg {
            Raw::ClosePath { .. } => 0,
            Raw::HorizontalLineTo { .. } | Raw::VerticalLineTo { .. } => 1,
            Raw::MoveTo { .. } | Raw::LineTo { .. } | Raw::SmoothQuadratic { .. } => 2,
            Raw::Quadratic { .. } | Raw::SmoothCurveTo { .. } => 4,
            Raw::CurveTo { .. } => 6,
            Raw::EllipticalArc { .. } => 7,
        };
        let mut operands = Vec::new();
        for n in 0..count {
            operands.push(number(
                d.as_bytes(),
                &mut i,
                matches!(seg, Raw::EllipticalArc { .. }) && (n == 3 || n == 4),
            )?);
        }
        let op = state.resolve(seg)?;
        state.advance(&op);
        ops.push(op);
        spans.push(CommandSpan {
            range: start..i,
            operands,
            explicit,
            raw: seg,
        });
    }
    skip(d.as_bytes(), &mut i);
    if i != d.len() {
        return Err(Error("unmapped trailing path syntax".into()));
    }
    Ok((spans, ops))
}
pub(crate) fn canonical(op: &Op) -> String {
    match *op {
        Op::Move(p) => format!("M{} {}", p.x, p.y),
        Op::Line(p) => format!("L{} {}", p.x, p.y),
        Op::Quadratic(c, p) => format!("Q{} {} {} {}", c.x, c.y, p.x, p.y),
        Op::Cubic(a, b, p) => format!("C{} {} {} {} {} {}", a.x, a.y, b.x, b.y, p.x, p.y),
        Op::Arc {
            rx,
            ry,
            rotation,
            large,
            sweep,
            end,
        } => format!(
            "A{rx} {ry} {rotation} {} {} {} {}",
            u8::from(large),
            u8::from(sweep),
            end.x,
            end.y
        ),
        Op::Close => "Z".into(),
    }
}
/// Preserve a raw command iff evaluating it after the prior output still produces the desired geometry.
/// This expands the exact relative/smooth dependency closure, not the entire path.
pub(crate) fn rewrite(d: &str, spans: &[CommandSpan], desired: &[Op]) -> Result<String> {
    if spans.len() != desired.len() {
        return Err(Error(
            "topology-changing path patch needs an explicit remap".into(),
        ));
    }
    let mut state = State::default();
    let mut out = String::new();
    let mut cursor = 0;
    let mut context = None;
    let mut previous_rewritten = false;
    for (span, want) in spans.iter().zip(desired) {
        out.push_str(&d[cursor..span.range.start]);
        if state.resolve(span.raw)? == *want
            && (span.explicit || context == Some(span.raw.command()))
        {
            if previous_rewritten && !span.explicit && span.range.start == cursor {
                out.push(' ');
            }
            out.push_str(&d[span.range.clone()]);
            previous_rewritten = false;
            if span.explicit {
                context = Some(match span.raw.command() {
                    b'M' => b'L',
                    b'm' => b'l',
                    c => c,
                });
            }
        } else {
            previous_rewritten = true;
            let text = canonical(want);
            context = Some(match text.as_bytes()[0] {
                b'M' => b'L',
                c => c,
            });
            out.push_str(&text);
        }
        state.advance(want);
        cursor = span.range.end;
    }
    out.push_str(&d[cursor..]);
    Ok(out)
}
pub(crate) fn to_geometry(
    ops: &[Op],
    allocator: &mut IdAllocator,
    old: Option<&Path>,
    aliases: &std::collections::BTreeSet<usize>,
) -> Result<Path> {
    let mut result = Path::default();
    for op in ops {
        if let Op::Move(p) = *op {
            let prior = old.and_then(|p| p.subpaths.get(result.subpaths.len()));
            let id = if let Some(s) = prior {
                s.id
            } else {
                SubpathId(allocator.allocate()?)
            };
            let aid = if let Some(a) = prior.and_then(|s| s.anchors.first()) {
                a.id
            } else {
                AnchorId(allocator.allocate()?)
            };
            result.subpaths.push(Subpath {
                id,
                anchors: vec![Anchor {
                    id: aid,
                    point: p,
                    incoming: HandleMode::Free,
                    outgoing: HandleMode::Free,
                    symmetrical: false,
                }],
                segments: vec![],
                closed: false,
            });
            continue;
        }
        let index = result
            .subpaths
            .len()
            .checked_sub(1)
            .ok_or_else(|| Error("path must start with moveto".into()))?;
        let s = &mut result.subpaths[index];
        if s.closed {
            return Err(Error(
                "post-close continuation preserved opaque until topology support".into(),
            ));
        }
        let prior = old.and_then(|p| p.subpaths.get(index));
        if matches!(op, Op::Close)
            && aliases.contains(&index)
            && s.anchors.len() > 1
            && s.anchors.last().unwrap().point == s.anchors[0].point
        {
            s.closed = true;
            s.anchors.pop();
            if let Some(last) = s.segments.last_mut() {
                last.end = s.anchors[0].id;
            }
            continue;
        }
        let start = s.anchors.last().unwrap().id;
        let sid = if let Some(seg) = prior.and_then(|p| p.segments.get(s.segments.len())) {
            seg.id
        } else {
            SegmentId(allocator.allocate()?)
        };
        let end = match *op {
            Op::Close => {
                s.closed = true;
                s.anchors[0].id
            }
            _ => {
                let p = match *op {
                    Op::Line(p) | Op::Quadratic(_, p) | Op::Cubic(_, _, p) => p,
                    Op::Arc { end, .. } => end,
                    _ => unreachable!(),
                };
                let id = if let Some(a) = prior.and_then(|p| p.anchors.get(s.anchors.len())) {
                    a.id
                } else {
                    AnchorId(allocator.allocate()?)
                };
                s.anchors.push(Anchor {
                    id,
                    point: p,
                    incoming: HandleMode::Free,
                    outgoing: HandleMode::Free,
                    symmetrical: false,
                });
                id
            }
        };
        let kind = match *op {
            Op::Line(_) => SegmentKind::Line,
            Op::Quadratic(control, _) => SegmentKind::Quadratic { control },
            Op::Cubic(first, second, _) => SegmentKind::Cubic { first, second },
            Op::Arc {
                rx,
                ry,
                rotation,
                large,
                sweep,
                ..
            } => SegmentKind::Arc {
                rx,
                ry,
                rotation,
                large,
                sweep,
            },
            Op::Close => SegmentKind::Close,
            _ => unreachable!(),
        };
        s.segments.push(Segment {
            id: sid,
            start,
            end,
            kind,
        });
    }
    result.validate()?;
    Ok(result)
}
pub(crate) fn from_geometry(path: &Path) -> Result<Vec<Op>> {
    path.validate()?;
    let mut result = Vec::new();
    for s in &path.subpaths {
        let Some(first) = s.anchors.first() else {
            return Err(Error("empty subpath".into()));
        };
        result.push(Op::Move(first.point));
        for (index, seg) in s.segments.iter().enumerate() {
            let p = if matches!(seg.kind, SegmentKind::Close) || index + 1 == s.anchors.len() {
                first.point
            } else {
                s.anchors[index + 1].point
            };
            result.push(match seg.kind {
                SegmentKind::Line => Op::Line(p),
                SegmentKind::Quadratic { control } => Op::Quadratic(control, p),
                SegmentKind::Cubic { first, second } => Op::Cubic(first, second, p),
                SegmentKind::Arc {
                    rx,
                    ry,
                    rotation,
                    large,
                    sweep,
                } => Op::Arc {
                    rx,
                    ry,
                    rotation,
                    large,
                    sweep,
                    end: p,
                },
                SegmentKind::Close => Op::Close,
            });
        }
        if s.closed && !matches!(s.segments.last().map(|s| &s.kind), Some(SegmentKind::Close)) {
            result.push(Op::Close);
        }
    }
    Ok(result)
}
/// Checked two-pass conversion rewrite; no output growth beyond the attribute budget.
pub(crate) fn rewrite_bounded(
    d: &str,
    spans: &[CommandSpan],
    desired: &[Op],
    check: &mut impl FnMut() -> Result<()>,
    admit: &mut impl FnMut(usize) -> Result<()>,
) -> Result<(String, Vec<usize>)> {
    use std::fmt::Write;
    if spans.len() != desired.len() {
        return Err(Error("conversion command layout mismatch".into()));
    }
    struct Measure(usize);
    impl std::fmt::Write for Measure {
        fn write_str(&mut self, s: &str) -> std::fmt::Result {
            self.0 = self
                .0
                .checked_add(s.len())
                .filter(|n| *n <= 1024 * 1024)
                .ok_or(std::fmt::Error)?;
            Ok(())
        }
    }
    fn canonical_to(op: &Op, out: &mut impl std::fmt::Write) -> std::fmt::Result {
        match *op {
            Op::Move(p) => write!(out, "M{} {}", p.x, p.y),
            Op::Line(p) => write!(out, "L{} {}", p.x, p.y),
            Op::Quadratic(c, p) => write!(out, "Q{} {} {} {}", c.x, c.y, p.x, p.y),
            Op::Cubic(a, b, p) => write!(out, "C{} {} {} {} {} {}", a.x, a.y, b.x, b.y, p.x, p.y),
            Op::Arc {
                rx,
                ry,
                rotation,
                large,
                sweep,
                end,
            } => write!(
                out,
                "A{rx} {ry} {rotation} {} {} {} {}",
                u8::from(large),
                u8::from(sweep),
                end.x,
                end.y
            ),
            Op::Close => out.write_char('Z'),
        }
    }
    let mut state = State::default();
    let mut context = None;
    let mut cursor = 0;
    let mut rewritten = Vec::new();
    let mut prior = false;
    let mut measure = Measure(0);
    for (i, (span, want)) in spans.iter().zip(desired).enumerate() {
        if i % 128 == 0 {
            check()?
        }
        measure
            .write_str(&d[cursor..span.range.start])
            .map_err(|_| Error("converted d exceeds attribute budget".into()))?;
        // A finite validated desired command may need canonicalization after new C reflection context.
        if state.resolve(span.raw).is_ok_and(|op| op == *want)
            && (span.explicit || context == Some(span.raw.command()))
        {
            if prior && !span.explicit && span.range.start == cursor {
                measure
                    .write_char(' ')
                    .map_err(|_| Error("converted d exceeds attribute budget".into()))?
            }
            measure
                .write_str(&d[span.range.clone()])
                .map_err(|_| Error("converted d exceeds attribute budget".into()))?;
            prior = false;
            if span.explicit {
                context = Some(match span.raw.command() {
                    b'M' => b'L',
                    b'm' => b'l',
                    c => c,
                })
            }
        } else {
            rewritten.push(i);
            canonical_to(want, &mut measure)
                .map_err(|_| Error("converted d exceeds attribute budget".into()))?;
            prior = true;
            context = Some(match want {
                Op::Move(_) | Op::Line(_) => b'L',
                Op::Quadratic(..) => b'Q',
                Op::Cubic(..) => b'C',
                Op::Arc { .. } => b'A',
                Op::Close => b'Z',
            });
        }
        state.advance(want);
        cursor = span.range.end;
    }
    measure
        .write_str(&d[cursor..])
        .map_err(|_| Error("converted d exceeds attribute budget".into()))?;
    check()?;
    admit(measure.0)?;
    let mut out = String::with_capacity(measure.0);
    cursor = 0;
    prior = false;
    let mut changed = rewritten.iter().copied().peekable();
    for (i, (span, want)) in spans.iter().zip(desired).enumerate() {
        if i % 128 == 0 {
            check()?
        }
        out.push_str(&d[cursor..span.range.start]);
        if changed.peek() == Some(&i) {
            changed.next();
            canonical_to(want, &mut out).map_err(|_| Error("format conversion".into()))?;
            prior = true;
        } else {
            if prior && !span.explicit && span.range.start == cursor {
                out.push(' ')
            }
            out.push_str(&d[span.range.clone()]);
            prior = false;
        }
        cursor = span.range.end;
    }
    out.push_str(&d[cursor..]);
    debug_assert_eq!(out.len(), measure.0);
    Ok((out, rewritten))
}

/// Explicit drawing extension mapping: retained source spans stay in their original order.
/// None entries are new commands. All old spans must occur exactly once.
pub(crate) fn rewrite_drawing(
    d: &str,
    spans: &[CommandSpan],
    desired: &[Op],
    mapping: &[Option<usize>],
) -> Result<String> {
    if desired.len() != mapping.len()
        || mapping.iter().filter_map(|i| *i).collect::<Vec<_>>()
            != (0..spans.len()).collect::<Vec<_>>()
    {
        return Err(Error("invalid drawing source-span mapping".into()));
    }
    let mut state = State::default();
    let mut out = String::new();
    let mut cursor = 0;
    let mut context = None;
    let mut rewritten = false;
    for (want, index) in desired.iter().zip(mapping) {
        if let Some(index) = index {
            let span = &spans[*index];
            out.push_str(&d[cursor..span.range.start]);
            if state.resolve(span.raw).is_ok_and(|op| op == *want)
                && (span.explicit || context == Some(span.raw.command()))
            {
                if rewritten && !span.explicit && span.range.start == cursor {
                    out.push(' ')
                }
                out.push_str(&d[span.range.clone()]);
                rewritten = false;
                if span.explicit {
                    context = Some(match span.raw.command() {
                        b'M' => b'L',
                        b'm' => b'l',
                        c => c,
                    });
                }
            } else {
                out.push_str(&canonical(want));
                context = Some(match want {
                    Op::Move(_) => b'L',
                    _ => canonical(want).as_bytes()[0],
                });
                rewritten = true;
            }
            cursor = span.range.end;
        } else {
            if !out.is_empty() {
                out.push(' ')
            }
            let text = canonical(want);
            context = Some(if matches!(want, Op::Move(_)) {
                b'L'
            } else {
                text.as_bytes()[0]
            });
            out.push_str(&text);
            rewritten = true;
        }
        state.advance(want);
        if out.len() > 1024 * 1024 {
            return Err(Error("drawing path attribute exceeds size limit".into()));
        }
    }
    out.push_str(&d[cursor..]);
    if out.len() > 1024 * 1024 {
        return Err(Error("drawing path attribute exceeds size limit".into()));
    }
    Ok(out)
}
/// Explicit topology remap: retained spans may be removed or reordered. Resolve every
/// reused command against its new context; only matching raw commands survive.
pub(crate) fn rewrite_topology(
    d: &str,
    spans: &[CommandSpan],
    desired: &[Op],
    mapping: &[Option<usize>],
) -> Result<String> {
    let mut seen = std::collections::BTreeSet::new();
    if desired.len() != mapping.len()
        || mapping
            .iter()
            .flatten()
            .any(|i| *i >= spans.len() || !seen.insert(*i))
    {
        return Err(Error("invalid topology source mapping".into()));
    }
    let mut state = State::default();
    let mut context = None;
    let mut out = String::new();
    for (want, index) in desired.iter().zip(mapping) {
        let gap = index.map(|i| {
            let start = if i == 0 { 0 } else { spans[i - 1].range.end };
            &d[start..spans[i].range.start]
        });
        if let Some(gap) = gap.filter(|g| g.chars().all(char::is_whitespace)) {
            out.push_str(gap);
            if !out.is_empty() && !out.ends_with(char::is_whitespace) {
                out.push(' ')
            }
        } else if !out.is_empty() {
            out.push(' ')
        }
        let raw = index.and_then(|i| {
            let span = &spans[i];
            (state.resolve(span.raw).is_ok_and(|op| op == *want)
                && (span.explicit || context == Some(span.raw.command())))
            .then_some(span)
        });
        if let Some(span) = raw {
            out.push_str(&d[span.range.clone()]);
            if span.explicit {
                context = Some(match span.raw.command() {
                    b'M' => b'L',
                    b'm' => b'l',
                    c => c,
                });
            }
        } else {
            let text = canonical(want);
            context = Some(if matches!(want, Op::Move(_)) {
                b'L'
            } else {
                text.as_bytes()[0]
            });
            out.push_str(&text);
        }
        state.advance(want);
        if out.len() > 1024 * 1024 {
            return Err(Error("topology path attribute exceeds size limit".into()));
        }
    }
    if let Some(last) = spans.last() {
        out.push_str(&d[last.range.end..]);
    }
    Ok(out)
}
pub(crate) fn drawing_keys(path: &Path) -> Vec<(u8, u128)> {
    let mut keys = Vec::new();
    for s in &path.subpaths {
        keys.push((0, s.id.0));
        keys.extend(s.segments.iter().map(|seg| (1, seg.id.0)));
        if s.closed && !matches!(s.segments.last().map(|s| &s.kind), Some(SegmentKind::Close)) {
            keys.push((2, s.id.0));
        }
    }
    keys
}
