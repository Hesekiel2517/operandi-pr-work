//! Operandi's Instancer, generator and point operator editing commands (UIC-225).
use super::*;
use crate::duplication::instancer_commands::command;

const ITEM: JsonArg = jreq("item", "integer", "The item ID.");
const SETTINGS: JsonArg = jreq(
    "settings",
    "object",
    "Settings in scene-file JSON format. Omitted fields take their defaults, unless merge is true. In a typed line, enclose the JSON object in another pair of braces.",
);
const MERGE: JsonArg = jopt(
    "merge",
    "boolean",
    "True: only the fields given change; the rest keep their current values (item_get reports them).",
);

pub(super) const COMMANDS: &[Entry] = &[
    super::cloud_set::ENTRY,
    script("operandi.generator.set", Items, "Replaces a Surface, Curve or Stitch Generator's settings.")
        .on_editor("Sets kind (surface, curve or stitch, matching the item), source mesh ID, spacing in metres, seed and align. A Stitch Generator's other settings are under stitch: surface and mesh item IDs, edges (an edge selection set's name), placement (stitch_size, stitch_count, spacing_distance or stitches_per_inch), count, offset, gap_scale, vary_placement, vary_rotation, vary_scale, double, pattern (straight, cross, v or baseball), turn and insets.", &[ITEM, SETTINGS, MERGE], command)
        .operandi()
        .undo()
        .example(r#"operandi.generator.set item:2 settings:{{"kind":"curve","spacing":0.25}}"#),
    script("operandi.pushApart.set", Items, "Replaces a Push Apart item's settings.")
        .on_editor("Sets input item ID, shape, mode, padding in metres, iterations and remove_leftovers.", &[ITEM, SETTINGS, MERGE], command)
        .operandi()
        .undo()
        .example(r#"operandi.pushApart.set item:2 settings:{{"padding":0.1,"iterations":30}}"#),
    script("operandi.replicator.detach", Items, "Turns picked viewport copies into real items and hides the copies.")
        .on_editor("Detaches the given instance IDs at Display Density and selects the new roots.", &[ITEM, jreq("ids", "array of integers", "Picked instance IDs, distinct from item IDs.")], command)
        .operandi()
        .undo()
        .example("operandi.replicator.detach item:2 ids:[0,1]"),
    script("operandi.replicator.pickCopies", Items, "Picks an Instancer's copies on their own, so Move, Rotate and Scale move them.")
        .on_editor("Selects the Instancer and picks the given instance IDs; add:true toggles them in the current pick. Any other selection change drops the pick.", &[ITEM, jreq("ids", "array of integers", "Instance IDs to pick, distinct from item IDs."), jopt("add", "boolean", "True: toggle the IDs in the current pick instead of replacing it.")], command)
        .operandi()
        .undo()
        .example("operandi.replicator.pickCopies item:2 ids:[0,3]"),
    script("operandi.replicator.set", Items, "Replaces an Instancer's settings, including copy overrides.")
        .on_editor("Sets the Instancer's Properties in scene-file units, including point_source and prototype item IDs, density and display_density in percent, and overrides by instance ID.", &[ITEM, SETTINGS, MERGE], command)
        .operandi()
        .undo()
        .example(r#"operandi.replicator.set item:2 settings:{{"point_source":3,"prototype":1,"display_density":50}}"#),
];
