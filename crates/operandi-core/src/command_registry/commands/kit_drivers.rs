use super::*;

pub(super) const COMMANDS: &[Entry] = &[
    script("operandi.kit.driverStack", Items, "Sets an item's saved channel driver stack as ordered JSON. Use [] to clear it.")
        .operandi()
        .on_editor(
            "Replace the ordered driver setup on an item in one undo step. Driver output channels belong to the item.",
            &[
                jreq("item", "integer", "The destination item id."),
                jreq("stack", "array", "Ordered driver records with kind, version, settings, inputs and outputs."),
            ],
            crate::meshops::eval_driver_commands::run,
        )
        .args(&[arg("item", INT, N), arg("stack", ArgType::Json, N)])
        .undo(),
    script("operandi.kit.driverWire", Items, "Wires a kit driver's output to another driver's input. Indices start at zero.")
        .operandi()
        .on_editor(
            "Connect two typed Schematic ports in one undo step. Rejects cycles and links from a shadowed output.",
            &[
                jreq("source", "integer", "Source item id."),
                jreq("sourceSlot", "integer", "Source driver position in its stack."),
                jreq("output", "integer", "Source output port."),
                jreq("target", "integer", "Target item id."),
                jreq("targetSlot", "integer", "Target driver position in its stack."),
                jreq("input", "integer", "Target input port."),
            ],
            crate::meshops::eval_driver_commands::run,
        )
        .undo(),
];
