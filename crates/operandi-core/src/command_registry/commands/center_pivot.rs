//! Center and Pivot commands (CP-13, CP-40..46). The available command map
//! names neither the mode actions nor these edits. Use the Operandi namespace
//! for the script commands, including the names shared with #858.
use super::*;
use crate::scene_items::center_pivot_edit::{BOUNDS_SIDES, Edit, Part};
use crate::{Command, Mode};
use glam::DVec3;

const SET_ARGS: &[JsonArg] = &[
    jopt("mode", "string", "local (default) or world"),
    jopt("x", "number", "X value (default 0)"),
    jopt("y", "number", "Y value (default 0)"),
    jopt("z", "number", "Z value (default 0)"),
];

macro_rules! set_entry {
    ($name:literal, $help:literal, $part:ident) => {
        script($name, Items, $help)
            .operandi()
            .undo()
            .on_editor($help, SET_ARGS, |_, _, args| {
                let read = |axis| {
                    args.get(axis)
                        .map(crate::command_exec::num)
                        .transpose()
                        .map(|value| value.unwrap_or(0.))
                };
                let value = DVec3::new(read("x")?, read("y")?, read("z")?);
                let local = match crate::command_exec::opt_str(args, "mode")? {
                    None | Some("local") => true,
                    Some("world") => false,
                    _ => return Err("Mode must be Local or World".into()),
                };
                Ok(Some(Command::EditCenterPivot(Edit::Set {
                    part: Part::$part,
                    local,
                    value,
                })))
            })
    };
}

macro_rules! bounds_entry {
    ($name:literal, $help:literal, $subject:ident) => {
        script($name, Items, $help).operandi().undo().on_editor(
            $help,
            &[jopt(
                "side",
                "string",
                "center (default), top, bottom, left, right, front, or back",
            )],
            |_, _, args| {
                let side = crate::command_exec::opt_str(args, "side")?.unwrap_or("center");
                let side = BOUNDS_SIDES
                    .iter()
                    .position(|value| *value == side)
                    .ok_or("Unknown bounding box side")?;
                Ok(Some(Command::EditCenterPivot(Edit::Bounds {
                    subject: Mode::$subject,
                    side,
                })))
            },
        )
    };
}

macro_rules! plane_entry {
    ($name:literal, $help:literal, $part:ident, $subject:expr) => {
        script(concat!("operandi.workPlane.", $name), Items, $help)
            .operandi()
            .undo()
            .on_editor($help, &[], |_, _, _| {
                Ok(Some(Command::EditCenterPivot(Edit::WorkPlane {
                    part: Part::$part,
                    subject: $subject,
                })))
            })
    };
}

pub(super) const COMMANDS: &[Entry] = &[
    action("Center", Selection, "Select and edit item centers.")
        .operandi()
        .ui()
        .on_editor("Center selection mode.", &[], |_, _, _| {
            Ok(Some(Command::Mode(Mode::Center)))
        }),
    action("Pivot", Selection, "Select and edit item pivots.")
        .operandi()
        .ui()
        .on_editor("Pivot selection mode.", &[], |_, _, _| {
            Ok(Some(Command::Mode(Mode::Pivot)))
        }),
    bounds_entry!(
        "operandi.center.toBounds",
        "Move centers to a point on each mesh's world bounding box.",
        Center
    ),
    bounds_entry!(
        "operandi.pivot.toBounds",
        "Move pivots to a point on each mesh's world bounding box.",
        Pivot
    ),
    script(
        "operandi.center.toPivot",
        Items,
        "Move each selected item's center onto its pivot.",
    )
    .operandi()
    .undo()
    .on_editor("Move the center onto the pivot.", &[], |_, _, _| {
        Ok(Some(Command::EditCenterPivot(Edit::CenterToPivot)))
    }),
    set_entry!(
        "operandi.transform.setPosition",
        "Set the selected item, center or pivot position.",
        Position
    ),
    set_entry!(
        "operandi.transform.setRotation",
        "Set the selected item, center or pivot rotation (radians).",
        Rotation
    ),
    plane_entry!(
        "matchPosition",
        "Move to the Work Plane origin.",
        Position,
        None
    ),
    plane_entry!(
        "matchRotation",
        "Turn to the Work Plane axes.",
        Rotation,
        None
    ),
    plane_entry!(
        "matchItemPosition",
        "Move items to the Work Plane origin.",
        Position,
        Some(Mode::Item)
    ),
    plane_entry!(
        "matchItemRotation",
        "Turn items to the Work Plane axes.",
        Rotation,
        Some(Mode::Item)
    ),
    plane_entry!(
        "matchCenterPosition",
        "Move centers to the Work Plane origin.",
        Position,
        Some(Mode::Center)
    ),
    plane_entry!(
        "matchCenterRotation",
        "Turn centers to the Work Plane axes.",
        Rotation,
        Some(Mode::Center)
    ),
    plane_entry!(
        "matchPivotPosition",
        "Move pivots to the Work Plane origin.",
        Position,
        Some(Mode::Pivot)
    ),
    plane_entry!(
        "matchPivotRotation",
        "Turn pivots to the Work Plane axes.",
        Rotation,
        Some(Mode::Pivot)
    ),
];
