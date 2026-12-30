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

/// The mesh list offers every mesh but the one being painted on, hidden ones
/// too, and is only open with its own Geometry Source.
#[test]
fn the_mesh_row_lists_the_other_meshes() {
    let mut e = operandi_core::Editor::default();
    let mut ids = Vec::new();
    for _ in 0..3 {
        e.dispatch(operandi_core::Command::InsertUnit {
            tool: operandi_core::Tool::Box,
            destination: operandi_core::UnitDestination::NewMesh,
        })
        .unwrap();
        ids.push(e.scene.selection.item.unwrap());
    }
    e.scene.item_mut(ids[0]).unwrap().visible = false;
    let offered = |source| {
        let mut form = ToolForm::new();
        let s = MeshPaintSettings {
            source,
            ..Default::default()
        };
        mesh_paint_form(&mut form, &s, &e.scene);
        let field = form.field_mut("mp-source-mesh").unwrap();
        let Kind::Choice(options) = &field.row.kind else {
            panic!("a dropdown")
        };
        (options.len(), field.disabled_tip.is_some())
    };
    assert_eq!(offered(GeometrySource::SpecificMesh), (3, false));
    assert_eq!(offered(GeometrySource::RandomLayer), (1, true));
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
