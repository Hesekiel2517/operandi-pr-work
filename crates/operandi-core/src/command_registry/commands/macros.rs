//! Macros (one section of `COMMANDS`, in table order): the recorder,
//! running a macro, and the stored macros (UIC-233..236, MAC-10..42,
//! HIS-23, HIS-40). `@{My Macro}` runs a stored macro too; it is a line of
//! its own, not a registry name (`macro_file::split_run_line`).
use super::*;

const NAME: Arg = arg("name", TEXT, N);
const DESC: Arg = opt("desc", TEXT, N, None);

pub(super) const COMMANDS: &[Entry] = &[
    // ---------------------------------------------------------- macros
    script("macro.record", Tools, "Starts recording a macro; again stops. state:true only starts, state:false only stops. Starting empties the last recording. While it records, every line you run joins the recording, and Undo takes undone lines out again.")
        .args(&[opt("state", BOOL, N, None)])
        .ui(),
    script("macro.replayRecorded", Tools, "Runs the recorded macro, count: times over, as one undo step. A line that fails, or Escape, undoes all of it.")
        .args(&[opt("count", INT, N, Some("1"))])
        .example("macro.replayRecorded count:3")
        .undo(),
    script("macro.recordUICommands", Tools, "How commands that only change the interface are recorded: automatic (each command decides), always or never.")
        .args(&[arg("mode", ArgType::Choice(&["automatic", "always", "never"]), N)])
        .example("macro.recordUICommands mode:always")
        .ui(),
    script("macro.saveRecorded", Tools, "Saves the recorded macro as a file, filename: (bare, it asks for one).")
        .args(&[opt("filename", ArgType::Path, N, None)])
        .example("macro.saveRecorded filename:{~/Bevel all.lxm}")
        .side_effect(),
    script("macro.storeRecorded", Tools, "Keeps the recorded macro in your Macros folder as name:, with desc: as its description (bare, it asks). It then runs as @{name}.")
        .args(&[opt("name", TEXT, N, None), DESC])
        .example("macro.storeRecorded name:{Bevel all} desc:{Bevels every edge}")
        .side_effect(),
    script("macro.createFromHistory", Tools, "Macro from History: keeps the lines selected in the Command History's History tab as the stored macro name: (bare, it asks).")
        .args(&[opt("name", TEXT, N, None), DESC])
        .example("macro.createFromHistory name:{Bevel all}")
        .side_effect(),
    script("macro.run", Tools, "Runs the stored macro hash: with args: (they fill in %1, %2 ...), as @{name} does.")
        .args(&[arg("hash", TEXT, N), opt("args", TEXT, N, None)])
        .example("macro.run hash:{Bevel all}")
        .undo(),
    script("macro.runFile", Tools, "Runs the macro file filename: with args: (they fill in %1, %2 ...).")
        .args(&[arg("filename", ArgType::Path, N), opt("args", TEXT, N, None)])
        .example("macro.runFile filename:{~/Bevel all.lxm}")
        .undo(),
    script("attr.formWorkbenchAddRecordedMacro", Tools, "Add Recorded Macro: keeps the recorded macro and adds a button for it to workbench form:. asFile:true saves it as the file filename:; asFile:false stores it in your Macros folder as name:, with the description desc: (without filename: or name: it asks).")
        .args(&[arg("asFile", BOOL, N), opt("form", TEXT, N, None), opt("filename", ArgType::Path, N, None), opt("name", TEXT, N, None), DESC])
        .example("attr.formWorkbenchAddRecordedMacro asFile:false name:{Bevel all}")
        .side_effect(),
    script("script.mapKey", Tools, "Map Script to Key: opens the Input Map's Add Key form for the stored macro hash:.")
        .args(&[arg("hash", TEXT, N)])
        .example("script.mapKey hash:{Bevel all}")
        .ui(),
    script("operandi.macro.open", Tools, "Run Macro…: asks for a macro file and runs it.")
        .operandi()
        .ui(),
    script("operandi.macro.rename", Tools, "Renames the stored macro name: to to:. Buttons and keys that run it keep the old name.")
        .operandi()
        .args(&[NAME, arg("to", TEXT, N)])
        .example("operandi.macro.rename name:{Bevel all} to:{Bevel edges}")
        .side_effect(),
    script("operandi.macro.describe", Tools, "Gives the stored macro name: the description desc:.")
        .operandi()
        .args(&[NAME, arg("desc", TEXT, N)])
        .example("operandi.macro.describe name:{Bevel all} desc:{Bevels every edge}")
        .side_effect(),
    script("operandi.macro.setLine", Tools, "Changes one command of the stored macro name:. line: counts its commands from 1; an empty text: takes the command out.")
        .operandi()
        .args(&[NAME, arg("line", INT, N), opt("text", TEXT, N, None)])
        .example("operandi.macro.setLine name:{Bevel all} line:2 text:{poly.flip}")
        .side_effect(),
    script("operandi.macro.duplicate", Tools, "Copies the stored macro name: as to: (without it, the next free name).")
        .operandi()
        .args(&[NAME, opt("to", TEXT, N, None)])
        .example("operandi.macro.duplicate name:{Bevel all} to:{Bevel some}")
        .side_effect(),
    script("operandi.macro.save", Tools, "Saves a copy of the stored macro name: as the file filename: (bare, it asks for one).")
        .operandi()
        .args(&[NAME, opt("filename", ArgType::Path, N, None)])
        .example("operandi.macro.save name:{Bevel all} filename:{~/Bevel all.lxm}")
        .side_effect(),
    script("operandi.macro.addFromHistory", Tools, "Adds the lines selected in the Command History's History tab to the end of the stored macro name:.")
        .operandi()
        .args(&[NAME])
        .example("operandi.macro.addFromHistory name:{Bevel all}")
        .side_effect(),
    script("operandi.macro.delete", Tools, "Deletes the stored macro name: and its file.")
        .operandi()
        .args(&[NAME])
        .example("operandi.macro.delete name:{Bevel all}")
        .side_effect(),
];
