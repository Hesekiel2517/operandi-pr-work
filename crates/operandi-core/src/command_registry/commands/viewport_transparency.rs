//! Advanced material transparency settings (UIC-225).
use super::*;

pub(super) const COMMANDS: &[Entry] = &[
    script(
        "operandi.view3d.advancedTransparency",
        ViewportOptions,
        "Set Advanced material transparency to Off, Fast or Correct.",
    )
    .args(&[arg("value", TEXT, N)])
    .query()
    .operandi()
    .ui()
    .example("operandi.view3d.advancedTransparency ?"),
    script(
        "operandi.view3d.advancedTransparencyCull",
        ViewportOptions,
        "Cull transparent back faces in the active Advanced view.",
    )
    .args(&[arg("state", BOOL, N)])
    .query()
    .operandi()
    .ui()
    .example("operandi.view3d.advancedTransparencyCull ?"),
    script(
        "operandi.view3d.advancedTransparencyDepth",
        ViewportOptions,
        "Set Correct transparency to Shallow or Full depth peeling.",
    )
    .args(&[arg("value", TEXT, N)])
    .query()
    .operandi()
    .ui()
    .example("operandi.view3d.advancedTransparencyDepth ?"),
    script(
        "operandi.view3d.advancedTransparencyLayers",
        ViewportOptions,
        "Set the number of nearest layers kept by Shallow depth peeling.",
    )
    .args(&[arg("value", INT, N)])
    .query()
    .operandi()
    .ui()
    .example("operandi.view3d.advancedTransparencyLayers ?"),
];
