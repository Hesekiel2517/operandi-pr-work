//! The Skeleton tool in the app (SK-10..19): presses and drags in a view
//! run `operandi.skel.*` lines; a press that drags is one undo step.
use crate::tests::box_app;
use crate::*;

fn rect() -> Rect {
    Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.))
}

fn screen(a: &Operandi, p: DVec3) -> Pos2 {
    a.camera.projector(rect()).project(p).unwrap().0
}

fn joints(a: &Operandi) -> Vec<u64> {
    a.editor
        .scene
        .items
        .iter()
        .filter(|i| i.is_joint())
        .map(|i| i.id)
        .collect()
}

fn world(a: &Operandi, id: u64) -> DVec3 {
    a.editor.scene.world_matrix(id).unwrap().w_axis.truncate()
}

fn click(a: &mut Operandi, at: DVec3, shift: bool) -> Option<input::GestureKind> {
    let at = screen(a, at);
    let m = egui::Modifiers {
        shift,
        ..Default::default()
    };
    let g = a.skeleton_press(at, rect(), m);
    if let Some(input::GestureKind::Skeleton(d)) = &g {
        let d = d.clone();
        a.skeleton_release(&d);
    }
    g
}

fn tool_app() -> Operandi {
    crate::anim_switch::set_for_test(true);
    let mut a = box_app();
    a.execute("operandi.skel.tool");
    assert!(a.skeleton_active());
    a
}

#[test]
fn sk10_sk11_clicks_chain_joints_through_the_middle_of_the_mesh() {
    let mut a = tool_app();
    // Top view over the 2 m box: halfway between its top and bottom.
    click(&mut a, DVec3::ZERO, false);
    let j = joints(&a);
    assert_eq!(j.len(), 1);
    assert!(
        world(&a, j[0]).distance(DVec3::ZERO) < 1e-6,
        "{}",
        world(&a, j[0])
    );
    click(&mut a, DVec3::new(0.5, 0., 0.), false);
    let j = joints(&a);
    assert_eq!(a.editor.scene.item(j[1]).unwrap().parent, Some(j[0]));
    // Shift starts a new chain.
    click(&mut a, DVec3::new(-0.5, 0., 0.5), true);
    let j = joints(&a);
    assert_eq!(a.editor.scene.item(j[2]).unwrap().parent, None);
    // Off the model: the work plane.
    click(&mut a, DVec3::new(3., 0., 0.), false);
    assert_eq!(joints(&a).len(), 4);
}

#[test]
fn sk19_a_dragged_click_is_one_undo_step() {
    let mut a = tool_app();
    let steps = a.editor.history.undo.len();
    let start = screen(&a, DVec3::ZERO);
    let Some(input::GestureKind::Skeleton(d)) = a.skeleton_press(start, rect(), Default::default())
    else {
        panic!("a joint press");
    };
    for k in 1..=5 {
        let to = screen(&a, DVec3::new(0.1 * k as f64, 0., 0.));
        a.skeleton_drag(&d, start, to, rect());
    }
    a.skeleton_release(&d);
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    assert!((world(&a, d.joint).x - 0.5).abs() < 1e-6);
    a.run(Command::Undo);
    assert!(joints(&a).is_empty());
}

#[test]
fn sk10_clicking_a_joint_grows_a_branch_and_delete_mode_removes() {
    let mut a = tool_app();
    click(&mut a, DVec3::ZERO, false);
    click(&mut a, DVec3::new(0.5, 0., 0.), false);
    let root = joints(&a)[0];
    click(&mut a, DVec3::ZERO, false);
    assert_eq!(a.skeleton.current, Some(root));
    click(&mut a, DVec3::new(0., 0., 0.5), false);
    let j = joints(&a);
    assert_eq!(j.len(), 3);
    assert_eq!(a.editor.scene.item(j[2]).unwrap().parent, Some(root));
    a.skeleton.mode = skeleton_tool_ui::SkelMode::Delete;
    click(&mut a, DVec3::new(0.5, 0., 0.), false);
    assert_eq!(joints(&a).len(), 2);
}

#[test]
fn the_tool_window_draws() {
    let ctx = Context::default();
    let mut a = tool_app();
    click(&mut a, DVec3::ZERO, false);
    let _ = crate::tests::draw(&mut a, &ctx, egui::vec2(1400., 900.), vec![]);
    a.execute("operandi.skel.tool");
    assert!(!a.skeleton_active());
}

/// The box with a two-joint chain inside it (Top view: the box is 2 m).
fn rigged() -> (Operandi, u64) {
    let mut a = tool_app();
    a.execute("operandi.skel.add position:-0.5,0,0");
    let root = joints(&a)[0];
    a.execute(&format!("operandi.skel.add position:0.5,0,0 parent:{root}"));
    let mesh = a
        .editor
        .scene
        .items
        .iter()
        .find(|i| i.is_mesh())
        .unwrap()
        .id;
    a.editor.scene.select_item(Some(mesh));
    a.editor.scene.toggle_item(root);
    (a, mesh)
}

#[test]
fn sk02_the_bind_dialog_needs_setup() {
    let (mut a, _) = rigged();
    a.execute("operandi.skin.bindDialog");
    assert!(a.skeleton.bind.is_none());
    assert_eq!(a.status, operandi_core::skin_bind::NEEDS_SETUP);
}

#[test]
fn sk20_the_bind_dialog_runs_one_bind_line() {
    let (mut a, mesh) = rigged();
    a.execute("operandi.anim.setup on:true");
    a.execute("operandi.skin.bindDialog");
    let d = a.skeleton.bind.as_ref().expect("open");
    let line = skeleton_tool_ui_bind_line(d);
    assert!(
        line.starts_with("operandi.skin.bind type:heat falloff:medium segments:true"),
        "{line}"
    );
    let steps = a.editor.history.undo.len();
    a.execute(&line);
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    assert!(operandi_core::skin_commands::skin_op(&a.editor.scene, mesh).is_ok());
    let ctx = Context::default();
    let _ = crate::tests::draw(&mut a, &ctx, egui::vec2(1400., 900.), vec![]);
}

fn skeleton_tool_ui_bind_line(d: &form::Dialog) -> String {
    crate::bind_dialog_ui::bind_line(&d.values)
}

#[test]
fn sk40_selecting_a_bound_joint_selects_its_map() {
    let (mut a, mesh) = rigged();
    a.execute("operandi.anim.setup on:true");
    a.execute(
        &crate::bind_dialog_ui::bind_line(&a.form_dialog("Bind", Vec::new()).values)
            .replace("type:heat", "type:distance"),
    );
    assert!(
        operandi_core::skin_commands::skin_op(&a.editor.scene, mesh).is_ok(),
        "{}",
        a.status
    );
    let root = joints(&a)[0];
    a.editor.scene.select_item(Some(root));
    a.joint_selects_its_map();
    let (_, map) = operandi_core::skin_weights::map_for_joint(&a.editor.scene, root).unwrap();
    assert_eq!(a.editor.selected_weight_map.as_deref(), Some(map.as_str()));
}

/// IK-50..54 in the app: drag a chain's end with the Pose tool.
#[test]
fn ik51_pose_tool_drag_pin_and_one_step() {
    let mut a = tool_app();
    a.execute("operandi.skel.tool");
    for (k, x) in [0., 0.5, 1.0].iter().enumerate() {
        let parent = joints(&a).last().copied();
        let mut line = format!("operandi.skel.add position:{x},0,0 preserveAlignment:true");
        if k > 0 {
            line.push_str(&format!(" parent:{}", parent.unwrap()));
        }
        a.execute(&line);
    }
    let j = joints(&a);
    a.editor.scene.select_item(Some(j[0]));
    a.execute("operandi.pose.tool");
    assert!(a.pose_active());
    // Right-click the middle joint: pinned; right-click empty: released.
    let mid = screen(&a, world(&a, j[1]));
    a.pose_press(mid, rect(), PointerButton::Secondary, Default::default());
    assert_eq!(a.pose.pins, vec![j[1]]);
    a.pose_press(
        Pos2::new(5., 5.),
        rect(),
        PointerButton::Secondary,
        Default::default(),
    );
    assert!(a.pose.pins.is_empty());
    let steps = a.editor.history.undo.len();
    let start = screen(&a, world(&a, j[2]));
    let Some(input::GestureKind::Pose(d)) =
        a.pose_press(start, rect(), PointerButton::Primary, Default::default())
    else {
        panic!("a pose press");
    };
    for k in 1..=4 {
        let to = screen(&a, DVec3::new(1.0 - 0.05 * k as f64, 0., 0.2 * k as f64));
        a.pose_drag(&d, start, to, rect());
    }
    a.pose_release(&d);
    assert_eq!(a.editor.history.undo.len(), steps + 1, "one step");
    assert!(
        world(&a, j[2]).distance(DVec3::new(1., 0., 0.)) > 0.1,
        "{}",
        world(&a, j[2])
    );
    let ctx = Context::default();
    let _ = crate::tests::draw(&mut a, &ctx, egui::vec2(1400., 900.), vec![]);
}

/// MU-61, MU-62: a locator joins the skin, and the Fill by Distance
/// dialog runs one fill line for it.
#[test]
fn mu62_the_fill_by_distance_dialog_runs_one_fill_line() {
    let (mut a, mesh) = rigged();
    a.execute("operandi.anim.setup on:true");
    a.execute(&format!(
        "operandi.skin.bind items:{mesh} root:{} type:distance",
        joints(&a)[0]
    ));
    assert!(operandi_core::skin_commands::skin_op(&a.editor.scene, mesh).is_ok());
    let at = glam::DVec3::new(0.25, 0., 0.);
    let bump = operandi_core::character_rig::add_locator(
        &mut a.editor.scene,
        operandi_core::locator::LocatorKind::Group,
        "Bump",
        None,
        at,
    )
    .unwrap();
    // The item, then the bound mesh (MU-61).
    a.editor.scene.select_item(Some(bump));
    a.editor.scene.toggle_item(mesh);
    a.execute("operandi.skin.addInfluence");
    let (_, v) = operandi_core::skin_commands::skin_op(&a.editor.scene, mesh).unwrap();
    assert_eq!(v.joints.last(), Some(&bump), "{}", a.status);
    a.execute("operandi.skin.fillByDistanceDialog");
    let (d, target) = a.skeleton.fill.as_ref().expect("open");
    let line = crate::influence_dialog_ui::fill_line(&d.values, target);
    assert_eq!(line, "operandi.skin.fillByDistance radius:0.1");
    let steps = a.editor.history.undo.len();
    a.execute(&line.replace("radius:0.1", "radius:5"));
    assert_eq!(a.editor.history.undo.len(), steps + 1, "{}", a.status);
    let weights = &a
        .editor
        .scene
        .item(mesh)
        .unwrap()
        .mesh
        .attributes
        .point_weights;
    assert!(!weights["Bump"].is_empty());
    let ctx = Context::default();
    let _ = crate::tests::draw(&mut a, &ctx, egui::vec2(1400., 900.), vec![]);
}
