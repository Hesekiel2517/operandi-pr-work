//! Mesh Paint's Tool Properties: every row is there, in order.
use super::mesh_paint_form::mesh_paint_form;
use crate::form::Kind;
use crate::tool_form::{Item, ToolForm};
use operandi_core::Scene;
use operandi_core::mesh_paint::{GeometrySource, MeshPaintSettings};

#[test]
fn the_rows_keep_their_order() {
    let mut form = ToolForm::new();
    mesh_paint_form(&mut form, &MeshPaintSettings::default(), &Scene::default());
    let rows: Vec<&str> = form
        .items
        .iter()
        .map(|item| match item {
            Item::Field(field) => field.row.key.as_str(),
            Item::Separator => "-",
            Item::Note(_) => "note",
            _ => "other",
        })
        .collect();
    assert_eq!(rows, ROWS);
}

/// The words of row `key` with settings `s`, its label first, and whether it
/// is grey.
fn row(s: &MeshPaintSettings, scene: &Scene, key: &str) -> (Vec<String>, bool) {
    let mut form = ToolForm::new();
    mesh_paint_form(&mut form, s, scene);
    let field = form.field_mut(key).unwrap();
    let Kind::Choice(options) = &field.row.kind else {
        panic!("a dropdown")
    };
    let mut words = vec![field.row.label.to_string()];
    words.extend(options.iter().map(|o| o.to_string()));
    (words, field.disabled_tip.is_some())
}

/// MPS-10, MPS-11: the list is alphabetical and offers the hidden and the
/// painted mesh too; it is only open with its own Geometry Source, and shows
/// the pick while grey (MPS-04).
#[test]
fn the_mesh_row_lists_the_meshes_in_alphabetical_order() {
    let mut e = operandi_core::Editor::default();
    let mut ids = Vec::new();
    for name in ["pebble", "Rock", "Moss"] {
        e.dispatch(operandi_core::Command::InsertUnit {
            tool: operandi_core::Tool::Box,
            destination: operandi_core::UnitDestination::NewMesh,
        })
        .unwrap();
        let id = e.scene.selection.item.unwrap();
        e.scene.item_mut(id).unwrap().name = name.into();
        ids.push(id);
    }
    e.scene.item_mut(ids[0]).unwrap().visible = false;
    let mut s = MeshPaintSettings {
        source: GeometrySource::SpecificMesh,
        source_mesh: Some(ids[1]),
        ..Default::default()
    };
    let (words, grey) = row(&s, &e.scene, "mp-source-mesh");
    assert_eq!(words, ["Mesh Item", "(none)", "Moss", "pebble", "Rock"]);
    assert!(!grey);
    s.source = GeometrySource::RandomLayer;
    let (words, grey) = row(&s, &e.scene, "mp-source-mesh");
    assert_eq!(words, ["Mesh Item", "(none)", "Rock"]);
    assert!(grey);
}

/// MPS-01, MPS-04: each variant's own words.
#[test]
fn each_variant_has_its_own_words() {
    let words = |instances, replicas| {
        let s = MeshPaintSettings {
            instances,
            replicas,
            ..Default::default()
        };
        let scene = Scene::default();
        let source = row(&s, &scene, "mp-source").0;
        [
            row(&s, &scene, "mp-source-mesh").0[0].clone(),
            source[1].clone(),
            source[2].clone(),
            source[3].clone(),
        ]
    };
    assert_eq!(
        words(false, false),
        ["Mesh Item", "Active Meshes", "Specific Mesh", "All BG"]
    );
    assert_eq!(
        words(true, false),
        ["Item", "Active Items", "Specific Item", "All BG"]
    );
    assert_eq!(
        words(false, true),
        ["Item", "Active Item", "Specific Item", "All BG Meshes"]
    );
    let s = MeshPaintSettings {
        replicas: true,
        ..Default::default()
    };
    let source = row(&s, &Scene::default(), "mp-source").0;
    assert!(!source.contains(&"Random BG".to_string()), "{source:?}");
}

const ROWS: &[&str] = &[
    "mp-mode",
    "mp_brush_size",
    "mp_density",
    "-",
    "mp-size-mode",
    "mp_size0",
    "mp_size1",
    "mp_size2",
    "mp_scale_increment",
    "-",
    "mp-rotation-mode",
    "mp_rotation0",
    "mp_rotation1",
    "mp_rotation2",
    "mp_rotation_snap",
    "mp_snap_angle",
    "mp_offset",
    "-",
    "mp-param1",
    "mp-effect1",
    "mp-param2",
    "mp-effect2",
    "-",
    "mp_linear",
    "mp_array_x",
    "mp_array_y",
    "mp_radial",
    "-",
    "mp_3d",
    "mp-source",
    "mp-source-mesh",
    "mp-source-group",
    "mp_instances",
    "mp_replicas",
    "mp-parent",
    "note",
];
