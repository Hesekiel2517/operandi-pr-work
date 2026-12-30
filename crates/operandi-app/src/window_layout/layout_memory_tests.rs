//! What a layout remembers (specifications/layouts-2026-11-16 and
//! layouts-switching-2026-12-30): switched away and back, reset, copied,
//! renamed and after a restart.
use crate::layouts_tests::{data_root, frames, launch};
use crate::*;
use operandi_layout::{CollapsedSides, WindowLayout};
use std::path::Path;

/// Run each line, drawing two frames after it as the app does.
fn run(a: &mut Operandi, ctx: &Context, lines: &[&str]) {
    for line in lines {
        a.execute(line);
        frames(a, ctx, 2);
    }
}

fn saved_file(root: &Path, name: &str) -> WindowLayout {
    let path = root.join("Layouts").join(format!("{name}.json"));
    WindowLayout::from_json(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn sides(a: &Operandi) -> (bool, bool, bool) {
    let l = &a.layouts;
    (l.left_collapsed, l.right_collapsed, l.bottom_collapsed)
}

const NOTHING: (bool, bool, bool) = (false, false, false);
const LEFT: (bool, bool, bool) = (true, false, false);

/// UIC-195, UIC-198: the collapsed sides belong to the layout. They used to
/// be one app-wide switch, so UV opened with Model's side hidden.
#[test]
fn uic195_collapsed_sides_stay_with_their_layout() {
    let root = data_root();
    let ctx = Context::default();
    let mut a = launch(&root, &ctx);
    frames(&mut a, &ctx, 2);
    run(&mut a, &ctx, &["operandi.bar.collapse bar:left on:true"]);
    run(&mut a, &ctx, &["layout.restore UV"]);
    assert_eq!(sides(&a), NOTHING, "Model's side stayed hidden in UV");
    run(&mut a, &ctx, &["operandi.bar.collapse bar:right on:true"]);
    run(&mut a, &ctx, &["operandi.bar.collapse bar:bottom on:true"]);
    run(&mut a, &ctx, &["layout.restore Model"]);
    assert_eq!(sides(&a), LEFT);
    drop(a);

    let mut b = launch(&root, &ctx);
    frames(&mut b, &ctx, 2);
    assert_eq!(sides(&b), LEFT, "after a restart");
    run(&mut b, &ctx, &["layout.restore UV"]);
    assert_eq!(sides(&b), (false, true, true), "after a restart");
}

/// UIC-15: Reset Layout brings back what the shipped layout shows, for the
/// open layout and for one that isn't open. A copy keeps its sides.
#[test]
fn reset_reopens_collapsed_sides_and_a_copy_keeps_them() {
    let root = data_root();
    let ctx = Context::default();
    let mut a = launch(&root, &ctx);
    frames(&mut a, &ctx, 2);
    let hide = "operandi.bar.collapse bar:left on:true";
    run(&mut a, &ctx, &[hide, "operandi.layout.saveAs Mine"]);
    assert_eq!(a.layouts.current, "Mine", "{}", a.status);
    assert_eq!(sides(&a), LEFT);
    a.reset_layout("Model");
    run(&mut a, &ctx, &["layout.restore Model"]);
    assert_eq!(sides(&a), NOTHING, "reset while it wasn't open");
    run(&mut a, &ctx, &[hide]);
    a.reset_layout("Model");
    frames(&mut a, &ctx, 2);
    assert_eq!(sides(&a), NOTHING);
    drop(a);
    let mut b = launch(&root, &ctx);
    assert_eq!(sides(&b), NOTHING, "after a restart");
    run(&mut b, &ctx, &["layout.restore Mine"]);
    assert_eq!(sides(&b), LEFT);
}

/// A state file from before the sides were each layout's: the layout it was
/// left in opens as it was, the others with nothing collapsed.
#[test]
fn an_older_app_wide_collapsed_side_goes_to_the_open_layout_once() {
    let root = data_root();
    let ctx = Context::default();
    let mut a = launch(&root, &ctx);
    frames(&mut a, &ctx, 2);
    // UV has a file of its own, saved without the new entry.
    run(&mut a, &ctx, &["layout.restore UV"]);
    a.tool_split = 0.2;
    frames(&mut a, &ctx, 2);
    run(&mut a, &ctx, &["layout.restore Model"]);
    drop(a);
    assert_eq!(saved_file(&root, "UV").collapsed, CollapsedSides::default());
    let state = root.join("layouts.json");
    let text = std::fs::read_to_string(&state).unwrap();
    let mut old: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert!(old.get("left_collapsed").is_none(), "{text}");
    old["left_collapsed"] = true.into();
    std::fs::write(&state, old.to_string()).unwrap();

    let mut b = launch(&root, &ctx);
    frames(&mut b, &ctx, 2);
    assert_eq!(sides(&b), LEFT, "the window looks as it was left");
    assert!(saved_file(&root, "Model").collapsed.left);
    run(&mut b, &ctx, &["layout.restore UV"]);
    assert_eq!(sides(&b), NOTHING);
    drop(b);
    // Once only: UV was open at quit and stays as it is.
    let c = launch(&root, &ctx);
    assert_eq!(c.layouts.current, "UV");
    assert_eq!(sides(&c), NOTHING);
}
