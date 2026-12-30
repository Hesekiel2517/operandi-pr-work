//! Mesh Paint's Tool Properties: every row is there, in order.
use super::mesh_paint_form::mesh_paint_form;
use crate::tool_form::{Item, ToolForm};
use operandi_core::mesh_paint::MeshPaintSettings;

#[test]
fn the_rows_keep_their_order() {
    let mut form = ToolForm::new();
    mesh_paint_form(&mut form, &MeshPaintSettings::default());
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
    "mp_instances",
    "mp_replicas",
    "mp-parent",
    "note",
];
