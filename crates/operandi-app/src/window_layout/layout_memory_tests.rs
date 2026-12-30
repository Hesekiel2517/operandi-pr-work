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

fn copy_path(root: &Path, name: &str) -> PathBuf {
    root.join("Layouts").join(format!("{name}.json"))
}

/// Turn and restyle the view being worked in, as a user looking around does.
fn look_around(a: &mut Operandi, ctx: &Context) {
    a.camera.yaw += 0.7;
    a.camera.distance *= 1.5;
    a.display.settings.drawing.grid = !a.display.settings.drawing.grid;
    frames(a, ctx, 2);
}

/// LSW-63, LAY-41: a turned view is remembered with its layout but makes no
/// private copy, so changes to the shipped layout still arrive. Reset
/// Layout forgets it.
#[test]
fn looking_around_makes_no_copy_and_is_remembered() {
    let root = data_root();
    let ctx = Context::default();
    let mut a = launch(&root, &ctx);
    frames(&mut a, &ctx, 2);
    let shipped = a.capture_layout().unwrap();
    look_around(&mut a, &ctx);
    let left = a.capture_layout().unwrap();
    assert!(!left.same_as(&shipped) && left.same_arrangement(&shipped));
    assert!(!copy_path(&root, "Model").exists());
    let (yaw, grid) = (a.camera.yaw, a.display.settings.drawing.grid);
    run(&mut a, &ctx, &["layout.restore Animate"]);
    assert_ne!(a.camera.yaw, yaw);
    run(&mut a, &ctx, &["layout.restore Model"]);
    assert_eq!(a.camera.yaw, yaw);
    run(&mut a, &ctx, &["layout.restore Animate"]);
    drop(a);

    // After a restart its look is back; 3D views always start at home.
    let mut b = launch(&root, &ctx);
    frames(&mut b, &ctx, 2);
    run(&mut b, &ctx, &["layout.restore Model"]);
    assert_eq!(b.display.settings.drawing.grid, grid, "after a restart");
    assert!(!copy_path(&root, "Model").exists());
    b.reset_layout("Model");
    frames(&mut b, &ctx, 2);
    assert!(b.capture_layout().unwrap().same_as(&shipped));
    run(&mut b, &ctx, &["layout.restore Animate"]);
    drop(b);
    let mut c = launch(&root, &ctx);
    run(&mut c, &ctx, &["layout.restore Model"]);
    assert_eq!(
        c.display.settings.drawing.grid, !grid,
        "Reset forgot the view"
    );
}

/// A real change makes the copy, with the views in it; putting the
/// arrangement back lets the copy go again, however the views are turned.
#[test]
fn only_another_arrangement_makes_a_copy() {
    let root = data_root();
    let ctx = Context::default();
    let mut a = launch(&root, &ctx);
    frames(&mut a, &ctx, 2);
    look_around(&mut a, &ctx);
    assert!(!copy_path(&root, "Model").exists());
    run(&mut a, &ctx, &["operandi.bar.collapse bar:left on:true"]);
    let copy = saved_file(&root, "Model");
    assert!(copy.collapsed.left && copy.own_arrangement);
    assert!(copy.to_json().contains("camera"), "the views go with it");
    let camera = a.camera.yaw;
    run(&mut a, &ctx, &["operandi.bar.collapse bar:left on:false"]);
    assert!(!copy_path(&root, "Model").exists());
    assert_eq!(a.camera.yaw, camera);
    // Its own keys make one too, for a layout that isn't open.
    run(&mut a, &ctx, &["layout.restore UV"]);
    let keys = [("undo".to_owned(), "Alt+F9".to_owned())].into();
    a.set_layout_keys("Model", keys).unwrap();
    let copy = saved_file(&root, "Model");
    assert!(copy.to_json().contains("camera"), "the views go with it");
    a.set_layout_keys("Model", Default::default()).unwrap();
    assert!(!copy_path(&root, "Model").exists());
}

/// A copy an older build made stays: whether looking around made it can't
/// be told from the file.
#[test]
fn an_older_copy_stays_as_it_is() {
    let root = data_root();
    let ctx = Context::default();
    let mut a = launch(&root, &ctx);
    frames(&mut a, &ctx, 2);
    look_around(&mut a, &ctx);
    let old = a.capture_layout().unwrap();
    drop(a);
    std::fs::create_dir_all(root.join("Layouts")).unwrap();
    std::fs::write(copy_path(&root, "Model"), old.to_json()).unwrap();
    let mut b = launch(&root, &ctx);
    frames(&mut b, &ctx, 2);
    look_around(&mut b, &ctx);
    let copy = saved_file(&root, "Model");
    assert!(!copy.own_arrangement && copy.same_arrangement(&old));
}

/// Views remembered for an arrangement the shipped layout no longer has are
/// left out, not put on other panels.
#[test]
fn remembered_views_of_another_arrangement_are_left_out() {
    let root = data_root();
    let ctx = Context::default();
    let mut a = launch(&root, &ctx);
    frames(&mut a, &ctx, 2);
    look_around(&mut a, &ctx);
    run(&mut a, &ctx, &["layout.restore UV"]);
    drop(a);
    let path = root.join("layout-views.json");
    let text = std::fs::read_to_string(&path).unwrap();
    let mut old: serde_json::Value = serde_json::from_str(&text).unwrap();
    let slots = old["layouts"]["Model"]["slots"].as_array_mut().unwrap();
    slots.insert(0, serde_json::json!({ "kind": "Empty" }));
    std::fs::write(&path, old.to_string()).unwrap();
    let mut b = launch(&root, &ctx);
    run(&mut b, &ctx, &["layout.restore Model"]);
    let entry = b.layouts.find("Model").unwrap().clone();
    let shown = b.capture_layout().unwrap();
    assert!(shown.same_as(&entry.shipped.unwrap()), "opens as shipped");
}

/// Resizing the window isn't an edit either: the tool bar keeps its width
/// in points, so only its share of the window is another. Dragging the bar
/// is one.
#[test]
fn resizing_the_window_makes_no_copy() {
    let root = data_root();
    let ctx = Context::default();
    let mut a = launch(&root, &ctx);
    let at = |a: &mut Operandi, size| {
        for _ in 0..3 {
            crate::tests::draw(a, &ctx, size, vec![]);
            a.persist_layout(&ctx);
        }
    };
    for name in ["Animate", "UV", "Model"] {
        run(&mut a, &ctx, &[&format!("layout.restore {name}")]);
        for size in [vec2(1440., 900.), vec2(1100., 700.), vec2(2560., 1300.)] {
            at(&mut a, size);
            assert!(!copy_path(&root, name).exists(), "{name} {size:?}");
        }
    }
    let wide = a.capture_layout().unwrap();
    drop(a);
    let mut b = launch(&root, &ctx);
    let opened = b.capture_layout().unwrap();
    assert!(
        opened.same_arrangement(&wide),
        "the bar is as wide as it was"
    );
    at(&mut b, vec2(2560., 1300.));
    let width = b.toolbar.popout_width.unwrap();
    b.toolbar.resize_to = Some(width + 40.);
    at(&mut b, vec2(2560., 1300.));
    assert!(copy_path(&root, "Model").exists());
}
