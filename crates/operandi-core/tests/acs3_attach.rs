//! Auto Rig rigid meshes, bind proxies and resolutions (ACS3 port,
//! `acs3_attach.rs`): attached items follow their joint and stay put
//! when detached, proxies are cut from the bind weights or boxed along
//! the bones, and a resolution shows its meshes and hides the others';
//! each one undo step, saved and reopened.
use glam::DVec3;
use operandi_core::character_rig::{self, CharacterRig};
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn err(e: &mut Editor, text: &str) -> String {
    command_line::run_line(e, text)
        .expect("headless")
        .expect_err("should be refused")
}

fn rig(e: &Editor) -> CharacterRig {
    e.scene.character_rigs().last().expect("a rig").clone()
}

fn joint(e: &Editor, role: &str) -> u64 {
    rig(e)
        .joint(role)
        .unwrap_or_else(|| panic!("no joint {role}"))
}

fn at(e: &Editor, id: u64) -> DVec3 {
    rig_commands::evaluated_world(&e.scene, id)
        .w_axis
        .truncate()
}

fn near(a: DVec3, b: DVec3) {
    assert!(a.distance(b) < 1e-6, "{a} vs {b}");
}

fn steps(e: &Editor) -> usize {
    e.history.undo.len()
}

fn hidden(e: &Editor, id: u64) -> bool {
    character_rig::hidden_by_context(&e.scene, id)
}

/// A new mesh item: a box `size` wide centred at `at`.
fn add_box(e: &mut Editor, at: DVec3, size: DVec3, segments: [u32; 3]) -> u64 {
    e.scene.new_mesh().unwrap();
    let mesh = e.scene.items.last().unwrap().id;
    e.scene.item_mut(mesh).unwrap().mesh = primitive::segmented_cube(at, size, segments)
        .unwrap()
        .into();
    mesh
}

/// A built Biped fitted to a box body, the body bound.
fn bound_rig() -> (Editor, u64) {
    let mut e = Editor::default();
    ok(&mut e, "operandi.acs.rigAdd height:1.8");
    let body = add_box(
        &mut e,
        DVec3::new(0., 0.9, 0.),
        DVec3::new(1.2, 1.8, 0.3),
        [6, 18, 2],
    );
    ok(&mut e, &format!("operandi.acs.guideFit mesh:{body}"));
    ok(&mut e, "operandi.acs.build");
    ok(&mut e, &format!("operandi.acs.meshAssign items:{body}"));
    e.scene.select_item(None);
    ok(&mut e, "operandi.acs.bind type:distance");
    (e, body)
}

/// Moves the rig's root by `by` in Animate.
fn move_rig(e: &mut Editor, by: DVec3) {
    ok(e, "operandi.acs.context context:animate");
    let root = rig(e).root;
    e.scene.item_mut(root).unwrap().transform.translation += by;
}

#[test]
fn a_rigid_mesh_follows_its_joint_and_stays_put_when_detached() {
    let (mut e, _) = bound_rig();
    let head = joint(&e, "head.C.base");
    let hat = add_box(&mut e, DVec3::ZERO, DVec3::splat(0.2), [1, 1, 1]);
    e.scene.item_mut(hat).unwrap().transform.translation = DVec3::new(0., 1.9, 0.);
    let start = at(&e, hat);
    let before = steps(&e);
    ok(
        &mut e,
        &format!("operandi.acs.rigidAttach items:{hat} joint:head.C.base"),
    );
    assert_eq!(steps(&e), before + 1);
    let r = rig(&e);
    assert_eq!(r.attachments.len(), 1);
    assert_eq!(r.attachments[0].kind.name(), "rigid");
    assert_eq!(r.attachments[0].joint, head);
    // Attaching doesn't move it.
    near(at(&e, hat), start);
    // It follows the rig.
    move_rig(&mut e, DVec3::new(1., 0., 0.));
    near(at(&e, hat), start + DVec3::new(1., 0., 0.));
    // Rig items and non-joints are refused.
    assert!(
        err(
            &mut e,
            &format!("operandi.acs.rigidAttach items:{} joint:{head}", r.root)
        )
        .contains("attached")
    );
    assert!(
        err(
            &mut e,
            &format!("operandi.acs.rigidAttach items:{hat} joint:{hat}")
        )
        .contains("joint")
    );
    // Detach keeps it where the rig had it.
    let posed = at(&e, hat);
    ok(&mut e, &format!("operandi.acs.detach items:{hat}"));
    assert!(rig(&e).attachments.is_empty());
    near(at(&e, hat), posed);
    near(e.scene.world_matrix(hat).unwrap().w_axis.truncate(), posed);
    assert!(err(&mut e, &format!("operandi.acs.detach items:{hat}")).contains("isn't attached"));
    // Undo attaches it again.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(rig(&e).attachments.len(), 1);
}

#[test]
fn deleted_attached_items_leave_the_rig() {
    let (mut e, _) = bound_rig();
    let hat = add_box(
        &mut e,
        DVec3::new(0., 1.9, 0.),
        DVec3::splat(0.2),
        [1, 1, 1],
    );
    ok(
        &mut e,
        &format!("operandi.acs.rigidAttach items:{hat} joint:head.C.base"),
    );
    e.scene.select_item(Some(hat));
    e.dispatch(Command::DeleteItem).unwrap();
    assert!(rig(&e).attachments.is_empty());
}

#[test]
fn proxies_are_cut_from_the_weights_and_shown_in_their_own_resolution() {
    let (mut e, body) = bound_rig();
    let before = steps(&e);
    ok(&mut e, "operandi.acs.proxyAutoSetup");
    assert_eq!(steps(&e), before + 1);
    let r = rig(&e);
    let proxies: Vec<u64> = r
        .attachments
        .iter()
        .filter(|a| a.kind.name() == "proxy")
        .map(|a| a.item)
        .collect();
    assert!(proxies.len() > 3, "{proxies:?}");
    // Every polygon lands in exactly one proxy.
    let polys: usize = proxies
        .iter()
        .map(|&p| e.scene.item(p).unwrap().mesh.open().faces.len())
        .sum();
    assert_eq!(polys, e.scene.item(body).unwrap().mesh.open().faces.len());
    // The body went in "Default", the proxies in "Proxy", which shows.
    let names: Vec<&str> = r.resolutions.iter().map(|x| x.name.as_str()).collect();
    assert_eq!(names, ["Default", "Proxy"]);
    assert_eq!(r.resolutions[0].meshes, vec![body]);
    assert_eq!(r.resolution.as_deref(), Some("Proxy"));
    assert!(hidden(&e, body));
    assert!(proxies.iter().all(|&p| !hidden(&e, p)));
    // Proxies follow their joints.
    let p = proxies[0];
    let start = e.scene.item(p).unwrap().mesh.open().vertices[0];
    let w0 = rig_commands::evaluated_world(&e.scene, p);
    move_rig(&mut e, DVec3::new(0., 0., 2.));
    let w1 = rig_commands::evaluated_world(&e.scene, p);
    near(
        w1.transform_point3(start),
        w0.transform_point3(start) + DVec3::new(0., 0., 2.),
    );
    // The Resolution field lists them, Proxy shown.
    let field = character_rig_commands::selected_resolutions(&e.scene).expect("field");
    assert_eq!(field.names, ["Default", "Proxy"]);
    assert_eq!(field.current, Some(1));
    // Showing Default hides the proxies again.
    ok(&mut e, "operandi.acs.resolutionSet name:Default");
    assert!(!hidden(&e, body));
    assert!(proxies.iter().all(|&p| hidden(&e, p)));
    // No name shows everything; the field shows All (no current).
    ok(&mut e, "operandi.acs.resolutionSet");
    let field = character_rig_commands::selected_resolutions(&e.scene).expect("field");
    assert_eq!(field.current, None);
    assert!(!hidden(&e, body) && !hidden(&e, p));
}

#[test]
fn box_proxies_run_along_the_bones() {
    let (mut e, _) = bound_rig();
    ok(&mut e, "operandi.acs.boxProxyAutoSetup name:Boxes");
    let r = rig(&e);
    assert_eq!(r.resolution.as_deref(), Some("Boxes"));
    let boxes = &r
        .resolutions
        .iter()
        .find(|x| x.name == "Boxes")
        .unwrap()
        .meshes;
    assert!(boxes.len() > 10, "{}", boxes.len());
    // The thigh's box reaches from the thigh to the shin.
    let thigh = joint(&e, "leg.L.thigh");
    let shin = joint(&e, "leg.L.shin");
    let b = r
        .attachments
        .iter()
        .find(|a| a.joint == thigh)
        .expect("a thigh box")
        .item;
    let mesh = e.scene.item(b).unwrap().mesh.open().clone();
    assert_eq!(mesh.faces.len(), 6);
    let centre = mesh.vertices.iter().sum::<DVec3>() / 8.;
    let mid = (at(&e, thigh) + at(&e, shin)) * 0.5;
    near(centre, mid);
    // A second set needs a different name.
    assert!(err(&mut e, "operandi.acs.boxProxyAutoSetup name:Boxes").contains("already"));
}

#[test]
fn proxies_need_bound_meshes() {
    let mut e = Editor::default();
    ok(&mut e, "operandi.acs.rigAdd height:1.8");
    ok(&mut e, "operandi.acs.build");
    assert!(err(&mut e, "operandi.acs.proxyAutoSetup").contains("Bind meshes"));
}

#[test]
fn resolutions_add_rename_assign_and_remove() {
    let (mut e, body) = bound_rig();
    let low = add_box(
        &mut e,
        DVec3::new(3., 0.9, 0.),
        DVec3::splat(0.5),
        [1, 1, 1],
    );
    ok(
        &mut e,
        &format!("operandi.acs.resolutionAdd name:High items:{body}"),
    );
    ok(
        &mut e,
        &format!("operandi.acs.resolutionAdd name:Low items:{low}"),
    );
    assert!(err(&mut e, "operandi.acs.resolutionAdd name:Low").contains("already"));
    ok(&mut e, "operandi.acs.resolutionSet name:Low");
    assert!(hidden(&e, body) && !hidden(&e, low));
    // Renaming the current one keeps it current.
    ok(&mut e, "operandi.acs.resolutionRename name:Low newName:Lo");
    assert_eq!(rig(&e).resolution.as_deref(), Some("Lo"));
    assert!(err(&mut e, "operandi.acs.resolutionRename name:Lo newName:High").contains("already"));
    // Assigning the body to Lo shows it there too.
    ok(
        &mut e,
        &format!("operandi.acs.resolutionAssign name:Lo items:{body}"),
    );
    assert!(!hidden(&e, body));
    ok(
        &mut e,
        &format!("operandi.acs.resolutionUnassign name:Lo items:{body}"),
    );
    assert!(hidden(&e, body));
    // The query lists them.
    let out = command_line::run_line(&mut e, "operandi.acs.query")
        .expect("headless")
        .expect("answered")
        .expect("a value");
    let q: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(q["rigs"][0]["attach"]["resolution"], "Lo");
    assert_eq!(q["rigs"][0]["attach"]["resolutions"][1]["meshes"][0], low);
    // Save and reopen keeps them, in native version 86.
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 86);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back.character_rigs(), e.scene.character_rigs());
    // Removing the current one shows everything; undo brings it back.
    ok(&mut e, "operandi.acs.resolutionRemove name:Lo");
    assert!(rig(&e).resolution.is_none());
    assert!(!hidden(&e, body));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(rig(&e).resolution.as_deref(), Some("Lo"));
    assert!(err(&mut e, "operandi.acs.resolutionRemove name:Nope").contains("No resolution"));
    // A deleted mesh leaves its resolutions.
    e.scene.select_item(Some(low));
    e.dispatch(Command::DeleteItem).unwrap();
    assert!(rig(&e).resolutions[1].meshes.is_empty());
}

#[test]
fn merge_rigid_puts_a_rigid_mesh_into_the_bound_mesh_on_its_joint() {
    let (mut e, body) = bound_rig();
    let hat = add_box(
        &mut e,
        DVec3::new(0., 1.9, 0.),
        DVec3::splat(0.2),
        [1, 1, 1],
    );
    ok(
        &mut e,
        &format!("operandi.acs.rigidAttach items:{hat} joint:head.C.base"),
    );
    let head = joint(&e, "head.C.base");
    let hat_points: Vec<DVec3> = {
        let w = e.scene.world_matrix(hat).unwrap();
        let m = e.scene.item(hat).unwrap().mesh.open();
        m.vertices.iter().map(|v| w.transform_point3(*v)).collect()
    };
    let before = e.scene.item(body).unwrap().mesh.open().vertices.len();
    let steps0 = steps(&e);
    ok(&mut e, "operandi.acs.mergeRigid");
    assert_eq!(steps(&e), steps0 + 1);
    // The hat is gone and no longer attached.
    assert!(e.scene.item(hat).is_none());
    assert!(rig(&e).attachments.is_empty());
    // Its points are in the body, where they were, fully on the head.
    let bw = e.scene.world_matrix(body).unwrap();
    let m = e.scene.item(body).unwrap().mesh.open().clone();
    assert_eq!(m.vertices.len(), before + hat_points.len());
    for (k, p) in hat_points.iter().enumerate() {
        near(bw.transform_point3(m.vertices[before + k]), *p);
    }
    let (_, skin) = skin_commands::skin_op(&e.scene, body).unwrap();
    let k = skin
        .joints
        .iter()
        .position(|j| *j == head)
        .expect("head in skin");
    let map = &m.attributes.point_weights[&skin.maps[k]];
    for i in before..m.vertices.len() {
        assert_eq!(map.get(&(i as u32)), Some(&1.), "point {i}");
    }
    // Undo brings the hat back, attached.
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.item(hat).is_some());
    assert_eq!(rig(&e).attachments.len(), 1);
    assert_eq!(
        e.scene.item(body).unwrap().mesh.open().vertices.len(),
        before
    );
    // With nothing to merge it says so.
    ok(&mut e, &format!("operandi.acs.detach items:{hat}"));
    assert!(err(&mut e, "operandi.acs.mergeRigid").contains("No rigid meshes"));
}
