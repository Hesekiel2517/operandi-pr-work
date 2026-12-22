//! The shot list (shots/): sequences, shots, takes, Looks, clips and strips.
use super::*;

pub(super) const COMMANDS: &[Entry] = &[
    script("operandi.sequence.add", Render, "Add a shot sequence (a folder of shots with defaults).")
        .on_editor(
            "Add a sequence at the end of the shot list, one undo step.",
            &[
                jopt("name", "string", "Its name (default Sequence)."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.sequence.add name:Intro"),
    script("operandi.sequence.rename", Render, "Rename a shot sequence.")
        .on_editor(
            "Rename a sequence, one undo step.",
            &[
                jopt("sequence", "string", "Sequence id or name (default the selected shot's)."),
                jreq("name", "string", "New name."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.sequence.rename sequence:Intro name:Opening"),
    script("operandi.sequence.delete", Render, "Delete a shot sequence and its shots.")
        .on_editor(
            "Delete a sequence with its shots, one undo step; leaves the active shot first when it is one of them.",
            &[
                jopt("sequence", "string", "Sequence id or name (default the selected shot's)."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.sequence.delete sequence:Intro"),
    script("operandi.sequence.set", Render, "Set a sequence's defaults: camera and a Look option its shots inherit.")
        .on_editor(
            "Change a sequence's camera, default Look option or folding, one undo step.",
            &[
                jopt("sequence", "string", "Sequence id or name."),
                jopt("camera", "string", "Camera id or name (empty clears)."),
                jopt("look", "string", "A Look (pass group id or name)."),
                jopt("option", "string", "The Look's option (pass) its shots inherit; empty clears."),
                jopt("folded", "boolean", "Folded in the list."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.sequence.set sequence:Intro look:Lighting option:Studio"),
    script("operandi.shot.add", Render, "Add a shot to the shot list.")
        .on_editor(
            "Add a shot with one take, one undo step; it becomes the selected row. A missing sequence is made.",
            &[
                jopt("sequence", "string", "Sequence id or name (default the selected shot's)."),
                jopt("code", "string", "Its code (default the next free SH010, SH020 ...)."),
                jopt("name", "string", "Its name."),
                jopt("frames", "string", "First-last frame (1-120), or one frame for a still."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.shot.add code:SH010 name:{Chair reveal} frames:1-120"),
    script("operandi.shot.delete", Render, "Delete a shot.")
        .on_editor(
            "Delete a shot and its takes, one undo step.",
            &[
                jopt("shot", "string", "Shot id or code (default the selected row)."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.shot.delete shot:SH010"),
    script("operandi.shot.duplicate", Render, "Duplicate a shot with its takes.")
        .on_editor(
            "Copy a shot below itself with a free code, one undo step.",
            &[
                jopt("shot", "string", "Shot id or code."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.shot.duplicate shot:SH010"),
    script("operandi.shot.move", Render, "Move a shot to another sequence or place.")
        .on_editor(
            "Move a shot, one undo step.",
            &[
                jopt("shot", "string", "Shot id or code."),
                jopt("sequence", "string", "Destination sequence."),
                jopt("index", "integer", "Place in the sequence (default the end)."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.shot.move shot:SH020 sequence:Stills index:0"),
    script("operandi.shot.set", Render, "Change a shot: code, name, frames, camera, note, status, Render, Look options or a free column.")
        .on_editor(
            "Change shot fields, one undo step. look: with options: picks the Look's options (several make a product matrix; empty: inherit).",
            &[
                jopt("shot", "string", "Shot id or code."),
                jopt("code", "string", "New code."),
                jopt("name", "string", "Name."),
                jopt("frames", "string", "First-last frame, one frame, or empty to follow the strips."),
                jopt("camera", "string", "Camera id or name (empty: inherit)."),
                jopt("note", "string", "Note."),
                jopt("status", "string", "Status text."),
                jopt("render", "boolean", "Ticked for Render Marked."),
                jopt("look", "string", "A Look (pass group)."),
                jopt("options", "string", "Its options, comma separated."),
                jopt("column", "string", "A free column (for templates)."),
                jopt("value", "string", "The free column's value."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.shot.set shot:SH010 note:{Slow push-in} status:wip"),
    script("operandi.shot.current", Render, "Select a row in the shot list (view state).")
        .on_editor(
            "Pick the shot the panel shows; not an undo step.",
            &[
                jopt("shot", "string", "Shot id or code, or none."),
            ],
            crate::shots::shot_commands::run,
        )
        .ui()
        .operandi()
        .example("operandi.shot.current shot:SH010"),
    script("operandi.shot.enter", Render, "Enter a shot: its Looks, camera, frames and clips take over the scene.")
        .on_editor(
            "Activate the shot's Look options, render camera and frame range and compile its take's clip stack into the animation, one undo step. Leaving puts the scene's own animation back.",
            &[
                jopt("shot", "string", "Shot id or code."),
                jopt("take", "string", "Take id or name (default its active take)."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.shot.enter shot:SH010"),
    script("operandi.shot.leave", Render, "Leave the active shot.")
        .on_editor(
            "Put back the animation, frame range and camera the scene had before the shot, one undo step.",
            &[],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.shot.leave"),
    script("operandi.shot.skip", Render, "Leave a product matrix combination out (or back in).")
        .on_editor(
            "Skip one combination of a shot's matrix Looks, one undo step.",
            &[
                jopt("shot", "string", "Shot id or code."),
                jreq("combo", "string", "One option per matrix Look, in column order, comma separated."),
                jopt("skip", "boolean", "false takes it back in (default true)."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.shot.skip shot:PS100 combo:{chair_B,black}"),
    script("operandi.shot.template", Render, "Set the output name template of shot renders.")
        .on_editor(
            "Set the template ({code}, {name}, {sequence}, {take}, {status}, {looks}, a Look's name or a CSV column), one undo step.",
            &[
                jopt("template", "string", "The template; empty uses {code}_{looks}_v{take}."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.shot.template template:{{code}_{material}_{lighting}}"),
    script("operandi.shot.tweak", Render, "Edit one strip's clip on its own (tweak mode).")
        .on_editor(
            "Enter the strip's shot if needed and play only that clip, unchanged, so key edits go into it; one undo step.",
            &[
                jreq("strip", "integer", "Strip id."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.shot.tweak strip:42"),
    script("operandi.shot.tweakDone", Render, "Leave tweak mode.")
        .on_editor(
            "Play the whole clip stack again, one undo step.",
            &[],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.shot.tweakDone"),
    script("operandi.shot.render", Render, "Render the ticked shots (each matrix combination as its own picture).")
        .on_editor(
            "Render shots one after another with Cycles, each frame of each shot to <template>_<frame>.<format>; the scene comes back as it was. The app runs it; cancel:true stops after the current picture.",
            &[
                jopt("shots", "string", "Shot ids or codes (default every ticked shot)."),
                jopt("marked", "boolean", "Only ticked shots (default true without shots)."),
                jopt("folder", "string", "Folder (default the project's renders folder)."),
                jopt("format", "string", "png or exr (default png)."),
                jopt("samples", "integer", "Samples per pixel."),
                jopt("width", "integer", "Picture width (with height)."),
                jopt("height", "integer", "Picture height (with width)."),
                jopt("cancel", "boolean", "Stop the running batch."),
            ],
            crate::shots::shot_commands::run,
        )
        .ui()
        .side_effect()
        .operandi()
        .example("operandi.shot.render format:exr"),
    script("operandi.shot.exportCsv", Render, "Export the shot list as CSV.")
        .on_editor(
            "Write one row per shot: code, sequence, name, frames, camera, clip, status, note, render, one column per Look and the free columns.",
            &[
                jreq("path", "string", "The .csv file."),
                jopt("semicolon", "boolean", "Separate fields with ; for a spreadsheet set to German."),
            ],
            crate::shots::shot_commands::run,
        )
        .ui()
        .operandi()
        .example("operandi.shot.exportCsv path:/tmp/shots.csv"),
    script("operandi.shot.importCsv", Render, "Import a shot list from CSV (rows are matched by code).")
        .on_editor(
            "Read a CSV into the shot list, one undo step; new codes make shots, create:true makes missing sequences, Look options and look:Name columns; dryRun:true only reports.",
            &[
                jopt("path", "string", "The .csv file."),
                jopt("text", "string", "The CSV text instead of a file."),
                jopt("create", "boolean", "Make missing Look options and Looks."),
                jopt("dryRun", "boolean", "Only report what would change."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.shot.importCsv path:/tmp/shots.csv create:true"),
    script("operandi.take.add", Render, "Add a take to a shot (a copy of its active take by default).")
        .on_editor(
            "Add a take and make it active, one undo step.",
            &[
                jopt("shot", "string", "Shot id or code."),
                jopt("take", "string", "The take to copy (default the active one)."),
                jopt("copy", "boolean", "false starts empty (default true)."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.take.add shot:SH010"),
    script("operandi.take.delete", Render, "Delete a take (a shot keeps at least one).")
        .on_editor(
            "Delete a take, one undo step.",
            &[
                jopt("shot", "string", "Shot id or code."),
                jopt("take", "string", "Take id or name."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.take.delete shot:SH010 take:2"),
    script("operandi.take.activate", Render, "Make a take the one its shot plays.")
        .on_editor(
            "Pick the shot's active take, one undo step; an entered shot switches to it.",
            &[
                jopt("shot", "string", "Shot id or code."),
                jreq("take", "string", "Take id or name."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.take.activate shot:SH010 take:2"),
    script("operandi.take.set", Render, "Change a take: name, note, and camera, frames or Look overrides.")
        .on_editor(
            "Change take fields, one undo step.",
            &[
                jopt("shot", "string", "Shot id or code."),
                jopt("take", "string", "Take id or name."),
                jopt("name", "string", "Name."),
                jopt("note", "string", "Note."),
                jopt("camera", "string", "Camera override (empty: the shot's)."),
                jopt("frames", "string", "Frame override (empty: the shot's)."),
                jopt("look", "string", "A Look."),
                jopt("option", "string", "The take's option for it (empty: the shot's)."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.take.set shot:SH010 take:2 camera:cam_low"),
    script("operandi.look.add", Render, "Use a pass group as a Look column of the shot list.")
        .on_editor(
            "Add a Look (its passes are the options), one undo step.",
            &[
                jreq("look", "string", "Pass group id or name."),
                jopt("index", "integer", "Column place (default the end)."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.look.add look:Material"),
    script("operandi.look.remove", Render, "Stop using a pass group as a Look.")
        .on_editor(
            "Remove a Look column (the pass group stays), one undo step.",
            &[
                jreq("look", "string", "Pass group id or name."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.look.remove look:Material"),
    script("operandi.clip.capture", Render, "Move the keys of items into a new clip (and play it in the selected shot).")
        .on_editor(
            "Move (keep:true copies) the scene's keys on the items into a clip, one undo step; strip:true (default) adds it to the selected shot's active take where its keys are.",
            &[
                jopt("items", "string", "Item ids or names (default the selection, else every animated item)."),
                jopt("name", "string", "Clip name (default Clip)."),
                jopt("keep", "boolean", "Leave the keys in the scene too."),
                jopt("strip", "boolean", "Play it in the selected shot (default true)."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.clip.capture name:Walk"),
    script("operandi.clip.bake", Render, "Bake the active shot's result into a new clip.")
        .on_editor(
            "Copy every channel the active shot's stack writes into a new clip, one undo step.",
            &[
                jopt("name", "string", "Clip name (default Baked)."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.clip.bake name:{SH010 final}"),
    script("operandi.clip.rename", Render, "Rename a clip.")
        .on_editor(
            "Rename a clip, one undo step.",
            &[
                jreq("clip", "string", "Clip id or name."),
                jreq("name", "string", "New name."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.clip.rename clip:Walk name:{Walk fast}"),
    script("operandi.clip.duplicate", Render, "Duplicate a clip.")
        .on_editor(
            "Copy a clip with a free name, one undo step.",
            &[
                jreq("clip", "string", "Clip id or name."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.clip.duplicate clip:Walk"),
    script("operandi.clip.delete", Render, "Delete a clip and the strips that play it.")
        .on_editor(
            "Delete a clip, one undo step.",
            &[
                jreq("clip", "string", "Clip id or name."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.clip.delete clip:Walk"),
    script("operandi.strip.add", Render, "Add a clip to a take's stack.")
        .on_editor(
            "Place a clip at a frame on a new top track, one undo step.",
            &[
                jopt("shot", "string", "Shot id or code."),
                jopt("take", "string", "Take id or name."),
                jreq("clip", "string", "Clip id or name."),
                jopt("start", "number", "Scene frame it starts at (default the current frame)."),
                jopt("track", "integer", "Track (default a new top track)."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.strip.add shot:SH010 clip:Walk start:1"),
    script("operandi.strip.set", Render, "Change a strip: timing, blending, mask, ramp, time map or item binding.")
        .on_editor(
            "Change strip fields, one undo step; an entered shot plays the change at once.",
            &[
                jreq("strip", "integer", "Strip id."),
                jopt("start", "number", "Scene frame it starts at."),
                jopt("in", "number", "First clip frame it plays."),
                jopt("out", "number", "Last clip frame it plays."),
                jopt("speed", "number", "Speed (2: twice as fast)."),
                jopt("length", "string", "Frames it lasts when it loops (empty: one pass)."),
                jopt("track", "integer", "Track (higher lies on top)."),
                jopt("reverse", "boolean", "Play backwards."),
                jopt("mute", "boolean", "Off."),
                jopt("mode", "string", "replace, add, multiply or subtract."),
                jopt("extrapolation", "string", "none, hold, loop or loopOffset."),
                jopt("weight", "number", "Weight 0 to 1."),
                jopt("blendIn", "number", "Frames to fade in."),
                jopt("blendOut", "number", "Frames to fade out."),
                jopt("mask", "string", "Channels it may write (rot.*, pos.Y); empty: all."),
                jopt("ramp", "string", "Weight ramp, frame:weight pairs (0:0, 10:1)."),
                jopt("timeMap", "string", "Time map, sceneFrame:clipFrame pairs."),
                jopt("bind", "string", "Item rebinding, clipItem>sceneItem pairs (3>7)."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.strip.set strip:42 mode:add weight:0.5"),
    script("operandi.strip.delete", Render, "Remove a strip from its take.")
        .on_editor(
            "Delete a strip, one undo step.",
            &[
                jreq("strip", "integer", "Strip id."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.strip.delete strip:42"),
    script("operandi.strip.split", Render, "Split a strip in two at a frame.")
        .on_editor(
            "Cut a strip into two that play exactly what it played, one undo step.",
            &[
                jreq("strip", "integer", "Strip id."),
                jopt("frame", "number", "Scene frame (default the current frame)."),
            ],
            crate::shots::shot_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.strip.split strip:42 frame:60"),
];
