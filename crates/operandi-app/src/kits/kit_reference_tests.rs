//! Reference-style kits in the app (kits phase 2, step 2; docs/KITS.md
//! "Reference-style kits"): installed, listed, turned on (adds nothing)
//! and checked, typed and over the MCP bridge. The kits are hand-written.
use crate::*;
use std::path::{Path, PathBuf};

fn temp(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("operandi-refkit-app-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn demo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kits/reference_demo")
}

#[test]
fn a_reference_style_kit_installs_lists_turns_on_and_checks() {
    // Kits replace the process-wide kit tables: take turns (render_kit_tests).
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let root = temp("flow");
    let mut a = Operandi::empty_at(root.join("data"));

    // Checked before it's installed: nothing runs, the report comes back.
    a.execute(&format!("operandi.kit.check path:{{{}}}", demo().display()));
    assert!(
        a.status
            .starts_with("DemoTools (demotools 1.2), reference-style kit"),
        "{}",
        a.status
    );
    assert!(
        a.status.contains("demo.missing (4, Configs/forms.cfg:7)"),
        "{}",
        a.status
    );

    a.execute(&format!(
        "operandi.kit.install path:{{{}}}",
        demo().display()
    ));
    assert!(
        a.status.contains("Installed kit demotools, off"),
        "{}",
        a.status
    );
    a.execute("operandi.kit.list");
    assert!(
        a.status.contains(
            "demotools 1.2 (off, reference-style kit: 1 parts work, 12 not yet, 2 never (run operandi.kit.check), licence not stated)"
        ),
        "{}",
        a.status
    );
    let items = a.editor.scene.items.len();
    let commands = a.commands.iter().count();
    a.execute("operandi.kit.enable id:demotools");
    assert!(
        a.status
            .contains("Kit demotools is on: reference-style kit:"),
        "{}",
        a.status
    );
    assert!(a.status.contains("it adds nothing yet"), "{}", a.status);
    assert_eq!(a.commands.iter().count(), commands, "no commands added");
    assert_eq!(a.editor.scene.items.len(), items);
    a.execute("operandi.kit.list");
    assert!(
        a.status.contains("demotools 1.2 (on, reference-style kit:"),
        "{}",
        a.status
    );

    // The bridge: command_run answers the report as JSON.
    let mut mcp = operandi_mcp::Bridge::new();
    let out = mcp
        .call(
            "command_run",
            &serde_json::json!({
                "command": "operandi.kit.check",
                "args": {"path": demo().display().to_string(), "format": "json"}
            }),
        )
        .unwrap();
    let report: serde_json::Value = serde_json::from_str(out["value"].as_str().unwrap()).unwrap();
    assert_eq!(report["kit"], "demotools");
    assert_eq!(report["commands"]["unknown"][0]["name"], "demo.missing");

    // A missing folder is an error, not a report.
    let err = a
        .execute_reporting(
            operandi_core::Source::Script,
            "operandi.kit.check path:/nonexistent/kit",
        )
        .unwrap_err();
    assert!(err.contains("/nonexistent/kit"), "{err}");
}

#[test]
fn kits_for_other_platforms_and_broken_ones_are_listed_not_loaded() {
    // Kits replace the process-wide kit tables: take turns (render_kit_tests).
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let root = temp("list");
    let data = root.join("data");
    let kits = data.join("Kits");
    let write = |folder: &str, text: &str| {
        std::fs::create_dir_all(kits.join(folder)).unwrap();
        std::fs::write(kits.join(folder).join("index.cfg"), text).unwrap();
    };
    // app32 is false everywhere this builds.
    write(
        "elsewhere",
        "<configuration kit=\"Elsewhere\" version=\"3\" and=\"app32\"/>",
    );
    write(
        "broken",
        "<configuration kit=\"Broken\">\n<atom type=\"X\">\n</configuration>\n",
    );
    let mut a = Operandi::empty_at(data);
    a.execute("operandi.kit.list");
    assert!(
        a.status.contains("elsewhere 3 (not for this platform)"),
        "{}",
        a.status
    );
    assert!(
        a.status.contains("broken (can't load: index.cfg:3: "),
        "{}",
        a.status
    );
    a.execute("operandi.kit.enable id:elsewhere");
    assert_eq!(a.status, "Kit elsewhere is not for this platform");
    a.execute("operandi.kit.enable id:broken");
    assert!(
        a.status.starts_with("Kit broken can't load: index.cfg:3:"),
        "{}",
        a.status
    );
}
