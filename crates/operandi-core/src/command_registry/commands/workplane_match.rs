//! Set to Work Plane, with mode-specific alternatives for the Input Map.
use super::*;
use crate::tools::workplane_match::{MatchPart, Subject, command};

macro_rules! match_entry {
    ($name:literal, $help:literal, $subject:ident, $part:ident) => {
        script(concat!("operandi.workPlane.", $name), Items, $help)
            .operandi()
            .undo()
            .on_editor($help, &[], |_, _, _| {
                Ok(Some(command(Subject::$subject, MatchPart::$part)))
            })
    };
}

pub(super) const COMMANDS: &[Entry] = &[
    match_entry!(
        "matchPosition",
        "Move to the Work Plane origin.",
        Selection,
        Position
    ),
    match_entry!(
        "matchRotation",
        "Turn to the Work Plane axes.",
        Selection,
        Rotation
    ),
    match_entry!(
        "matchItemPosition",
        "Move the selected items to the Work Plane origin.",
        Item,
        Position
    ),
    match_entry!(
        "matchItemRotation",
        "Turn the selected items to the Work Plane axes.",
        Item,
        Rotation
    ),
    match_entry!(
        "matchCenterPosition",
        "Move the selected items' centers to the Work Plane origin.",
        Center,
        Position
    ),
    match_entry!(
        "matchCenterRotation",
        "Turn the selected items' centers to the Work Plane axes.",
        Center,
        Rotation
    ),
    match_entry!(
        "matchPivotPosition",
        "Move the selected items' pivots to the Work Plane origin.",
        Pivot,
        Position
    ),
    match_entry!(
        "matchPivotRotation",
        "Turn the selected items' pivots to the Work Plane axes.",
        Pivot,
        Rotation
    ),
];
