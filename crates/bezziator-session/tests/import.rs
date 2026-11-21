// SPDX-License-Identifier: GPL-3.0-or-later
use bezziator_core::*;
use bezziator_session::*;
use bezziator_svg::*;
use std::collections::BTreeSet;
fn incoming() -> SvgDocument {
    SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='100' height='80'><defs><linearGradient id='g'><stop offset='0' stop-color='red'/><stop offset='1' stop-color='blue'/></linearGradient></defs><g transform='translate(2 3)'><path fill='url(#g)' d='M10 10H30V30H10Z'/><path fill='none' stroke='black' d='M40 20C45 10 55 10 60 20'/></g></svg>")).unwrap()
}
fn session() -> Session {
    Session::new(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='200' height='160'><path id='original' d='M10 10L30 30'/></svg>")).unwrap())
}
#[test]
fn import_selects_all_new_objects_adds_scope_focus_one_history_and_exact_undo_redo_checkpoint() {
    let mut s = session();
    let id = s.document().objects()[0].id;
    s.set_selection(Selection {
        selected: BTreeSet::from([Ref::Object(id)]),
        active: Some(Ref::Object(id)),
        edit_scope: BTreeSet::from([id]),
    })
    .unwrap();
    s.set_edit_mode(true).unwrap();
    let sub = s.document().objects()[0].path.as_ref().unwrap().subpaths[0].id;
    s.set_selection(Selection {
        selected: BTreeSet::from([Ref::Subpath(id, sub)]),
        active: Some(Ref::Subpath(id, sub)),
        edit_scope: BTreeSet::from([id]),
    })
    .unwrap();
    s.apply_visibility(VisibilityCommand::ToggleFocus, &BTreeSet::from([id]))
        .unwrap();
    let source = s.document().source().to_string();
    let sel = s.selection().clone();
    let ticket = s.save_snapshot().unwrap();
    s.mark_saved(&ticket).unwrap();
    assert_eq!(s.import_svg(&incoming()).unwrap(), 2);
    assert_eq!(s.history_len(), 1);
    assert_eq!(s.selection().selected.len(), 2);
    let new = s.selection().selected.clone();
    assert!(new.iter().all(|r| r.object() != id
        && s.selection().edit_scope.contains(&r.object())
        && s.is_ref_visible(*r)));
    for r in &new {
        let path = s
            .document()
            .object(r.object())
            .unwrap()
            .path
            .as_ref()
            .unwrap();
        for a in path.subpaths.iter().flat_map(|sub| &sub.anchors) {
            assert!(s.is_ref_visible(Ref::Anchor(r.object(), a.id)));
        }
    }
    let after = s.document().source().to_string();
    let selected = s.selection().clone();
    assert!(s.is_dirty());
    s.undo();
    assert_eq!(s.document().source(), source);
    assert_eq!(s.selection(), &sel);
    assert!(!s.is_dirty());
    s.redo();
    assert_eq!(s.document().source(), after);
    assert_eq!(s.selection(), &selected);
    let saved = s.save_snapshot().unwrap();
    s.mark_saved(&saved).unwrap();
    s.undo();
    assert!(s.is_dirty());
    s.redo();
    assert!(!s.is_dirty());
    let reopened = SvgDocument::parse(s.document().source()).unwrap();
    for r in &new {
        assert_eq!(
            reopened.object(r.object()).unwrap().path,
            s.document().object(r.object()).unwrap().path
        );
    }
}
#[test]
fn rejected_import_or_active_operation_keeps_all_state_and_redo() {
    let mut s = session();
    s.import_svg(&incoming()).unwrap();
    s.undo();
    let source = s.document().source().to_string();
    let selection = s.selection().clone();
    let revision = s.revision();
    let bad = SvgDocument::parse(format!(
        "<svg xmlns='{SVG_NS}'><style>path{{fill:red}}</style><path d='M10 10L30 30'/></svg>"
    ))
    .unwrap();
    assert!(s.import_svg(&bad).is_err());
    assert_eq!(s.document().source(), source);
    assert_eq!(s.selection(), &selection);
    assert_eq!(s.revision(), revision);
    assert!(s.can_redo());
    let id = s.document().objects()[0].id;
    s.set_selection(Selection {
        selected: BTreeSet::from([Ref::Object(id)]),
        active: None,
        ..Default::default()
    })
    .unwrap();
    s.begin_transform().unwrap();
    assert!(s.import_svg(&incoming()).is_err());
    assert!(s.cancel());
    assert_eq!(s.document().source(), source);
    assert!(s.can_redo());
}
