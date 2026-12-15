//! Tools remember their last values across restarts (spec
//! tool-memory-2026-12-14, GitHub #1424): the spec's acceptance checks.
use crate::tests::box_app;
use crate::*;
use operandi_core::tool_memory::ToolMemory;

fn polygon_app() -> Operandi {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces = vec![0].into();
    a.editor.history.undo.clear();
    a
}

fn params(a: &Operandi) -> Parameters {
    a.editor
        .session
        .live
        .as_ref()
        .expect("a live tool")
        .params
        .clone()
}

/// Sets the live tool's values as the panel would, then drops it.
fn set_and_drop(a: &mut Operandi, change: impl FnOnce(&mut Parameters)) {
    let mut p = params(a);
    change(&mut p);
    a.run(Command::Preview(p));
    assert!(a.last_failure.is_none(), "{}", a.status);
    a.run(Command::Drop);
    assert!(a.editor.session.live.is_none(), "{}", a.status);
}

/// A relaunch: the memory written to disk, read back into a new app.
fn relaunch(a: &mut Operandi, name: &str) -> Operandi {
    a.sync_tool_memory();
    let dir = std::env::temp_dir().join(format!("operandi-tlm-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(tool_memory_sync::FILE);
    tool_memory_sync::save(&ToolMemory::of(&a.editor), &path).unwrap();
    let mut b = polygon_app();
    tool_memory_sync::load(&path).put(&mut b.editor);
    std::fs::remove_dir_all(&dir).unwrap();
    b
}

fn bevel_values(p: &Parameters) -> (f64, f64, u32) {
    (p.inset, p.shift, p.bevel.segments)
}

/// AC-1 (TLM-01, TLM-02): Bevel picked again shows its last values, also
/// after a relaunch, without applying them by itself.
#[test]
fn bevel_comes_back_with_its_last_values_after_a_relaunch() {
    let mut a = polygon_app();
    a.activate(Tool::Bevel);
    let factory = params(&a);
    set_and_drop(&mut a, |p| {
        p.inset = 0.1;
        p.shift = 0.2;
        p.bevel.segments = 3;
    });
    let base = a.editor.scene.clone();
    a.activate(Tool::Bevel);
    assert_eq!(bevel_values(&params(&a)), (0.1, 0.2, 3));
    assert_eq!(a.editor.scene, base, "picking it changes nothing");
    a.run(Command::Cancel);
    let mut b = relaunch(&mut a, "bevel");
    b.activate(Tool::Bevel);
    assert_eq!(bevel_values(&params(&b)), (0.1, 0.2, 3));
    assert_ne!(bevel_values(&factory), (0.1, 0.2, 3));
}

/// AC-2 (TLM-10): Ctrl+D puts the tool back to its factory values, and
/// those are what it remembers, after a relaunch too.
#[test]
fn reset_is_what_the_tool_remembers_next() {
    let mut a = polygon_app();
    a.activate(Tool::Bevel);
    let factory = bevel_values(&params(&a));
    set_and_drop(&mut a, |p| {
        p.inset = 0.1;
        p.bevel.segments = 3;
    });
    a.activate(Tool::Bevel);
    a.execute("Reset Tool Attributes");
    assert_eq!(bevel_values(&params(&a)), factory, "{}", a.status);
    a.run(Command::Drop);
    let mut b = relaunch(&mut a, "reset");
    b.activate(Tool::Bevel);
    assert_eq!(bevel_values(&params(&b)), factory);
}

/// AC-3 (TLM-04): Move and Rotate keep their own options.
#[test]
fn move_and_rotate_keep_their_own_options() {
    let mut a = polygon_app();
    a.activate(Tool::Rotate);
    set_and_drop(&mut a, |p| p.slip_uvs = true);
    a.activate(Tool::Move);
    assert!(!params(&a).slip_uvs, "Move keeps its own");
    a.run(Command::Cancel);
    a.activate(Tool::Rotate);
    assert!(params(&a).slip_uvs, "Rotate remembers");
}

/// TLM-06: a transform remembers its options, never its amount.
#[test]
fn move_starts_each_use_at_rest() {
    let mut a = polygon_app();
    a.activate(Tool::Move);
    set_and_drop(&mut a, |p| {
        p.delta = DVec3::new(1., 0., 0.);
        p.slip_uvs = true;
    });
    let moved = a.editor.scene.clone();
    a.activate(Tool::Move);
    assert_eq!(params(&a).delta, DVec3::ZERO);
    assert!(params(&a).slip_uvs);
    assert_eq!(a.editor.scene, moved, "nothing moves again by itself");
}

#[test]
fn polygon_extrude_starts_each_use_with_zero_extent() {
    let mut a = polygon_app();
    a.activate(Tool::Extrude);
    let mut p = params(&a);
    p.extent = DVec3::new(0.1, 0.2, 0.5);
    p.extrude_sides = 3;
    a.run(Command::ConfigureExtrude(p));
    assert!(a.last_failure.is_none(), "{}", a.status);
    let base = a.editor.scene.clone();
    a.run(Command::Apply);
    assert!(a.last_failure.is_none(), "{}", a.status);
    assert_ne!(a.editor.scene, base, "the first extrusion applied");
    a.run(Command::Drop);
    assert!(a.editor.session.live.is_none(), "{}", a.status);

    let extruded = a.editor.scene.clone();
    a.activate(Tool::Extrude);
    assert_eq!(params(&a).extent, DVec3::ZERO);
    assert_eq!(params(&a).extrude_sides, 3);
    assert_eq!(a.editor.scene, extruded, "picking it changes nothing");
}

/// AC-5 (TLM-07, TLM-14): a new document keeps the tools' memory.
#[test]
fn another_scene_keeps_the_memory() {
    let mut a = polygon_app();
    a.sync_tool_memory();
    a.activate(Tool::Bevel);
    set_and_drop(&mut a, |p| p.bevel.segments = 4);
    a.sync_tool_memory();
    // A path that makes a new editor without handing over the memory: the
    // next frame does.
    let scene = a.editor.scene.clone();
    a.editor = Editor {
        scene,
        ..Default::default()
    };
    a.sync_tool_memory();
    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces = vec![0].into();
    a.activate(Tool::Bevel);
    assert_eq!(params(&a).bevel.segments, 4);
}

/// TLM-15: Reset All Tool Settings forgets every tool's values.
#[test]
fn reset_all_forgets_every_tool() {
    let mut a = polygon_app();
    a.sync_tool_memory();
    assert!(a.tools_remember_anything(), "the Cube box_app drew");
    a.activate(Tool::Bevel);
    set_and_drop(&mut a, |p| p.bevel.segments = 4);
    a.activate(Tool::Rotate);
    set_and_drop(&mut a, |p| p.slip_uvs = true);
    a.sync_tool_memory();
    assert!(a.tools_remember_anything());
    a.reset_all_tool_settings();
    assert!(!a.tools_remember_anything());
    a.activate(Tool::Rotate);
    assert!(!params(&a).slip_uvs);
}

#[test]
fn the_data_folder_file_is_named_once() {
    let a = Operandi::empty();
    assert!(
        a.environment
            .paths()
            .tool_memory()
            .ends_with(tool_memory_sync::FILE)
    );
}

/// Builder notes: a file that doesn't read is no memory, not a refusal.
#[test]
fn an_unreadable_file_starts_from_the_factory_values() {
    let dir = std::env::temp_dir().join(format!("operandi-tlm-bad-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(tool_memory_sync::FILE);
    std::fs::write(&path, b"{\"presets\": {\"LiveTools\": 7}, \"fields\": []}").unwrap();
    let memory = tool_memory_sync::load(&path);
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(memory == ToolMemory::fresh());
}
