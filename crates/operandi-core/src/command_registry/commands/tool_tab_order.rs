//! TMB-41 uses Operandi's own per-tool-set layout preference.
use super::*;

pub(super) const ENTRY: Entry = script(
    "operandi.toolbox.tabOrder",
    Tools,
    "Sets the visible tab order for an Operandi tool set across layouts. Give the tab names in order, separated by commas, default to reset, or ? to read the order.",
)
.operandi()
.args(&[arg("set", TEXT, N), arg("order", TEXT, N)])
.example("operandi.toolbox.tabOrder set:Model order:default")
.query()
.ui();
