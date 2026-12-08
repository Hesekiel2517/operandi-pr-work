//! Rename Material (#299), available in the Shader Tree and headless.
use super::*;

pub(super) const ENTRY: Entry = script(crate::material::RENAME_MATERIAL, Shading, "Rename Material: material tag old: becomes new: on every polygon that carries it in every mesh, in every Material Group mask, in its stored settings and its <tag> Material layer; a group label still reading old: follows. One undo step. Refuses an empty name, Default and a name another material has.")
        .operandi()
        .args(&[arg("old", ArgType::Text, N), arg("new", ArgType::Text, N)])
        .undo()
        .on_editor(
            "Rename a material tag on polygons, masks, stored settings and its Material layer in one undo step.",
            &[
                jreq("old", "string", "The material's current name."),
                jreq("new", "string", "The new name."),
            ],
            crate::materials::material_rename::script_command,
        )
        .example("operandi.material.rename old:Red new:Paint");
