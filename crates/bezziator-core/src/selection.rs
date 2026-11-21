// SPDX-License-Identifier: GPL-3.0-or-later
//! Selection kinds and source-order pattern/route rules; no document mutation.
use crate::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefKind {
    Object,
    Subpath,
    Segment,
    Anchor,
    Incoming,
    Outgoing,
}
impl RefKind {
    pub fn of(reference: Ref) -> Self {
        match reference {
            Ref::Object(_) => Self::Object,
            Ref::Subpath(..) => Self::Subpath,
            Ref::Segment(..) => Self::Segment,
            Ref::Anchor(..) => Self::Anchor,
            Ref::Handle(_, _, Side::Incoming) => Self::Incoming,
            Ref::Handle(_, _, Side::Outgoing) => Self::Outgoing,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatternTarget {
    Nodes,
    Incoming,
    Outgoing,
}
#[derive(Clone, Debug, PartialEq)]
pub enum SelectionCommand {
    Invert {
        universe: Vec<Ref>,
    },
    SameKind,
    AllKinds {
        kinds: Vec<RefKind>,
    },
    Linked {
        pointed: Ref,
        subtract: bool,
    },
    RouteTo {
        target: Ref,
    },
    ShortestRoute,
    Pattern {
        target: PatternTarget,
        every: usize,
        starting_at: usize,
    },
}
/// Human starting position is one-based; phases beyond N wrap deliberately.
pub fn pattern_matches(ordinal: usize, every: usize, starting_at: usize) -> Result<bool> {
    if every == 0 || starting_at == 0 {
        return Err(Error(
            "Pattern N and Starting At must be positive integers".into(),
        ));
    }
    Ok(ordinal % every == (starting_at - 1) % every)
}
/// Inclusive fewest-edge route; forward/source order wins closed-path ties.
pub fn shortest_route(sub: &Subpath, from: AnchorId, to: AnchorId) -> Option<Vec<AnchorId>> {
    let a = sub.anchors.iter().position(|x| x.id == from)?;
    let b = sub.anchors.iter().position(|x| x.id == to)?;
    let n = sub.anchors.len();
    if !sub.closed {
        return Some(if a <= b {
            sub.anchors[a..=b].iter().map(|a| a.id).collect()
        } else {
            sub.anchors[b..=a].iter().rev().map(|a| a.id).collect()
        });
    }
    let forward = (b + n - a) % n;
    let backward = (a + n - b) % n;
    Some(if forward <= backward {
        (0..=forward).map(|i| sub.anchors[(a + i) % n].id).collect()
    } else {
        (0..=backward)
            .map(|i| sub.anchors[(a + n - i) % n].id)
            .collect()
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_based_patterns_and_invalid_api() {
        assert_eq!(
            (0..7)
                .filter(|i| pattern_matches(*i, 2, 1).unwrap())
                .collect::<Vec<_>>(),
            vec![0, 2, 4, 6]
        );
        assert!(pattern_matches(1, 2, 2).unwrap());
        assert!(pattern_matches(0, 3, 7).unwrap());
        assert!(pattern_matches(0, 0, 1).is_err());
        assert!(pattern_matches(0, 2, 0).is_err());
    }
    #[test]
    fn closed_tie_uses_source_not_id_order() {
        let sub = Subpath {
            id: SubpathId(20),
            closed: true,
            segments: vec![],
            anchors: [9, 2, 7, 3]
                .into_iter()
                .map(|id| Anchor {
                    id: AnchorId(id),
                    point: Point::new(0., 0.).unwrap(),
                    incoming: HandleMode::Free,
                    outgoing: HandleMode::Free,
                    symmetrical: false,
                })
                .collect(),
        };
        assert_eq!(
            shortest_route(&sub, AnchorId(9), AnchorId(7)).unwrap(),
            vec![AnchorId(9), AnchorId(2), AnchorId(7)]
        );
        assert_eq!(
            shortest_route(&sub, AnchorId(9), AnchorId(3)).unwrap(),
            vec![AnchorId(9), AnchorId(3)]
        );
    }
}
