//! The Vertex Maps panel (#147): the list by kind, selecting, renaming
//! and deleting maps, and closed groups.
use crate::tests::{draw, pointer};
use crate::tree_list::{ClickHow, TreeEvent};
use crate::vertex_maps_ui::{Entry, VertexMapsPanel, entries};
use crate::*;
use operandi_core::statistics::MapKind;
use operandi_core::uv_maps::{UvMapEdit, current_map};
use std::collections::BTreeSet;

const SIZE: Vec2 = vec2(1440., 1000.);

/// A cube with two weight maps (Mask, Bend) and two UV maps (Iris and
/// the cube's own), the Vertex Maps panel in front of the upper group.
fn app(ctx: &Context) -> Operandi {
    theme::install(ctx);
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    let i = a
        .editor
        .scene
        .item_index(a.editor.scene.selection.item.unwrap())
        .unwrap();
    a.editor.scene.items[i].mesh = operandi_core::cube_geometry(DVec3::ZERO, DVec3::ONE)
        .unwrap()
        .into();
    for name in ["Mask", "Bend"] {
        a.run(Command::NewWeightMap {
            name: name.into(),
            value: Some(0.5),
        });
    }
    a.run(Command::UvMap(UvMapEdit::New(Some("Iris".into()))));
    a.upper_frame.add(panel_registry::PanelKind::VertexMaps);
    a
}

fn mesh(a: &Operandi) -> &operandi_core::Mesh {
    &a.editor.scene.active().unwrap().mesh
}

fn list(a: &Operandi) -> Vec<Entry> {
    entries(Some(mesh(a)), &a.vertex_maps.closed)
}

fn key_of(a: &Operandi, entry: &Entry) -> usize {
    list(a).iter().position(|e| e == entry).unwrap()
}

#[test]
fn lists_maps_by_kind_in_name_order_and_closed_groups_hide_theirs() {
    let ctx = Context::default();
    let a = app(&ctx);
    let all = list(&a);
    let weights: Vec<&Entry> = all
        .iter()
        .skip_while(|e| **e != Entry::Group(MapKind::Weight))
        .skip(1)
        .take_while(|e| matches!(e, Entry::Map(MapKind::Weight, _)))
        .collect();
    assert_eq!(
        weights,
        [
            &Entry::Map(MapKind::Weight, "Bend".into()),
            &Entry::Map(MapKind::Weight, "Mask".into())
        ]
    );
    assert!(all.contains(&Entry::Group(MapKind::Uv)));
    assert!(all.contains(&Entry::Map(MapKind::Uv, "Iris".into())));
    // Weight comes before UV (MapKind::ALL), and a kind with no maps
    // has no group.
    let at = |e: Entry| all.iter().position(|x| *x == e).unwrap();
    assert!(at(Entry::Group(MapKind::Weight)) < at(Entry::Group(MapKind::Uv)));
    assert!(!all.contains(&Entry::Group(MapKind::Morph)));
    let closed = BTreeSet::from([MapKind::Weight]);
    let shut = entries(Some(mesh(&a)), &closed);
    assert!(shut.contains(&Entry::Group(MapKind::Weight)));
    assert!(
        !shut
            .iter()
            .any(|e| matches!(e, Entry::Map(MapKind::Weight, _)))
    );
    assert!(entries(None, &BTreeSet::new()).is_empty());
}

#[test]
fn a_click_selects_the_weight_map_or_the_uv_map() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    for _ in 0..3 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    let bend = key_of(&a, &Entry::Map(MapKind::Weight, "Bend".into()));
    let at = a
        .vertex_maps
        .tree
        .rects
        .iter()
        .find(|(k, _)| *k == bend)
        .expect("the Bend row is drawn")
        .1
        .center();
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![
            pointer(at, true, Modifiers::NONE),
            pointer(at, false, Modifiers::NONE),
        ],
    );
    assert_eq!(
        a.editor.selected_weight_map.as_deref(),
        Some("Bend"),
        "{}",
        a.status
    );
    // A UV map becomes the current UV map.
    let list = list(&a);
    let iris = key_of(&a, &Entry::Map(MapKind::Uv, "Iris".into()));
    let mut panel = std::mem::take(&mut a.vertex_maps);
    a.vertex_maps_event(
        &mut panel,
        &list,
        TreeEvent::Click {
            key: iris,
            how: ClickHow::Only,
        },
    );
    a.vertex_maps = panel;
    assert_eq!(current_map(mesh(&a)).as_deref(), Some("Iris"));
    assert_eq!(a.vertex_maps.picked, vec![(MapKind::Uv, "Iris".to_owned())]);
}

#[test]
fn rename_and_delete_run_the_statistics_commands_one_undo_step_each() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    let list = list(&a);
    let mask = key_of(&a, &Entry::Map(MapKind::Weight, "Mask".into()));
    let steps = a.editor.history.undo.len();
    let mut panel = VertexMapsPanel::default();
    a.vertex_maps_event(
        &mut panel,
        &list,
        TreeEvent::Rename {
            key: mask,
            name: "Falloff".into(),
        },
    );
    let names = operandi_core::statistics::map_names(mesh(&a));
    assert!(
        names.contains(&(MapKind::Weight, "Falloff".into())),
        "{}",
        a.status
    );
    assert!(!names.contains(&(MapKind::Weight, "Mask".into())));
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    a.execute("operandi.statistics.delete row:{vertices.map:weight:Falloff}");
    let names = operandi_core::statistics::map_names(mesh(&a));
    assert!(!names.iter().any(|(_, n)| n == "Falloff"), "{}", a.status);
    a.run(Command::Undo);
    a.run(Command::Undo);
    let names = operandi_core::statistics::map_names(mesh(&a));
    assert!(names.contains(&(MapKind::Weight, "Mask".into())));
}

#[test]
fn the_disclosure_closes_and_opens_a_kind() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    let list = list(&a);
    let group = key_of(&a, &Entry::Group(MapKind::Weight));
    let mut panel = VertexMapsPanel::default();
    let event = || TreeEvent::Disclosure {
        key: group,
        subtree: false,
    };
    a.vertex_maps_event(&mut panel, &list, event());
    assert!(panel.closed.contains(&MapKind::Weight));
    a.vertex_maps_event(&mut panel, &list, event());
    assert!(panel.closed.is_empty());
}
