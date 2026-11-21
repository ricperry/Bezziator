// SPDX-License-Identifier: GPL-3.0-or-later
use bezziator_core::*;
use bezziator_session::*;
use bezziator_svg::*;
use std::collections::BTreeSet;
const CHAIN: &str = "M0 0 C10 0 20 0 30 0 C40 0 50 0 60 0";
fn doc(body: &str) -> SvgDocument {
    SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' xmlns:f='urn:test' width='600' height='400'>{body}<f:payload data-keep='exact'>opaque &amp; retained</f:payload></svg>")).unwrap()
}
fn session(d: SvgDocument) -> Session {
    let mut s = Session::new(d);
    s.set_edit_mode(true).unwrap();
    s
}
fn handle(s: &Session, object: usize, anchor: usize, side: Side) -> Ref {
    let o = &s.document().objects()[object];
    Ref::Handle(
        o.id,
        o.path.as_ref().unwrap().subpaths[0].anchors[anchor].id,
        side,
    )
}
fn select(s: &mut Session, refs: Vec<Ref>, active: Option<Ref>) {
    let scope = refs
        .iter()
        .filter_map(|r| matches!(r, Ref::Handle(..)).then_some(r.object()))
        .collect();
    s.set_selection(Selection {
        selected: refs.into_iter().collect(),
        active,
        edit_scope: scope,
    })
    .unwrap()
}
fn ray(s: &Session, r: Ref) -> (f64, f64) {
    let Ref::Handle(id, a, side) = r else {
        panic!()
    };
    let o = s.document().object(id).unwrap();
    let p = o.path.as_ref().unwrap();
    let anchor = p.anchor(a).unwrap().point;
    let control = handles::handle(p, a, side).unwrap();
    let r = o
        .local_to_document
        .vector(Vector::new(control.x - anchor.x, control.y - anchor.y).unwrap())
        .unwrap();
    (r.x, r.y)
}
fn near(a: f64, b: f64) {
    assert!(
        (a - b).abs() < 1e-10 * (a.abs().max(b.abs()).max(1.)),
        "{a} != {b}"
    )
}
fn assert_topology(s: &Session, before: &SvgDocument) {
    for (a, b) in before.objects().iter().zip(s.document().objects()) {
        let (a, b) = (a.path.as_ref().unwrap(), b.path.as_ref().unwrap());
        for (a, b) in a.subpaths.iter().zip(&b.subpaths) {
            assert_eq!(a.id, b.id);
            assert_eq!(a.closed, b.closed);
            for (a, b) in a.anchors.iter().zip(&b.anchors) {
                assert_eq!(a.id, b.id);
                assert_eq!(a.point, b.point)
            }
            for (a, b) in a.segments.iter().zip(&b.segments) {
                assert_eq!((a.id, a.start, a.end), (b.id, b.start, b.end))
            }
        }
    }
}
fn modes(incoming: HandleMode, outgoing: HandleMode, symmetrical: bool) -> Session {
    let d = doc(&format!("<path id='modes' d='{CHAIN}'/>"));
    let o = &d.objects()[0];
    let mut p = o.path.clone().unwrap();
    let a = &mut p.subpaths[0].anchors[1];
    a.incoming = incoming;
    a.outgoing = outgoing;
    a.symmetrical = symmetrical;
    handles::regenerate(&mut p, &Default::default()).unwrap();
    session(d.author_geometry(o.id, &p).unwrap())
}
#[test]
fn matches_across_transforms_preserve_driver_targets_topology_and_one_history() {
    let d = doc(
        "<g transform='translate(100 70) rotate(30) scale(2 3)'><path id='driver' d='M0 0C10 0 20 0 30 0'/></g><g transform='translate(300 40) matrix(-1 .5 .3 2 0 0)'><path id='target' fill-rule='evenodd' d='M0 0C0 4 8 5 12 6'/></g>",
    );
    let mut s = session(d);
    let active = handle(&s, 0, 0, Side::Outgoing);
    let target = handle(&s, 1, 1, Side::Incoming);
    let Ref::Handle(id, a, _) = target else {
        panic!()
    };
    select(
        &mut s,
        vec![target, active, Ref::Anchor(id, a), Ref::Object(id)],
        Some(active),
    );
    let before = s.document().clone();
    let selection = s.selection().clone();
    let t = ray(&s, target);
    let driver = ray(&s, active);
    let length = t.0.hypot(t.1);
    assert!(s.apply_handle_utility(HandleUtility::MatchAngle).unwrap());
    let now = ray(&s, target);
    near(now.0.hypot(now.1), length);
    near(now.0 / length, driver.0 / driver.0.hypot(driver.1));
    near(now.1 / length, driver.1 / driver.0.hypot(driver.1));
    assert_eq!(ray(&s, active), driver);
    assert_eq!(s.document().objects()[0], before.objects()[0]);
    assert_eq!(s.selection(), &selection);
    assert_topology(&s, &before);
    assert_eq!(s.history_len(), 1);
    let after_angle = s.document().clone();
    assert!(!s.apply_handle_utility(HandleUtility::MatchAngle).unwrap());
    assert_eq!(s.document(), &after_angle);
    assert_eq!(s.history_len(), 1);
    assert!(s.apply_handle_utility(HandleUtility::MatchLength).unwrap());
    near(
        ray(&s, target).0.hypot(ray(&s, target).1),
        driver.0.hypot(driver.1),
    );
    let after = s.document().clone();
    assert!(!s.apply_handle_utility(HandleUtility::MatchLength).unwrap());
    assert_eq!(s.document(), &after);
    assert_eq!(s.history_len(), 2);
    assert!(
        s.document()
            .source()
            .contains("<f:payload data-keep='exact'>opaque &amp; retained</f:payload>")
    );
    assert!(s.document().source().contains("fill-rule='evenodd'"));
    let saved = s.save_snapshot().unwrap();
    s.mark_saved(&saved).unwrap();
    s.undo();
    s.undo();
    assert_eq!(s.document(), &before);
    assert_eq!(s.selection(), &selection);
    s.redo();
    s.redo();
    assert_eq!(s.document(), &after);
    assert!(!s.is_dirty());
}
#[test]
fn rotate_positive_fifteen_in_document_space_preserves_free_opposites() {
    let mut s = session(doc(&format!(
        "<g transform='matrix(-2 .3 .4 3 40 50)'><path d='{CHAIN}'/></g><path transform='rotate(70)' d='{CHAIN}'/>"
    )));
    let a = handle(&s, 0, 1, Side::Incoming);
    let b = handle(&s, 1, 1, Side::Outgoing);
    select(&mut s, vec![a, b], None);
    let before = s.document().clone();
    let rays = [ray(&s, a), ray(&s, b)];
    assert!(s.apply_handle_utility(HandleUtility::Rotate15).unwrap());
    let (sin, cos) = 15_f64.to_radians().sin_cos();
    for (r, old) in [a, b].into_iter().zip(rays) {
        let new = ray(&s, r);
        near(new.0, cos * old.0 - sin * old.1);
        near(new.1, sin * old.0 + cos * old.1);
        near(new.0.hypot(new.1), old.0.hypot(old.1));
        let Ref::Handle(id, anchor, side) = r else {
            panic!()
        };
        let opposite = if side == Side::Incoming {
            Side::Outgoing
        } else {
            Side::Incoming
        };
        assert_eq!(
            handles::handle(
                before.object(id).unwrap().path.as_ref().unwrap(),
                anchor,
                opposite
            ),
            handles::handle(
                s.document().object(id).unwrap().path.as_ref().unwrap(),
                anchor,
                opposite
            )
        );
    }
    assert_topology(&s, &before);
    assert_eq!(s.history_len(), 1);
    s.undo();
    assert_eq!(s.document(), &before);
}
#[test]
fn zero_rays_and_semantic_noops_preserve_source_and_modes() {
    let mut s = session(doc(
        "<path d='M0 0C0 0 20 0 30 0'/><path d='M50 0C50 10 70 0 80 0'/>",
    ));
    let zero = handle(&s, 0, 0, Side::Outgoing);
    let nonzero = handle(&s, 1, 0, Side::Outgoing);
    select(&mut s, vec![zero, nonzero], Some(zero));
    let before = s.document().clone();
    assert!(s.apply_handle_utility(HandleUtility::MatchAngle).is_err());
    assert_eq!(s.document(), &before);
    select(&mut s, vec![zero, nonzero], Some(nonzero));
    assert!(!s.apply_handle_utility(HandleUtility::MatchAngle).unwrap());
    assert_eq!(s.document(), &before);
    assert!(s.apply_handle_utility(HandleUtility::MatchLength).is_err());
    assert_eq!(s.document(), &before);
    select(&mut s, vec![zero], None);
    assert!(!s.apply_handle_utility(HandleUtility::Rotate15).unwrap());
    assert_eq!(s.document(), &before);
    assert_eq!(s.history_len(), 0);
    select(&mut s, vec![zero, nonzero], Some(zero));
    assert!(s.apply_handle_utility(HandleUtility::MatchLength).unwrap());
    assert_eq!(ray(&s, nonzero), (0., 0.));
    s.undo();
    assert_eq!(s.document(), &before);
    let mut s = modes(HandleMode::Automatic, HandleMode::Vector, false);
    let driver = handle(&s, 0, 1, Side::Outgoing);
    select(&mut s, vec![driver], Some(driver));
    let before = s.document().clone();
    assert!(!s.apply_handle_utility(HandleUtility::MatchAngle).unwrap());
    assert!(!s.apply_handle_utility(HandleUtility::MatchLength).unwrap());
    assert_eq!(s.document(), &before);
    assert_eq!(s.history_len(), 0);
}
#[test]
fn generated_modes_pair_conflicts_and_deterministic_drivers() {
    let mut s = modes(HandleMode::Automatic, HandleMode::Automatic, false);
    let out = handle(&s, 0, 1, Side::Outgoing);
    let incoming = handle(&s, 0, 1, Side::Incoming);
    select(&mut s, vec![out], Some(out));
    let old = ray(&s, incoming);
    assert!(s.apply_handle_utility(HandleUtility::Rotate15).unwrap());
    let anchor = &s.document().objects()[0].path.as_ref().unwrap().subpaths[0].anchors[1];
    assert_eq!(
        (anchor.incoming, anchor.outgoing),
        (HandleMode::Aligned, HandleMode::Aligned)
    );
    assert_ne!(ray(&s, incoming), old);
    let mut s = modes(HandleMode::Vector, HandleMode::Aligned, false);
    let out = handle(&s, 0, 1, Side::Outgoing);
    select(&mut s, vec![out], Some(out));
    let before = s.document().clone();
    assert!(
        s.apply_handle_utility(HandleUtility::Rotate15)
            .unwrap_err()
            .0
            .contains("constraints")
    );
    assert_eq!(s.document(), &before);
    assert_eq!(s.history_len(), 0);
    let incoming = handle(&s, 0, 1, Side::Incoming);
    select(&mut s, vec![incoming], None);
    assert!(s.apply_handle_utility(HandleUtility::Rotate15).unwrap());
    let anchor = &s.document().objects()[0].path.as_ref().unwrap().subpaths[0].anchors[1];
    assert_eq!(anchor.incoming, HandleMode::Free);
    assert_eq!(anchor.outgoing, HandleMode::Aligned);
    for sym in [false, true] {
        let mut s = modes(HandleMode::Aligned, HandleMode::Aligned, sym);
        let incoming = handle(&s, 0, 1, Side::Incoming);
        let out = handle(&s, 0, 1, Side::Outgoing);
        select(&mut s, vec![out, incoming], Some(out));
        let before = s.document().clone();
        assert!(s.apply_handle_utility(HandleUtility::MatchAngle).is_err());
        assert_eq!(s.document(), &before);
        assert!(s.apply_handle_utility(HandleUtility::Rotate15).unwrap());
        near(ray(&s, incoming).0, -ray(&s, out).0);
        near(ray(&s, incoming).1, -ray(&s, out).1);
        assert_eq!(s.history_len(), 1);
        s.undo();
        assert_eq!(s.document(), &before);
    }
}
#[test]
fn missing_active_absent_outofscope_guarded_and_numeric_errors_are_atomic() {
    let mut s = session(doc(&format!(
        "<path d='{CHAIN}'/><path d='M0 0 C1 1 2 2 3 3'/>"
    )));
    let h = handle(&s, 0, 1, Side::Outgoing);
    let other = handle(&s, 1, 0, Side::Outgoing);
    select(&mut s, vec![h], Some(other));
    assert!(s.apply_handle_utility(HandleUtility::MatchAngle).is_err());
    assert!(s.apply_handle_utility(HandleUtility::MatchLength).is_err());
    let before = s.document().clone();
    s.set_selection(Selection {
        selected: BTreeSet::from([h]),
        active: Some(h),
        edit_scope: BTreeSet::new(),
    })
    .unwrap();
    assert!(s.apply_handle_utility(HandleUtility::Rotate15).is_err());
    let absent = handle(&s, 0, 0, Side::Incoming);
    select(&mut s, vec![h, absent], Some(h));
    assert!(s.apply_handle_utility(HandleUtility::Rotate15).is_err());
    assert!(
        s.set_selection(Selection {
            selected: BTreeSet::from([Ref::Handle(
                h.object(),
                AnchorId(u128::MAX),
                Side::Outgoing
            )]),
            ..Selection::default()
        })
        .is_err()
    );
    assert_eq!(s.document(), &before);
    assert_eq!(s.history_len(), 0);
    let mut s = session(doc(&format!(
        "<path d='{CHAIN}'/><path d='M0 0&#32;C1 1 2 2 3 3'/>"
    )));
    let a = handle(&s, 0, 1, Side::Outgoing);
    let b = handle(&s, 1, 0, Side::Outgoing);
    select(&mut s, vec![a, b], Some(a));
    let before = s.document().clone();
    assert!(s.apply_handle_utility(HandleUtility::Rotate15).is_err());
    assert_eq!(s.document(), &before);
    assert_eq!(s.history_len(), 0);
    let mut s = session(doc(&format!(
        "<path transform='translate(1e20)' d='{CHAIN}'/>"
    )));
    let h = handle(&s, 0, 1, Side::Outgoing);
    select(&mut s, vec![h], None);
    let before = s.document().clone();
    assert!(s.apply_handle_utility(HandleUtility::Rotate15).is_err());
    assert_eq!(s.document(), &before);
    assert!(!s.is_dirty());
}
