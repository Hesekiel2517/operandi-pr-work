//! What a layout remembers (specifications/layouts-2026-11-16 and
//! layouts-switching-2026-12-30): switched away and back, reset, copied,
//! renamed and after a restart.
use crate::layouts_tests::{data_root, frames, launch};
use crate::panel_registry::PanelKind;
use crate::window_pie::{Content, Saved, Zone, ZonePrefs};
use crate::*;
use operandi_layout::{CollapsedSides, WindowLayout};
use std::path::{Path, PathBuf};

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

/// The tool bar is as wide as it was when a side collapsed at launch opens
/// again; the other columns keep their widths meanwhile. The hidden bar was
/// taken for a collapsed tool bar and lost its width.
#[test]
fn a_side_collapsed_at_launch_keeps_its_width() {
    let root = data_root();
    let ctx = Context::default();
    let mut a = launch(&root, &ctx);
    frames(&mut a, &ctx, 2);
    let open = a.capture_layout().unwrap();
    run(&mut a, &ctx, &["operandi.bar.collapse bar:left on:true"]);
    drop(a);
    let mut b = launch(&root, &ctx);
    frames(&mut b, &ctx, 3);
    assert_eq!(sides(&b), LEFT);
    run(&mut b, &ctx, &["operandi.bar.collapse bar:left on:false"]);
    let now = b.capture_layout().unwrap();
    assert!(now.same_arrangement(&open), "{}", now.to_json());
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

fn zone(a: &Operandi, zone: Zone) -> (bool, Content) {
    let saved = a.zone_saved(zone);
    assert_eq!(saved.open, a.zone_open(zone), "{zone:?}: {}", a.status);
    (saved.open, saved.content)
}

const SHADER_TREE: Content = Content::Panel(PanelKind::ShaderTree);
const OPEN_SHADER_TREE: &str = "operandi.layout.zone zone:left show:{Shader Tree}";
const SHOWN: (bool, Content) = (true, SHADER_TREE);

/// UIC-191: the panels inside the 3D view are part of the layout's file, so
/// a copy, a new name and a restart keep them. They were kept by layout
/// name, apart: a copy lost them, and a new layout inherited them from a
/// deleted one of the same name.
#[test]
fn view_zones_go_with_a_copy_a_new_name_and_a_restart() {
    let root = data_root();
    let ctx = Context::default();
    let mut a = launch(&root, &ctx);
    frames(&mut a, &ctx, 2);
    run(
        &mut a,
        &ctx,
        &[OPEN_SHADER_TREE, "operandi.layout.saveAs Mine"],
    );
    assert_eq!(zone(&a, Zone::Left), SHOWN, "Save Layout As");
    let rename = "operandi.layout.rename name:Ours layout:Mine";
    run(&mut a, &ctx, &[rename]);
    assert_eq!(a.layouts.current, "Ours", "{}", a.status);
    assert_eq!(zone(&a, Zone::Left), SHOWN, "Rename Layout");
    // Closing one here leaves the layout it was copied from alone, and the
    // panel goes back to the side column.
    assert!(!a.upper_frame.contains(PanelKind::ShaderTree));
    run(&mut a, &ctx, &["operandi.layout.zone zone:left"]);
    assert_eq!(zone(&a, Zone::Left), (false, SHADER_TREE));
    assert!(a.upper_frame.contains(PanelKind::ShaderTree));
    run(&mut a, &ctx, &["layout.restore Model"]);
    assert_eq!(zone(&a, Zone::Left), SHOWN);
    run(&mut a, &ctx, &["layout.restore Ours", OPEN_SHADER_TREE]);
    drop(a);

    let mut b = launch(&root, &ctx);
    frames(&mut b, &ctx, 2);
    assert_eq!(b.layouts.current, "Ours");
    assert_eq!(zone(&b, Zone::Left), SHOWN, "after a restart");
    assert!(saved_file(&root, "Ours").zones["left"].open);
    run(&mut b, &ctx, &["operandi.layout.zone zone:left"]);
    assert!(
        b.upper_frame.contains(PanelKind::ShaderTree),
        "its tab is back"
    );
    // A new layout that reuses a deleted one's name starts without them.
    run(&mut b, &ctx, &[OPEN_SHADER_TREE, "layout.restore UV"]);
    run(&mut b, &ctx, &["operandi.layout.delete layout:Ours"]);
    run(
        &mut b,
        &ctx,
        &["operandi.layout.create name:Ours copy:true"],
    );
    assert_eq!(b.layouts.current, "Ours", "{}", b.status);
    assert!(
        !zone(&b, Zone::Left).0,
        "taken over from the deleted layout"
    );
}

/// Reset Layout closes them, for good: they used to open again at the next
/// start. Clear Layout leaves none either.
#[test]
fn reset_and_clear_close_the_view_zones() {
    let root = data_root();
    let ctx = Context::default();
    let mut a = launch(&root, &ctx);
    frames(&mut a, &ctx, 2);
    run(&mut a, &ctx, &[OPEN_SHADER_TREE]);
    a.reset_layout("Model");
    frames(&mut a, &ctx, 2);
    assert!(!zone(&a, Zone::Left).0);
    assert!(a.upper_frame.contains(PanelKind::ShaderTree));
    let mut b = launch(&root, &ctx);
    frames(&mut b, &ctx, 2);
    assert!(!zone(&b, Zone::Left).0, "after a restart");
    run(&mut b, &ctx, &[OPEN_SHADER_TREE, "operandi.layout.clear"]);
    assert!(!zone(&b, Zone::Left).0, "{}", b.status);
}

/// What closing a zone puts back is its own layout's: a panel Model shows
/// in a zone doesn't turn up in UV's column.
#[test]
fn a_panel_in_one_layouts_zone_leaves_the_other_layouts_columns_alone() {
    let ctx = Context::default();
    let mut a = launch(&data_root(), &ctx);
    frames(&mut a, &ctx, 2);
    run(&mut a, &ctx, &["layout.restore UV"]);
    let columns = |a: &Operandi| (a.upper_frame.tabs.clone(), a.lower_frame.tabs.clone());
    let uv = columns(&a);
    run(&mut a, &ctx, &["layout.restore Model"]);
    let model = columns(&a);
    run(&mut a, &ctx, &[OPEN_SHADER_TREE, "layout.restore UV"]);
    let schematic = "operandi.layout.zone zone:lower show:Schematic";
    run(
        &mut a,
        &ctx,
        &[schematic, "operandi.layout.zone zone:lower"],
    );
    assert_eq!(columns(&a), uv);
    run(&mut a, &ctx, &["layout.restore Model"]);
    assert_eq!(zone(&a, Zone::Left), SHOWN);
    run(&mut a, &ctx, &["operandi.layout.zone zone:left"]);
    assert_eq!(columns(&a), model);
}

/// The zones an older build kept in window-zones.json move into the
/// layouts' own files once. The old file is left alone.
#[test]
fn older_view_zones_move_into_their_layouts_once() {
    let root = data_root();
    let ctx = Context::default();
    let mut a = launch(&root, &ctx);
    frames(&mut a, &ctx, 2);
    run(&mut a, &ctx, &["operandi.layout.saveAs Mine"]);
    drop(a);
    let state = root.join("layouts.json");
    let mut old: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&state).unwrap()).unwrap();
    old.as_object_mut().unwrap().remove("zones_in_layouts");
    std::fs::write(&state, old.to_string()).unwrap();
    let mut prefs = ZonePrefs::default();
    let mut keep = |layout: &str, zone, open, content| {
        let zones = prefs.layouts.entry(layout.into()).or_default();
        zones.insert(zone, Saved { open, content });
    };
    keep("Mine", Zone::Left, true, SHADER_TREE);
    keep("Model", Zone::Right, false, SHADER_TREE);
    keep(
        "UV",
        Zone::Lower,
        true,
        Content::Panel(PanelKind::Schematic),
    );
    keep("Deleted", Zone::Left, true, SHADER_TREE);
    let path = root.join("window-zones.json");
    prefs.save(&path).unwrap();
    let text = std::fs::read(&path).unwrap();

    let mut b = launch(&root, &ctx);
    frames(&mut b, &ctx, 2);
    assert_eq!(b.layouts.current, "Mine");
    assert_eq!(zone(&b, Zone::Left), SHOWN);
    run(&mut b, &ctx, &["layout.restore UV"]);
    assert!(zone(&b, Zone::Lower).0);
    run(&mut b, &ctx, &["layout.restore Model"]);
    assert_eq!(zone(&b, Zone::Right), (false, SHADER_TREE));
    assert!(
        !copy_path(&root, "Model").exists(),
        "a closed zone is no edit"
    );
    // Closed now, it stays closed at the next start.
    run(
        &mut b,
        &ctx,
        &["layout.restore Mine", "operandi.layout.zone zone:left"],
    );
    drop(b);
    let c = launch(&root, &ctx);
    assert!(!c.zone_saved(Zone::Left).open);
    assert_eq!(std::fs::read(&path).unwrap(), text);
}

/// LAY-49: a zone on a panel this build doesn't have keeps its place in the
/// file, and nothing else changes.
#[test]
fn a_zone_on_an_unknown_panel_stays_in_the_file() {
    let ctx = Context::default();
    let mut a = launch(&data_root(), &ctx);
    frames(&mut a, &ctx, 2);
    let mut doc = a.capture_layout().unwrap();
    let state = operandi_layout::ZoneState {
        open: true,
        show: "Panel From Later".into(),
    };
    doc.zones.insert("left".into(), state.clone());
    a.apply_layout_doc(&doc).unwrap();
    frames(&mut a, &ctx, 2);
    assert!(!zone(&a, Zone::Left).0);
    run(&mut a, &ctx, &["operandi.layout.zone zone:lower"]);
    assert!(zone(&a, Zone::Lower).0);
    assert_eq!(a.capture_layout().unwrap().zones["left"], state);
}

const SAVE_TO_PROJECT: &str = "operandi.project.savePreset preset:layout";
const LOAD_FROM_PROJECT: &str = "operandi.project.loadPreset preset:layout";

/// An app with a data folder and a project of its own to share layouts in.
fn in_project(project: &Path, ctx: &Context) -> (Operandi, PathBuf) {
    let root = data_root();
    let mut a = launch(&root, ctx);
    a.set_project(match Project::open(project) {
        Ok(p) => p,
        Err(_) => Project::create(project, "Shared").unwrap(),
    });
    frames(&mut a, ctx, 2);
    (a, root)
}

/// A layout saved to a project is the whole layout, so a colleague gets the
/// views, the zones and the folded sides too. It carried the side columns'
/// tabs and widths only.
#[test]
fn a_project_shares_the_whole_layout() {
    let project = data_root().join("project");
    let ctx = Context::default();
    let (mut a, _) = in_project(&project, &ctx);
    run(&mut a, &ctx, &["layout.restore UV"]);
    a.tool_split = 0.2;
    run(&mut a, &ctx, &[OPEN_SHADER_TREE]);
    run(&mut a, &ctx, &["operandi.bar.collapse bar:right on:true"]);
    run(&mut a, &ctx, &[SAVE_TO_PROJECT]);
    assert!(a.status.starts_with("Saved"), "{}", a.status);
    let shared = a.capture_layout().unwrap();
    drop(a);

    let (mut b, root) = in_project(&project, &ctx);
    let before = b.layouts.names();
    run(&mut b, &ctx, &[LOAD_FROM_PROJECT]);
    assert!(b.status.starts_with("Loaded"), "{}", b.status);
    // It lands on the open layout, as before, which keeps its own name.
    assert_eq!(b.layouts.current, "Model");
    assert_eq!(b.layouts.names(), before);
    let check = |b: &Operandi, when: &str| {
        assert_eq!(sides(b), (false, true, false), "{when}");
        assert_eq!(zone(b, Zone::Left), SHOWN, "{when}");
        let mut now = b.capture_layout().unwrap();
        now.name = shared.name.clone();
        now.order = shared.order;
        now.starred = shared.starred;
        assert!(now.same_arrangement(&shared), "{when}: {}", now.to_json());
    };
    check(&b, "loaded");
    run(&mut b, &ctx, &["layout.restore UV", "layout.restore Model"]);
    check(&b, "after a switch");
    drop(b);
    let mut c = launch(&root, &ctx);
    frames(&mut c, &ctx, 2);
    check(&c, "after a restart");
    c.reset_layout("Model");
    frames(&mut c, &ctx, 2);
    assert_eq!(
        sides(&c),
        NOTHING,
        "Reset Layout still knows the shipped one"
    );
}

/// A project saved by an older build sets the side columns, as it always
/// did, and leaves the rest of the open layout alone. Older builds can read
/// what this one saves.
#[test]
fn a_project_layout_from_an_older_build_still_loads() {
    let project = data_root().join("project");
    let ctx = Context::default();
    let (mut a, _) = in_project(&project, &ctx);
    run(&mut a, &ctx, &["layout.restore UV"]);
    a.tool_split = 0.2;
    a.scene_fraction = 0.4;
    a.upper_frame.active = 1;
    frames(&mut a, &ctx, 2);
    let path = project.join("workspaces/layout.json");
    std::fs::write(&path, a.layout_json(&ctx)).unwrap();
    run(&mut a, &ctx, &[SAVE_TO_PROJECT]);
    let read = |path: &Path| -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    };
    let old: serde_json::Value = serde_json::from_str(&a.layout_json(&ctx)).unwrap();
    let new = read(&path);
    for (key, value) in old.as_object().unwrap() {
        assert_eq!(&new[key], value, "{key}");
    }
    std::fs::write(&path, old.to_string()).unwrap();
    drop(a);

    let (mut b, root) = in_project(&project, &ctx);
    run(&mut b, &ctx, &["layout.restore UV"]);
    run(&mut b, &ctx, &["operandi.bar.collapse bar:right on:true"]);
    run(&mut b, &ctx, &[LOAD_FROM_PROJECT]);
    assert!(b.status.starts_with("Loaded"), "{}", b.status);
    assert!((b.tool_split - 0.2).abs() < 1e-3);
    assert!((b.scene_fraction - 0.4).abs() < 1e-3);
    assert_eq!(b.upper_frame.active, 1);
    assert_eq!(sides(&b), (false, true, false));
    drop(b);
    let c = launch(&root, &ctx);
    assert!((c.tool_split - 0.2).abs() < 1e-3, "after a restart");
}

/// A damaged file or one from a newer build changes nothing.
#[test]
fn a_project_layout_that_cant_be_read_changes_nothing() {
    let project = data_root().join("project");
    let ctx = Context::default();
    let (mut a, _) = in_project(&project, &ctx);
    let before = a.capture_layout().unwrap();
    let mut newer = serde_json::to_value(&before).unwrap();
    newer["version"] = 99.into();
    let mut broken = serde_json::to_value(&before).unwrap();
    broken["frame"] = "nothing".into();
    let path = project.join("workspaces/layout.json");
    for text in ["{not json".into(), newer.to_string(), broken.to_string()] {
        std::fs::write(&path, text).unwrap();
        run(&mut a, &ctx, &[LOAD_FROM_PROJECT]);
        assert!(!a.status.starts_with("Loaded"), "{}", a.status);
        assert!(a.capture_layout().unwrap().same_as(&before));
    }
}

/// A layout command typed in the docked Command field runs while the panels
/// draw. The tree out drawing was then put back over the layout it opened:
/// UV came up with every side panel twice, and was saved like that.
#[test]
fn a_layout_command_from_a_docked_panel_opens_the_layout_cleanly() {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = launch(&data_root(), &ctx);
    frames(&mut a, &ctx, 2);
    run(&mut a, &ctx, &["layout.restore UV"]);
    let uv = a.capture_layout().unwrap();
    run(&mut a, &ctx, &["layout.restore Model"]);
    ctx.memory_mut(|m| m.request_focus(Id::new("command-entry")));
    frames(&mut a, &ctx, 1);
    a.command = "layout.restore UV".into();
    let enter = Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    crate::tests::draw(&mut a, &ctx, vec2(1440., 900.), vec![enter]);
    frames(&mut a, &ctx, 2);
    assert_eq!(a.layouts.current, "UV", "{}", a.status);
    let now = a.capture_layout().unwrap();
    assert!(now.same_arrangement(&uv), "{}", now.to_json());
}
