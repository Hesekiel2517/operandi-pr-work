//! Mesh Paint's Tool Properties (missing-tools-g6 G6-MESH-PAINT v1), one
//! function per group of rows. The tool itself is in mesh_paint_ui.rs.
use crate::create_utility::Utility;
use crate::form::Unit;
use crate::tool_form::{self as tf, Field, ToolForm};
use operandi_core::Scene;
use operandi_core::duplicate_items::ParentMode;
use operandi_core::mesh_paint::{
    GeometrySource, MeshPaintSettings, PaintEffect, PaintMode, PaintParameter, RotationMode,
    SizeMode,
};

/// Mesh Paint's Tool Properties (the spec's settings).
pub(crate) fn mesh_paint_form(f: &mut ToolForm<Utility>, s: &MeshPaintSettings, scene: &Scene) {
    brush_rows(f);
    f.separator();
    size_rows(f);
    f.separator();
    rotation_rows(f, s);
    f.separator();
    parameter_rows(f);
    f.separator();
    count_rows(f);
    f.separator();
    source_rows(f, s, scene);
    copy_rows(f, s);
    f.note(mode_note(s.mode));
}

/// The settings a row shows.
fn read(u: &Utility) -> MeshPaintSettings {
    match u {
        Utility::MeshPaint(s) => *s,
        _ => MeshPaintSettings::default(),
    }
}

/// Changes one setting.
fn edit(u: &mut Utility, change: impl FnOnce(&mut MeshPaintSettings)) {
    if let Utility::MeshPaint(s) = u {
        change(s);
    }
}

/// A whole number of copies.
fn copy_count(v: f64, what: &str) -> std::result::Result<u32, String> {
    if v.fract() != 0. || !(1. ..=1000.).contains(&v) {
        return Err(format!("{what} must be a whole number from 1 to 1000"));
    }
    Ok(v as u32)
}

/// Paint Mode and the brush.
fn brush_rows(f: &mut ToolForm<Utility>) {
    f.field(tf::choice(
        "mp-mode",
        "Paint Mode",
        &[
            (PaintMode::Slide, "Slide"),
            (PaintMode::Strokes, "Strokes"),
            (PaintMode::Drop, "Drop"),
            (PaintMode::DropNoScale, "Drop (no Scale)"),
            (PaintMode::Linear, "Linear"),
            (PaintMode::Array, "Array"),
            (PaintMode::Radial, "Radial"),
        ],
        |u: &Utility| read(u).mode,
        |u, m| edit(u, |s| s.mode = m),
    ))
    .field(tf::number(
        "mp_brush_size",
        "Brush Size",
        Unit::Suffix(" px"),
        |u: &Utility| read(u).brush_size,
        |u, v| {
            if v.is_nan() || v <= 0. {
                return Err("Brush Size must be more than 0".into());
            }
            edit(u, |s| s.brush_size = v);
            Ok(())
        },
    ))
    .field(tf::number(
        "mp_density",
        "Brush Density",
        Unit::Percent,
        |u: &Utility| read(u).brush_density,
        |u, v| {
            if !(0. ..=100.).contains(&v) {
                return Err("Brush Density is 0 to 100 %".into());
            }
            edit(u, |s| s.brush_density = v);
            Ok(())
        },
    ));
}

/// How big each copy is (MP-11).
fn size_rows(f: &mut ToolForm<Utility>) {
    f.field(tf::choice(
        "mp-size-mode",
        "Size Mode",
        &[
            (SizeMode::Uniform, "Uniform"),
            (SizeMode::Adaptive, "Adaptive"),
            (SizeMode::Random, "Random"),
            (SizeMode::AdaptiveRandom, "Adaptive + Random"),
            (SizeMode::Locked, "Locked"),
        ],
        |u: &Utility| read(u).size_mode,
        |u, m| edit(u, |s| s.size_mode = m),
    ))
    .fields_from(tf::vector(
        "mp_size",
        "Size",
        Unit::Percent,
        |u: &Utility| read(u).size,
        |u, a, v| {
            edit(u, |s| s.size[a] = v);
            Ok(())
        },
    ))
    .field(tf::number(
        "mp_scale_increment",
        "Scale Increment",
        Unit::Percent,
        |u: &Utility| read(u).scale_increment,
        |u, v| {
            edit(u, |s| s.scale_increment = v.max(0.));
            Ok(())
        },
    ));
}

/// How each copy is turned and lifted (MP-09, MP-10).
fn rotation_rows(f: &mut ToolForm<Utility>, s: &MeshPaintSettings) {
    f.field(tf::choice(
        "mp-rotation-mode",
        "Rotation Mode",
        &[
            (RotationMode::Uniform, "Uniform"),
            (RotationMode::SurfaceAlign, "Surface Align"),
            (RotationMode::Random, "Random"),
            (RotationMode::SurfaceAlignRandom, "Surface Align + Random"),
            (RotationMode::SurfaceAlignTablet, "Surface Align + Tablet"),
            (
                RotationMode::SurfaceAlignTabletNoPitch,
                "Surface Align + Tablet (no Pitch)",
            ),
            (RotationMode::ScreenAlignTablet, "Screen Align + Tablet"),
            (
                RotationMode::ScreenAlignTabletNoPitch,
                "Screen Align + Tablet (no Pitch)",
            ),
        ],
        |u: &Utility| read(u).rotation_mode,
        |u, m| edit(u, |s| s.rotation_mode = m),
    ))
    .fields_from(tf::vector(
        "mp_rotation",
        "Rotation",
        Unit::Angle,
        |u: &Utility| read(u).rotation,
        |u, a, v| {
            edit(u, |s| s.rotation[a] = v);
            Ok(())
        },
    ))
    .field(tf::check(
        "mp_rotation_snap",
        "Rotation Snapping",
        |u: &Utility| read(u).rotation_snap,
        |u, on| edit(u, |s| s.rotation_snap = on),
    ))
    .field(
        tf::number(
            "mp_snap_angle",
            "Angle",
            Unit::Angle,
            |u: &Utility| read(u).snap_angle,
            |u, v| {
                if v.is_nan() || v <= 0. {
                    return Err("Angle must be more than 0°".into());
                }
                edit(u, |s| s.snap_angle = v);
                Ok(())
            },
        )
        .enabled_if(s.rotation_snap, "Turn Rotation Snapping on first"),
    )
    .field(tf::number(
        "mp_offset",
        "Offset",
        Unit::Distance,
        |u: &Utility| read(u).offset,
        |u, v| {
            edit(u, |s| s.offset = v);
            Ok(())
        },
    ));
}

/// What changes the copies along the way (MP-12).
fn parameter_rows(f: &mut ToolForm<Utility>) {
    let parameters = [
        (PaintParameter::Falloff, "Falloff"),
        (PaintParameter::Pressure, "Pressure"),
        (PaintParameter::Slope, "Slope"),
        (PaintParameter::Altitude, "Altitude"),
        (PaintParameter::InverseSlope, "1.0 − Slope"),
        (PaintParameter::InverseAltitude, "1.0 − Altitude"),
    ];
    let effects = [
        (PaintEffect::None, "(none)"),
        (PaintEffect::Density, "Density"),
        (PaintEffect::Size, "Size"),
        (PaintEffect::Rotation, "Rotation"),
        (PaintEffect::SizeDensity, "Size + Density"),
    ];
    f.field(tf::choice(
        "mp-param1",
        "Parameter 1",
        &parameters,
        |u: &Utility| read(u).parameter1.0,
        |u, p| edit(u, |s| s.parameter1.0 = p),
    ))
    .field(tf::choice(
        "mp-effect1",
        "Effect 1",
        &effects,
        |u: &Utility| read(u).parameter1.1,
        |u, e| edit(u, |s| s.parameter1.1 = e),
    ))
    .field(tf::choice(
        "mp-param2",
        "Parameter 2",
        &parameters,
        |u: &Utility| read(u).parameter2.0,
        |u, p| edit(u, |s| s.parameter2.0 = p),
    ))
    .field(tf::choice(
        "mp-effect2",
        "Effect 2",
        &effects,
        |u: &Utility| read(u).parameter2.1,
        |u, e| edit(u, |s| s.parameter2.1 = e),
    ));
}

/// How many copies Linear, Array and Radial place.
fn count_rows(f: &mut ToolForm<Utility>) {
    f.field(tf::number(
        "mp_linear",
        "Linear Count",
        Unit::Count,
        |u: &Utility| f64::from(read(u).linear_count),
        |u, v| {
            let n = copy_count(v, "Linear Count")?;
            edit(u, |s| s.linear_count = n);
            Ok(())
        },
    ))
    .field(tf::number(
        "mp_array_x",
        "Array Count X",
        Unit::Count,
        |u: &Utility| f64::from(read(u).array_count[0]),
        |u, v| {
            let n = copy_count(v, "Array Count X")?;
            edit(u, |s| s.array_count[0] = n);
            Ok(())
        },
    ))
    .field(tf::number(
        "mp_array_y",
        "Array Count Y",
        Unit::Count,
        |u: &Utility| f64::from(read(u).array_count[1]),
        |u, v| {
            let n = copy_count(v, "Array Count Y")?;
            edit(u, |s| s.array_count[1] = n);
            Ok(())
        },
    ))
    .field(tf::number(
        "mp_radial",
        "Radial Count",
        Unit::Count,
        |u: &Utility| f64::from(read(u).radial_count),
        |u, v| {
            let n = copy_count(v, "Radial Count")?;
            edit(u, |s| s.radial_count = n);
            Ok(())
        },
    ));
}

/// Geometry Source's choices, in the reference's words and order for the
/// variant (MPS-01). Random from Group is our own (#53). The Instancer has no
/// Random BG: All BG Meshes gives each point one of them at random (MPS-47).
fn source_choices(s: &MeshPaintSettings) -> Vec<(GeometrySource, &'static str)> {
    use GeometrySource as G;
    let mut choices = if s.replicas {
        vec![
            (G::Active, "Active Item"),
            (G::SpecificMesh, SPECIFIC_ITEM),
            (G::AllLayers, "All BG Meshes"),
        ]
    } else if s.instances {
        vec![
            (G::Active, "Active Items"),
            (G::SpecificMesh, SPECIFIC_ITEM),
            (G::AllLayers, "All BG"),
            (G::RandomLayer, "Random BG"),
        ]
    } else {
        vec![
            (G::Active, "Active Meshes"),
            (G::SpecificMesh, SPECIFIC_MESH),
            (G::AllLayers, "All BG"),
            (G::RandomLayer, "Random BG"),
        ]
    };
    choices.push((G::Group, "Random from Group"));
    choices
}

const SPECIFIC_MESH: &str = "Specific Mesh";
const SPECIFIC_ITEM: &str = "Specific Item";

/// 3D Brush, and what is copied (MPS-01..11, #53): the item and the group
/// only count with their own Geometry Source, so they're grey with another
/// (UIC-117).
fn source_rows(f: &mut ToolForm<Utility>, s: &MeshPaintSettings, scene: &Scene) {
    let choices = source_choices(s);
    let (item_label, specific) = if s.instances || s.replicas {
        ("Item", SPECIFIC_ITEM)
    } else {
        ("Mesh Item", SPECIFIC_MESH)
    };
    f.field(tf::check(
        "mp_3d",
        "3D Brush",
        |u: &Utility| read(u).brush_3d,
        |u, on| edit(u, |s| s.brush_3d = on),
    ))
    .field(tf::choice(
        "mp-source",
        "Geometry Source",
        &choices,
        |u: &Utility| read(u).source,
        |u, g| edit(u, |s| s.source = g),
    ))
    .field(
        picker(
            "mp-source-mesh",
            item_label,
            source_items(scene, s).into_iter(),
            |u: &Utility| read(u).source_mesh,
            |u, id| edit(u, |s| s.source_mesh = id),
        )
        .enabled_if(
            s.source == GeometrySource::SpecificMesh,
            format!("Set Geometry Source to {specific} first"),
        ),
    )
    .field(
        picker(
            "mp-source-group",
            "Group",
            scene.groups.iter().map(|g| (g.id, g.name.as_str())),
            |u: &Utility| read(u).source_group,
            |u, id| edit(u, |s| s.source_group = id),
        )
        .enabled_if(
            s.source == GeometrySource::Group,
            "Set Geometry Source to Random from Group first",
        ),
    );
}

/// The items the pick offers. While the row is grey only the picked one: the
/// panel is built every frame, and a big scene has thousands.
fn source_items<'a>(scene: &'a Scene, s: &MeshPaintSettings) -> Vec<(u64, &'a str)> {
    if s.source == GeometrySource::SpecificMesh {
        return scene.mesh_paint_choices(s);
    }
    (s.source_mesh.and_then(|id| scene.item(id)))
        .map(|i| (i.id, i.name.as_str()))
        .into_iter()
        .collect()
}

/// A dropdown of `entries` (id and name) with "(none)" first. A pick that
/// has been deleted shows as "(missing)".
fn picker<'a>(
    key: &str,
    label: &str,
    entries: impl Iterator<Item = (u64, &'a str)>,
    get: impl Fn(&Utility) -> Option<u64> + 'static,
    set: impl Fn(&mut Utility, Option<u64>) + 'static,
) -> Field<Utility> {
    let options: Vec<(Option<u64>, &str)> = std::iter::once((None, "(none)"))
        .chain(entries.map(|(id, name)| (Some(id), name)))
        .collect();
    tf::choice(key, label, &options, get, set)
        .otherwise("(missing)")
        .searchable()
}

/// What each copy is (MP-15).
fn copy_rows(f: &mut ToolForm<Utility>, s: &MeshPaintSettings) {
    f.field(
        tf::check(
            "mp_instances",
            "Create Instances",
            |u: &Utility| read(u).instances,
            |u, on| edit(u, |s| s.instances = on),
        )
        // #46.8: it had no tooltip, unlike Create Instancer below.
        .tip("Each copy is a new instance item of its background mesh instead of geometry added to the selected mesh"),
    )
    .field(
        tf::check(
            "mp_replicas",
            "Create Instancer",
            |u: &Utility| read(u).replicas,
            |u, on| edit(u, |s| s.replicas = on),
        )
        .tip(
            "Each stroke makes one Instancer item, with a point per copy, instead of separate copies (G8 RP-7)",
        ),
    )
    .field(
        tf::choice(
            "mp-parent",
            "Parent",
            &[
                (ParentMode::Off, "Off"),
                (ParentMode::Hierarchy, "Hierarchy"),
                (ParentMode::Root, "Root"),
                (ParentMode::Primary, "Primary"),
            ],
            |u: &Utility| read(u).parent,
            |u, p| edit(u, |s| s.parent = p),
        )
        .enabled_if(
            s.instances,
            "Parent is for instances: turn Create Instances on",
        ),
    );
}

/// How to use `mode`.
fn mode_note(mode: PaintMode) -> &'static str {
    match mode {
        PaintMode::Slide => {
            "Press on the selected mesh, drag to slide the copy, release to place it. Ctrl first: the drag sizes it."
        }
        PaintMode::Strokes => {
            "Drag over the selected mesh: copies scatter inside the brush along the stroke."
        }
        PaintMode::Drop => "Click to place; drag from it to size it and turn it about the surface.",
        PaintMode::DropNoScale => "Click to place; drag from it to turn it about the surface.",
        PaintMode::Linear => {
            "Drag from A to B: Linear Count copies along the line. Shift: 45° steps."
        }
        PaintMode::Array => {
            "Drag a rectangle: Array Count X × Y copies on its grid. Shift: a square."
        }
        PaintMode::Radial => {
            "Click the centre and drag out: Radial Count copies in a ring. Shift: 45° start."
        }
    }
}
