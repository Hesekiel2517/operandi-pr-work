//! Command regions (CONTROLS.md, the tables of "Assign, change, add,
//! clear" and "Selecting regions").
use crate::mesh_stack_tools::{cube as cube_mesh, with_base};
use operandi_core::command_regions::{
    COLOR, CommandRegion, RegionEdit, RegionSelect, may_run, region_of,
};
use operandi_core::{Command, Editor, Mode, command_exec, command_registry};

fn region(name: &str) -> CommandRegion {
    CommandRegion {
        name: name.into(),
        item: None,
        command: "Rotate".into(),
        color: COLOR,
    }
}

/// A cube with region R1 on polygons 1 and 2.
fn cube() -> Editor {
    let (mut e, _) = with_base(cube_mesh());
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    pick(&mut e, &[1, 2]);
    run(&mut e, RegionEdit::Assign(region("R1"))).unwrap();
    e
}

fn pick(e: &mut Editor, faces: &[u32]) {
    e.scene.selection.faces = faces.to_vec().into();
}

fn run(e: &mut Editor, edit: RegionEdit) -> Result<(), String> {
    e.dispatch(Command::CommandRegion(edit))
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn held(e: &Editor) -> Vec<Option<String>> {
    let mesh = &e.scene.items[0].mesh;
    (0..6)
        .map(|f| region_of(&mesh.attributes, f).map(str::to_owned))
        .collect()
}

fn named(names: [&str; 6]) -> Vec<Option<String>> {
    (names.iter())
        .map(|n| (!n.is_empty()).then(|| (*n).to_owned()))
        .collect()
}

#[test]
fn assign_labels_the_polygons_and_keeps_the_selection() {
    let mut e = cube();
    assert_eq!(held(&e), named(["", "R1", "R1", "", "", ""]));
    assert_eq!(*e.scene.selection.faces, [1, 2]);
    // A polygon is in one region only, and an empty region goes.
    run(&mut e, RegionEdit::Assign(region("R2"))).unwrap();
    assert_eq!(held(&e), named(["", "R2", "R2", "", "", ""]));
    assert_eq!(e.scene.items[0].common.command_regions.len(), 1);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(held(&e), named(["", "R1", "R1", "", "", ""]));
}

#[test]
fn assign_needs_polygons_and_something_to_do() {
    let mut e = cube();
    let nothing = CommandRegion {
        command: String::new(),
        ..region("R3")
    };
    assert!(run(&mut e, RegionEdit::Assign(nothing)).is_err());
    pick(&mut e, &[]);
    assert!(run(&mut e, RegionEdit::Assign(region("R3"))).is_err());
    e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
    assert!(run(&mut e, RegionEdit::Assign(region("R3"))).is_err());
    assert_eq!(held(&e), named(["", "R1", "R1", "", "", ""]));
}

#[test]
fn add_and_clear_work_on_the_selected_polygons() {
    let mut e = cube();
    pick(&mut e, &[3]);
    assert!(run(&mut e, RegionEdit::Join).is_err());
    run(&mut e, RegionEdit::Clear).unwrap();
    assert_eq!(held(&e), named(["", "R1", "R1", "", "", ""]));
    pick(&mut e, &[1, 3]);
    run(&mut e, RegionEdit::Join).unwrap();
    assert_eq!(held(&e), named(["", "R1", "R1", "R1", "", ""]));
    pick(&mut e, &[1, 2]);
    run(&mut e, RegionEdit::Clear).unwrap();
    assert_eq!(held(&e), named(["", "", "", "R1", "", ""]));
    run(&mut e, RegionEdit::ClearNamed("R1".into())).unwrap();
    assert_eq!(held(&e), named([""; 6]));
    assert!(e.scene.items[0].common.command_regions.is_empty());
}

#[test]
fn each_field_changes_only_its_own_part() {
    let mut e = cube();
    let item = e.scene.items[0].id;
    pick(&mut e, &[1]);
    run(&mut e, RegionEdit::Rename("Hand".into())).unwrap();
    run(&mut e, RegionEdit::Item(Some(item))).unwrap();
    run(&mut e, RegionEdit::Command("Move".into())).unwrap();
    run(&mut e, RegionEdit::Color([1., 0., 0.])).unwrap();
    assert_eq!(held(&e), named(["", "Hand", "Hand", "", "", ""]));
    let expected = CommandRegion {
        name: "Hand".into(),
        item: Some(item),
        command: "Move".into(),
        color: [1., 0., 0.],
    };
    assert_eq!(e.scene.picked_command_region(), Some(&expected));
    assert!(run(&mut e, RegionEdit::Color([2., 0., 0.])).is_err());
}

#[test]
fn selecting_grows_from_the_selected_polygons() {
    use RegionSelect::{Add, Remove, Set, Toggle};
    let table: [(RegionSelect, &[u32], &[u32]); 4] = [
        (Set, &[1, 2], &[]),
        (Add, &[1, 3, 2], &[3]),
        (Remove, &[3], &[3]),
        (Toggle, &[3, 2], &[3]),
    ];
    for (how, from_both, from_outside) in table {
        for (start, want) in [([1, 3].as_slice(), from_both), (&[3], from_outside)] {
            let mut e = cube();
            pick(&mut e, start);
            run(&mut e, RegionEdit::Select(how)).unwrap();
            assert_eq!(&*e.scene.selection.faces, want, "{how:?} from {start:?}");
        }
    }
    let named: [(RegionSelect, &[u32]); 4] = [
        (Set, &[1, 2]),
        (Add, &[3, 1, 2]),
        (Remove, &[3]),
        (Toggle, &[3, 1, 2]),
    ];
    for (how, want) in named {
        let mut e = cube();
        pick(&mut e, &[3]);
        run(&mut e, RegionEdit::SelectNamed("R1".into(), how)).unwrap();
        assert_eq!(&*e.scene.selection.faces, want, "by name, {how:?}");
    }
}

#[test]
fn a_region_runs_tools_and_undoable_commands_only() {
    for line in ["Rotate", "Move"] {
        assert_eq!(may_run(line), Ok(()), "{line}");
    }
    for line in ["app.quit", "scene.save", "no.such.command", "Rotate; Move"] {
        assert!(may_run(line).is_err(), "{line}");
    }
}

/// The regions are saved, and deleting polygons renumbers them.
#[test]
fn regions_follow_their_polygons_and_the_file() {
    let mut e = cube();
    pick(&mut e, &[1]);
    e.dispatch(Command::DeleteComponents).unwrap();
    assert_eq!(held(&e)[..5], named(["", "R1", "", "", "", ""])[..5]);
    let saved = serde_json::to_string(&e.scene).unwrap();
    let back: operandi_core::Scene = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        back.items[0].common.command_regions,
        e.scene.items[0].common.command_regions
    );
    assert_eq!(region_of(&back.items[0].mesh.attributes, 1), Some("R1"));
}

/// Nothing a region may run takes a file: a scene from someone else must not
/// reach the disk through a click.
#[test]
fn no_region_command_takes_a_file() {
    for name in ["backdrop.image", "operandi.form.setIcon", "texture.setIMap"] {
        assert!(may_run(name).is_err(), "{name}");
    }
    let mut found = Vec::new();
    for entry in command_registry::COMMANDS.iter() {
        if may_run(entry.name).is_err() {
            continue;
        }
        // Whatever the argument is called, its description says file.
        let spec = command_exec::spec(entry.name);
        for arg in spec.iter().flat_map(|s| s.args.iter()) {
            let about = arg.about.to_ascii_lowercase();
            let says = about.split(|c: char| !c.is_alphanumeric());
            // These two speak of files without taking one.
            let harmless = entry.name.starts_with("rename.") && arg.name == "type"
                || entry.name == "operandi.graph.kinds";
            if !harmless
                && arg.kind == "string"
                && says.clone().any(|w| ["file", "folder", "url"].contains(&w))
            {
                found.push(format!("{} {}: {}", entry.name, arg.name, arg.about));
            }
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}
