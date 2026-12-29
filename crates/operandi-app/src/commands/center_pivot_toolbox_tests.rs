//! The Dynamic Toolbox has tools in Center and Pivot modes, and every one
//! works there (#2905, Jason, 2026-12-29).
use super::items_toolbox_tests::lines;
use crate::form::command_form::{self as cf, Item};
use crate::*;

fn app_with_forms() -> Operandi {
    let ctx = Context::default();
    let mut a = crate::layouts_tests::launch(&crate::layouts_tests::data_root(), &ctx);
    a.load_palettes();
    a
}

/// The section headers the Dynamic Toolbox draws now.
fn sections(a: &Operandi) -> Vec<String> {
    cf::plan(&a.forms, "toolbox.dynamic", a.form_level(), &|l| {
        a.line_enabled(l)
    })
    .into_iter()
    .filter_map(|item| match item {
        Item::Section { label, .. } => Some(label),
        _ => None,
    })
    .collect()
}

/// Two selected cubes, the second picked last. The first one's center and
/// pivot sit off its box; the second one's are moved and turned.
fn two_cubes(mode: Mode) -> (Operandi, u64, u64) {
    let mut a = Operandi::empty();
    a.execute("Cube New Unit");
    let first = a.editor.scene.selection.item.unwrap();
    a.run(Command::Mode(Mode::Item));
    a.execute("transform.channel name:pos.X value:3");
    a.execute("transform.channel name:pos.Y value:2");
    a.execute("transform.channel name:pos.Z value:1");
    a.execute("transform.freeze all");
    a.execute("Cube New Unit");
    let second = a.editor.scene.selection.item.unwrap();
    a.run(Command::Mode(Mode::Item));
    a.execute("transform.channel name:pos.Z value:-4");
    a.execute("transform.channel name:rot.Y value:0.5");
    // Turning an item leaves its pivot's turn alone.
    a.run(Command::Mode(Mode::Pivot));
    a.execute("operandi.transform.setRotation mode:world y:0.5");
    a.run(Command::SelectItem(Some(first)));
    a.run(Command::ToggleItemSelection(second));
    a.run(Command::Mode(mode));
    assert_eq!(a.editor.scene.picked_items(), [first, second]);
    (a, first, second)
}

/// Where the points of item `id` are in the world.
fn points(a: &Operandi, id: u64) -> Vec<DVec3> {
    let world = a.editor.scene.world_matrix(id).unwrap();
    let mesh = &a.editor.scene.item(id).unwrap().mesh;
    mesh.vertices
        .iter()
        .map(|p| world.transform_point3(*p))
        .collect()
}

#[test]
fn every_tool_works_in_its_mode_and_the_mesh_stays() {
    let forms = app_with_forms();
    for (mode, form) in [
        (Mode::Center, "toolbox.center"),
        (Mode::Pivot, "toolbox.pivot"),
    ] {
        let lines = lines(&forms.forms.get(form).expect("shipped").controls);
        assert_eq!(lines.len(), 9, "{lines:?}");
        for line in lines {
            let (mut a, first, _) = two_cubes(mode);
            let (before, stood) = (a.editor.scene.clone(), points(&a, first));
            a.last_failure = None;
            assert!(a.line_enabled(&line), "{line} is greyed");
            a.execute(&line);
            assert!(a.last_failure.is_none(), "{line}: {}", a.status);
            assert!(a.editor.scene != before, "{line} did nothing");
            assert_eq!(a.editor.scene.selection.mode, mode, "{line}");
            for (p, q) in stood.iter().zip(points(&a, first)) {
                assert!(p.distance(q) < 1e-9, "{line} moved the mesh");
            }
            a.run(Command::Undo);
            assert_eq!(a.editor.scene.items, before.items, "{line} undoes");
        }
    }
}

#[test]
fn center_and_pivot_modes_each_show_their_own_tools() {
    let mut a = app_with_forms();
    a.execute("Cube New Unit");
    a.run(Command::Mode(Mode::Center));
    assert_eq!(sections(&a), ["Center to Bounding Box", "Match"]);
    a.run(Command::Mode(Mode::Pivot));
    assert_eq!(sections(&a), ["Pivot to Bounding Box", "Match"]);
    a.run(Command::Mode(Mode::Item));
    assert!(sections(&a).contains(&"Center and Pivot".to_owned()));
}
