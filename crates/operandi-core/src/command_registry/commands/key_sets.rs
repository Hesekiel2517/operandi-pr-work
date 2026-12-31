//! Key sets (anim/key_sets.rs): channels that key together.
use super::*;

pub(super) const COMMANDS: &[Entry] = &[
    script("operandi.keySet.new", Items, "New Key Set (KYS-03): named channels, or items, that key together.")
        .on_editor(
            "Make a key set, empty or from the selected channels or items, one undo step. It becomes the current one and the channel selection is cleared.",
            &[
                jopt("name", "string", "Its name (default Key Set)."),
                jopt("from", "string", "empty, channels or items (default empty, or what channels: or items: gives)."),
                jopt("channels", "string", "item:name,... (default the selected channels)."),
                jopt("items", "string", "Item ids, 1,2,3 (default the selected items)."),
            ],
            crate::anim::key_sets::run,
        )
        .undo()
        .operandi()
        .example("operandi.keySet.new name:Face from:channels"),
    script("operandi.keySet.add", Items, "Add Selected Channels (KYS-05) to the current key set.")
        .on_editor(
            "Add channels, or whole items, to a key set, one undo step. An error when it has them already, or when no set is current and none is named.",
            &[
                jopt("set", "integer", "Key set id (default the current one)."),
                jopt("channels", "string", "item:name,... (default the selected channels)."),
                jopt("items", "string", "Item ids, 1,2,3: whole items instead of channels."),
            ],
            crate::anim::key_sets::run,
        )
        .undo()
        .operandi()
        .example("operandi.keySet.add channels:5:rot.Y"),
    script("operandi.keySet.remove", Items, "Remove Selected Channels from the current key set.")
        .on_editor(
            "Take channels, or whole items, out of a key set, one undo step.",
            &[
                jopt("set", "integer", "Key set id (default the current one)."),
                jopt("channels", "string", "item:name,... (default the selected channels)."),
                jopt("items", "string", "Item ids, 1,2,3: whole items instead of channels."),
            ],
            crate::anim::key_sets::run,
        )
        .undo()
        .operandi()
        .example("operandi.keySet.remove channels:5:rot.Y"),
    script("operandi.keySet.rename", Items, "Rename a key set.")
        .on_editor(
            "Rename a key set, one undo step.",
            &[
                jopt("set", "integer", "Key set id (default the current one)."),
                jreq("name", "string", "New name."),
            ],
            crate::anim::key_sets::run,
        )
        .undo()
        .operandi()
        .example("operandi.keySet.rename name:Hands"),
    script("operandi.keySet.delete", Items, "Delete a key set (its channels and items stay).")
        .on_editor(
            "Delete a key set, one undo step. No other set becomes current.",
            &[
                jopt("set", "integer", "Key set id (default the current one)."),
            ],
            crate::anim::key_sets::run,
        )
        .undo()
        .operandi()
        .example("operandi.keySet.delete set:12"),
    script("operandi.keySet.current", Items, "Pick the current key set (KYS-04), or none.")
        .on_editor(
            "Pick the key set the Key button keys, or none; not an undo step.",
            &[
                jreq("set", "string", "Key set id, or none."),
            ],
            crate::anim::key_sets::run,
        )
        .ui()
        .operandi()
        .example("operandi.keySet.current set:none"),
    script("operandi.keySet.key", Items, "Key the current key set (KYS-10): a key on every channel in it.")
        .on_editor(
            "Key every channel of a key set at the key time, whatever is selected, one undo step. Whole items in the set are passed by.",
            &[
                jopt("set", "integer", "Key set id (default the current one)."),
            ],
            crate::anim::key_sets::run,
        )
        .undo()
        .operandi()
        .example("operandi.keySet.key"),
];
