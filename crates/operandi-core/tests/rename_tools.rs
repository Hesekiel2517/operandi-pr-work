//! The Rename tab's measured results (RENAME.md).
use operandi_core::{Command, Editor, Mode, command_line};

const NAMES: [&str; 3] = ["arm", "Arm", "arm_L"];

/// An editor with meshes called `names`, all selected in that order.
fn editor(names: &[&str]) -> (Editor, Vec<u64>) {
    let mut e = Editor::default();
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    let mut ids = Vec::new();
    for name in names {
        run(&mut e, &format!("mesh.new name:{{{name}}}")).unwrap();
        ids.push(e.scene.selection.item.unwrap());
    }
    pick(&mut e, &ids);
    (e, ids)
}

fn pick(e: &mut Editor, ids: &[u64]) {
    e.scene.selection.also = ids[..ids.len() - 1].to_vec().into();
    e.scene.selection.item = ids.last().copied();
    assert_eq!(e.scene.picked_items(), ids);
}

fn run(e: &mut Editor, line: &str) -> Result<(), String> {
    command_line::run_line(e, line)
        .expect("a command")
        .map(|_| ())
}

fn names(e: &Editor, ids: &[u64]) -> Vec<String> {
    let name = |id: &u64| e.scene.item(*id).unwrap().name.clone();
    ids.iter().map(name).collect()
}

/// The measured table, each line on a fresh arm, Arm, arm_L.
#[test]
fn the_measured_results() {
    for (line, want) in [
        ("rename.rename leg", ["leg", "leg (2)", "leg (3)"]),
        ("rename.searchAndReplace arm leg", ["leg", "Arm", "leg_L"]),
        (
            "rename.searchAndReplace arm leg true",
            ["leg", "leg (2)", "leg_L"],
        ),
        ("rename.searchAndReplace r rr", ["arrm", "Arrm", "arrm_L"]),
        ("rename.searchAndReplace arm", ["arm", "Arm", "_L"]),
        ("rename.searchAndReplace {} leg", NAMES),
        ("rename.searchAndReplace a.m leg", NAMES),
        (
            "rename.addNumericSuffix _ 1 1",
            ["arm_1", "Arm_2", "arm_L_3"],
        ),
        (
            "rename.addNumericSuffix _ 1 3",
            ["arm_001", "Arm_002", "arm_L_003"],
        ),
        (
            "rename.addNumericSuffix - 8 1",
            ["arm-8", "Arm-9", "arm_L-10"],
        ),
        (
            "rename.addNumericSuffix _ -5",
            ["arm_0", "Arm_1", "arm_L_2"],
        ),
        ("rename.addNumericSuffix", ["arm_0", "Arm_1", "arm_L_2"]),
        (
            "rename.addPrefixSuffix new _ prefix",
            ["new_arm", "new_Arm", "new_arm_L"],
        ),
        (
            "rename.addPrefixSuffix new _ suffix",
            ["arm_new", "Arm_new", "arm_L_new"],
        ),
        ("rename.stripCharacters start 1", ["rm", "rm (2)", "rm_L"]),
        ("rename.stripCharacters end 2", ["a", "A", "arm"]),
        ("rename.stripCharacters end 9", ["a", "A", "a (2)"]),
        ("rename.stripCharacters end 0", ["ar", "Ar", "arm_"]),
        ("rename.stripCharacters end -3", ["ar", "Ar", "arm_"]),
        ("rename.toLower", ["arm", "arm (2)", "arm_l"]),
        ("rename.toUpper", ["ARM", "ARM (2)", "ARM_L"]),
    ] {
        let (mut e, ids) = editor(&NAMES);
        let steps = e.history.undo.len();
        run(&mut e, line).unwrap();
        assert_eq!(names(&e, &ids), want, "{line}");
        // REN-14: one step, or none when no name changed.
        let step = usize::from(want != NAMES);
        assert_eq!(e.history.undo.len(), steps + step, "{line}");
        if step == 1 {
            e.dispatch(Command::Undo).unwrap();
            assert_eq!(names(&e, &ids), NAMES, "{line}");
        }
    }
    let (mut e, ids) = editor(&["a  b c"]);
    run(&mut e, "rename.removeWhitespace").unwrap();
    assert_eq!(names(&e, &ids), ["abc"]);
}

/// REN-11, REN-12: numbers go by selection, "(2)" by place in the scene.
#[test]
fn numbers_follow_the_selection_and_clashes_the_scene() {
    let (mut e, ids) = editor(&NAMES);
    pick(&mut e, &[ids[2], ids[0], ids[1]]);
    run(&mut e, "rename.addNumericSuffix").unwrap();
    assert_eq!(names(&e, &ids), ["arm_1", "Arm_2", "arm_L_0"]);
    e.dispatch(Command::Undo).unwrap();
    pick(&mut e, &[ids[2], ids[1], ids[0]]);
    run(&mut e, "rename.rename leg").unwrap();
    assert_eq!(names(&e, &ids), ["leg", "leg (2)", "leg (3)"]);
}

/// REN-01, REN-03, REN-13: only the selected items, in Polygons mode too,
/// and never an empty name.
#[test]
fn only_the_selection_and_never_empty() {
    let (mut e, ids) = editor(&["top", "under", "beside"]);
    e.dispatch(Command::SetParent {
        item: ids[1],
        parent: Some(ids[0]),
        keep_position: true,
    })
    .unwrap();
    pick(&mut e, &ids[..1]);
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    run(&mut e, "rename.toUpper").unwrap();
    assert_eq!(names(&e, &ids), ["TOP", "under", "beside"]);
    for line in [
        "rename.rename {  }",
        "rename.addPrefixSuffix {} _ prefix",
        "rename.addPrefixSuffix {} _ suffix",
        "rename.toLower type:vertexMap",
    ] {
        assert!(run(&mut e, line).is_err(), "{line}");
        assert_eq!(names(&e, &ids), ["TOP", "under", "beside"]);
    }
    e.scene.selection.item = None;
    e.scene.selection.also = Default::default();
    let why = run(&mut e, "rename.toLower").unwrap_err();
    assert_eq!(why, operandi_core::rename_tools::NOTHING_SELECTED);
}

/// Layers go along in the same undo step; an unknown one changes nothing.
#[test]
fn listed_layers_are_renamed_too() {
    let (mut e, ids) = editor(&NAMES);
    run(&mut e, "operandi.shader.addGroup tag:arm").unwrap();
    let tree = e.scene.render_shader_tree().into_owned();
    let group = tree.nodes.iter().find(|n| n.name == "arm").unwrap().id;
    let label = |e: &Editor| {
        let tree = e.scene.render_shader_tree();
        tree.get(group).unwrap().name.clone()
    };
    run(&mut e, &format!("rename.addNumericSuffix layers:{group}")).unwrap();
    assert_eq!(names(&e, &ids), ["arm_0", "Arm_1", "arm_L_2"]);
    assert_eq!(label(&e), "arm_3");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(names(&e, &ids), NAMES);
    assert_eq!(label(&e), "arm");
    assert!(run(&mut e, "rename.toUpper layers:999999").is_err());
    assert_eq!(names(&e, &ids), NAMES);
}
