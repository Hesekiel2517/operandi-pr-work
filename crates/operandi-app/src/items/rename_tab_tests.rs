use super::*;

/// Three meshes called `arm`, `Arm` and `arm_L`, selected in that order.
fn app() -> (Operandi, Vec<u64>) {
    let mut a = crate::tests::box_app();
    a.run(Command::Mode(Mode::Item));
    let mut ids = Vec::new();
    for name in ["arm", "Arm", "arm_L"] {
        a.execute(&format!("mesh.new name:{name}"));
        ids.push(a.editor.scene.selection.item.unwrap());
    }
    a.run(Command::SelectItem(Some(ids[0])));
    a.run(Command::ToggleItemSelection(ids[1]));
    a.run(Command::ToggleItemSelection(ids[2]));
    assert_eq!(a.editor.scene.picked_items(), ids);
    (a, ids)
}

fn names(a: &Operandi, ids: &[u64]) -> Vec<String> {
    let name = |id: &u64| a.editor.scene.item(*id).unwrap().name.clone();
    ids.iter().map(name).collect()
}

fn frame(a: &mut Operandi, ctx: &Context, input: egui::RawInput) {
    let _ = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| a.rename_fields(ui));
    });
}

/// The fields' first values, each button's line, and one undo step.
#[test]
fn every_button_runs_its_line_from_the_fields() {
    let (mut a, ids) = app();
    let f = RenameFields::default();
    a.execute(&Press::Number.line(&f));
    assert_eq!(
        names(&a, &ids),
        ["arm_0", "Arm_1", "arm_L_2"],
        "{}",
        a.status
    );
    a.run(Command::Undo);
    assert_eq!(names(&a, &ids), ["arm", "Arm", "arm_L"]);
    let f = RenameFields {
        text: "new".into(),
        text_separator: "_".into(),
        search: "arm".into(),
        replace: "leg".into(),
        ignore_case: true,
        ..f
    };
    for (press, want) in [
        (Press::Prefix, ["new_arm", "new_Arm", "new_arm_L"]),
        (Press::Suffix, ["arm_new", "Arm_new", "arm_L_new"]),
        (Press::Replace, ["leg", "leg (2)", "leg_L"]),
        (Press::FromStart, ["rm", "rm (2)", "rm_L"]),
        (Press::FromEnd, ["ar", "Ar", "arm_"]),
    ] {
        a.execute(&press.line(&f));
        assert_eq!(names(&a, &ids), want, "{press:?}: {}", a.status);
        a.run(Command::Undo);
    }
}

/// A name may hold quotes, braces and spaces; the line carries them.
#[test]
fn any_text_reaches_the_command_whole() {
    let (mut a, ids) = app();
    for text in ["a \"b\" c", "{", "} \"", "Left Arm"] {
        let f = RenameFields {
            to: text.into(),
            ..Default::default()
        };
        a.execute(&Press::Rename.line(&f));
        assert_eq!(names(&a, &ids)[0], text, "{}", a.status);
    }
}

/// REN-01/02: a picked Shader Tree layer is renamed with the items, in the
/// same undo step; nothing picked greys the buttons (REN-03).
#[test]
fn picked_layers_go_along_and_nothing_greys() {
    let (mut a, ids) = app();
    a.execute("operandi.shader.addGroup tag:Paint");
    let tree = a.editor.scene.render_shader_tree().into_owned();
    let group = tree.nodes.iter().find(|n| n.name == "Paint").unwrap().id;
    let layer = |a: &Operandi| {
        let tree = a.editor.scene.render_shader_tree();
        tree.get(group).unwrap().name.clone()
    };
    a.shading.selected = vec![group];
    a.execute("rename.toUpper");
    assert_eq!(names(&a, &ids), ["ARM", "ARM (2)", "ARM_L"], "{}", a.status);
    assert_eq!(layer(&a), "PAINT");
    a.run(Command::Undo);
    assert_eq!(names(&a, &ids), ["arm", "Arm", "arm_L"]);
    assert_eq!(layer(&a), "Paint");
    a.run(Command::SelectItem(None));
    assert!(
        a.line_enabled("rename.toLower"),
        "the layer is still picked"
    );
    a.shading.selected.clear();
    assert!(!a.line_enabled("rename.toLower"));
}

/// The tab is in the Setup set, draws its fields, and its Rename button
/// works by mouse. Utilities starts closed.
#[test]
fn the_tab_draws_and_its_button_clicks() {
    let (mut a, ids) = app();
    assert!(a.show_toolbox_tab(crate::toolbox::Category::Rename));
    assert_eq!(a.layouts.tool_set, crate::toolbox::ToolSet::Setup);
    assert!(a.create_folded.contains(UTILITIES));
    a.rename_tab.to = "leg".into();
    let ctx = Context::default();
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(320., 900.));
    let input = |events| egui::RawInput {
        screen_rect: Some(screen),
        events,
        ..Default::default()
    };
    frame(&mut a, &ctx, input(vec![]));
    frame(&mut a, &ctx, input(vec![]));
    let at = a.toolbox_rects["Rename"].center();
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    frame(&mut a, &ctx, input(vec![egui::Event::PointerMoved(at)]));
    frame(&mut a, &ctx, input(vec![button(true)]));
    frame(&mut a, &ctx, input(vec![button(false)]));
    assert_eq!(
        names(&a, &ids),
        ["leg", "leg (2)", "leg (3)"],
        "{}",
        a.status
    );
}
