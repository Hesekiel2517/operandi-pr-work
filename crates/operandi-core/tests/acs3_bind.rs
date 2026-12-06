//! Auto Rig bind tools (ACS3 port, `acs3_bind.rs`): the rig's bind
//! meshes, Bind with nothing selected, Unbind keeping maps, Bind from
//! Maps, Copy and Transfer Bind, Mirror Weights across the rig, Optimize
//! and Select Deforming Joints; each one undo step, saved and reopened.
use glam::DVec3;
use operandi_core::character_rig::{self, CharacterRig};
use operandi_core::skin_commands::skin_op;
use operandi_core::*;
use std::collections::BTreeMap;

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

/// A box body 1.2 wide, 1.8 tall, as a new mesh item.
fn add_body(e: &mut Editor, x: f64) -> u64 {
    e.scene.new_mesh().unwrap();
    let mesh = e.scene.items.last().unwrap().id;
    e.scene.item_mut(mesh).unwrap().mesh = primitive::segmented_cube(
        DVec3::new(x, 0.9, 0.),
        DVec3::new(1.2, 1.8, 0.3),
        [6, 18, 2],
    )
    .unwrap()
    .into();
    mesh
}

/// A built Biped fitted to a box body, the body not yet bound.
fn rigged() -> (Editor, u64) {
    let mut e = Editor::default();
    ok(&mut e, "operandi.acs.rigAdd height:1.8");
    let mesh = add_body(&mut e, 0.);
    ok(&mut e, &format!("operandi.acs.guideFit mesh:{mesh}"));
    ok(&mut e, "operandi.acs.build");
    (e, mesh)
}

fn maps(e: &Editor, mesh: u64) -> BTreeMap<String, BTreeMap<u32, f64>> {
    e.scene
        .item(mesh)
        .unwrap()
        .mesh
        .open()
        .attributes
        .point_weights
        .clone()
}

fn set_maps(e: &mut Editor, mesh: u64, maps: BTreeMap<String, BTreeMap<u32, f64>>) {
    let item = e.scene.item_mut(mesh).unwrap();
    let mut m = item.mesh.open().clone();
    m.attributes.point_weights = maps;
    item.mesh = m.into();
}

fn skin_joints(e: &Editor, mesh: u64) -> Vec<u64> {
    skin_op(&e.scene, mesh).unwrap().1.joints
}

fn bound(e: &Editor) -> Vec<u64> {
    character_rig::bound_meshes(&e.scene, &rig(e))
}

fn query(e: &mut Editor, line: &str) -> serde_json::Value {
    let out = command_line::run_line(e, line)
        .expect("headless")
        .expect("answered")
        .expect("a value");
    serde_json::from_str(&out).unwrap()
}

fn steps(e: &Editor) -> usize {
    e.history.undo.len()
}

#[test]
fn assigned_meshes_bind_with_nothing_selected_and_unassign_unbinds() {
    let (mut e, mesh) = rigged();
    let before = steps(&e);
    ok(&mut e, &format!("operandi.acs.meshAssign items:{mesh}"));
    assert_eq!(steps(&e), before + 1);
    assert_eq!(rig(&e).bind_meshes, vec![mesh]);
    // A rig item can't be a bind mesh.
    let r = rig(&e);
    assert!(err(&mut e, &format!("operandi.acs.meshAssign items:{}", r.root)).contains("mesh"));
    // Bind with nothing selected binds the assigned meshes.
    e.scene.select_item(None);
    ok(&mut e, "operandi.acs.bind type:distance");
    assert_eq!(bound(&e), vec![mesh]);
    assert_eq!(rig(&e).context, character_rig::RigContext::Form);
    let q = query(&mut e, "operandi.acs.query");
    assert_eq!(q["rigs"][0]["bindMeshes"][0]["bound"], true);
    // Save and reopen keeps the list, in native version 86.
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 86);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back.character_rigs(), e.scene.character_rigs());
    // A bound mesh stays unless autoUnbind, which keeps its maps.
    assert!(err(&mut e, &format!("operandi.acs.meshUnassign items:{mesh}")).contains("unbind"));
    let had = maps(&e, mesh);
    ok(
        &mut e,
        &format!("operandi.acs.meshUnassign items:{mesh} autoUnbind:true"),
    );
    assert!(rig(&e).bind_meshes.is_empty());
    assert!(bound(&e).is_empty());
    assert_eq!(maps(&e, mesh), had);
    // One undo step puts both back.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(rig(&e).bind_meshes, vec![mesh]);
    assert_eq!(bound(&e), vec![mesh]);
}

#[test]
fn deleted_bind_meshes_leave_the_list() {
    let (mut e, mesh) = rigged();
    ok(&mut e, &format!("operandi.acs.meshAssign items:{mesh}"));
    e.scene.select_item(Some(mesh));
    e.dispatch(Command::DeleteItem).unwrap();
    assert!(rig(&e).bind_meshes.is_empty());
}

#[test]
fn unbind_keeps_maps_and_bind_from_maps_binds_again() {
    let (mut e, mesh) = rigged();
    ok(
        &mut e,
        &format!("operandi.acs.bind items:{mesh} type:distance"),
    );
    let joints = skin_joints(&e, mesh);
    let weights = maps(&e, mesh);
    ok(&mut e, &format!("operandi.acs.unbind items:{mesh}"));
    assert!(bound(&e).is_empty());
    assert_eq!(maps(&e, mesh), weights, "keepMaps is the default");
    assert!(err(&mut e, &format!("operandi.acs.unbind items:{mesh}")).contains("isn't bound"));
    // The bind map finds each joint's map by its name.
    let q = query(&mut e, &format!("operandi.acs.bindMap item:{mesh}"));
    let found = q["joints"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|j| !j["map"].is_null())
        .count();
    assert!(found > 0);
    let before = steps(&e);
    ok(&mut e, &format!("operandi.acs.bindFromMap items:{mesh}"));
    assert_eq!(steps(&e), before + 1);
    let mut again = skin_joints(&e, mesh);
    let mut had: Vec<u64> = joints
        .iter()
        .copied()
        .filter(|j| {
            let name = &e.scene.item(*j).unwrap().name;
            weights[name].values().any(|w| *w > 0.)
        })
        .collect();
    again.sort();
    had.sort();
    assert_eq!(again, had, "every joint with weight binds to its map again");
    assert_eq!(found, had.len());
    assert!(rig(&e).bind_meshes.contains(&mesh));
    // Bound already: refused.
    assert!(err(&mut e, &format!("operandi.acs.bindFromMap items:{mesh}")).contains("already"));
    // Unbind without keeping maps deletes them.
    ok(
        &mut e,
        &format!("operandi.acs.unbind items:{mesh} keepMaps:false"),
    );
    assert!(maps(&e, mesh).is_empty());
}

#[test]
fn bind_from_maps_takes_given_names() {
    let (mut e, mesh) = rigged();
    let n = e.scene.item(mesh).unwrap().mesh.open().vertices.len() as u32;
    let mut m = BTreeMap::new();
    m.insert("LeftUpLeg".to_string(), (0..n).map(|p| (p, 1.)).collect());
    m.insert("Unused".to_string(), BTreeMap::new());
    set_maps(&mut e, mesh, m);
    // Nothing named like a joint: refused, nothing changes.
    assert!(err(&mut e, &format!("operandi.acs.bindFromMap items:{mesh}")).contains("None"));
    let thigh = joint(&e, "leg.L.thigh");
    let q = query(
        &mut e,
        &format!("operandi.acs.bindMap item:{mesh} map:leg.L.thigh=LeftUpLeg"),
    );
    let row = q["joints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|j| j["role"] == "leg.L.thigh")
        .unwrap()
        .clone();
    assert_eq!(row["map"], "LeftUpLeg");
    ok(
        &mut e,
        &format!("operandi.acs.bindFromMap items:{mesh} map:leg.L.thigh=LeftUpLeg"),
    );
    assert_eq!(skin_joints(&e, mesh), vec![thigh]);
}

#[test]
fn the_bind_map_dialog_lists_maps_and_an_empty_pick_is_none() {
    let (mut e, mesh) = rigged();
    let n = e.scene.item(mesh).unwrap().mesh.open().vertices.len() as u32;
    let all: BTreeMap<u32, f64> = (0..n).map(|p| (p, 1.)).collect();
    let thigh = joint(&e, "leg.L.thigh");
    let thigh_name = e.scene.item(thigh).unwrap().name.clone();
    let mut m = BTreeMap::new();
    m.insert(thigh_name.clone(), all.clone());
    m.insert("Spare".to_string(), all);
    m.insert("Empty".to_string(), BTreeMap::new());
    set_maps(&mut e, mesh, m);
    e.scene.select_item(Some(mesh));
    let c = character_rig_commands::bind_map_choice(&e.scene).expect("choice");
    assert_eq!(c.mesh, mesh);
    // Empty maps are left out; the rest come sorted.
    let mut sorted = vec!["Spare".to_string(), thigh_name.clone()];
    sorted.sort();
    assert_eq!(c.maps, sorted);
    let row = c.joints.iter().find(|j| j.role == "leg.L.thigh").unwrap();
    assert_eq!(row.map.as_deref(), Some(thigh_name.as_str()));
    // (none) for the thigh, Spare for the chest: only the chest binds.
    let chest = joint(&e, "spine.C.chest");
    ok(
        &mut e,
        &format!("operandi.acs.bindFromMap items:{mesh} map:\"leg.L.thigh=,spine.C.chest=Spare\""),
    );
    assert_eq!(skin_joints(&e, mesh), vec![chest]);
    // Bound now: the dialog refuses to open.
    let refused = character_rig_commands::bind_map_choice(&e.scene).unwrap_err();
    assert!(refused.contains("bound already"), "{refused}");
}

#[test]
fn copy_bind_keeps_the_joints_the_target_has_maps_for() {
    let (mut e, mesh) = rigged();
    ok(
        &mut e,
        &format!("operandi.acs.bind items:{mesh} type:distance"),
    );
    let other = add_body(&mut e, 0.);
    let mut m = maps(&e, mesh);
    let thigh = e.scene.item(joint(&e, "leg.L.thigh")).unwrap().name.clone();
    m.remove(&thigh);
    set_maps(&mut e, other, m);
    assert!(
        err(
            &mut e,
            &format!("operandi.acs.bindCopy from:{mesh} items:{mesh}")
        )
        .contains("another")
    );
    ok(
        &mut e,
        &format!("operandi.acs.bindCopy from:{mesh} items:{other}"),
    );
    let got = skin_joints(&e, other);
    assert!(!got.contains(&joint(&e, "leg.L.thigh")));
    assert!(!got.is_empty());
    assert!(got.iter().all(|j| skin_joints(&e, mesh).contains(j)));
    assert!(rig(&e).bind_meshes.contains(&other));
    // A mesh with no maps gets nothing.
    let bare = add_body(&mut e, 0.);
    assert!(
        err(
            &mut e,
            &format!("operandi.acs.bindCopy from:{mesh} items:{bare}")
        )
        .contains("Transfer")
    );
}

#[test]
fn transfer_bind_samples_the_weights_then_binds() {
    let (mut e, mesh) = rigged();
    ok(
        &mut e,
        &format!("operandi.acs.bind items:{mesh} type:distance"),
    );
    // The same body, moved into place by its item, so world space counts.
    let other = add_body(&mut e, 0.5);
    e.scene.item_mut(other).unwrap().transform.translation = DVec3::new(-0.5, 0., 0.);
    let before = steps(&e);
    ok(
        &mut e,
        &format!("operandi.acs.bindTransfer from:{mesh} items:{other}"),
    );
    assert_eq!(steps(&e), before + 1);
    let (src, dst) = (maps(&e, mesh), maps(&e, other));
    for name in skin_op(&e.scene, other).unwrap().1.maps {
        for (p, w) in &src[&name] {
            let got = dst[&name].get(p).copied().unwrap_or(0.);
            assert!((got - w).abs() < 1e-6, "{name} point {p}: {got} vs {w}");
        }
    }
    assert!(bound(&e).contains(&other));
    assert!(
        err(
            &mut e,
            &format!("operandi.acs.bindTransfer from:{mesh} items:{other} method:sideways")
        )
        .contains("distance")
    );
}

#[test]
fn mirror_weights_rebuilds_the_left_from_the_right() {
    let (mut e, mesh) = rigged();
    ok(
        &mut e,
        &format!("operandi.acs.bind items:{mesh} type:distance"),
    );
    let name = |e: &Editor, role: &str| e.scene.item(joint(e, role)).unwrap().name.clone();
    let (left, right) = (name(&e, "leg.L.thigh"), name(&e, "leg.R.thigh"));
    let good = maps(&e, mesh);
    // Spoil the left thigh's weights; mirroring from the right mends them.
    let mut spoilt = good.clone();
    for w in spoilt.get_mut(&left).unwrap().values_mut() {
        *w = 0.;
    }
    set_maps(&mut e, mesh, spoilt);
    ok(&mut e, &format!("operandi.acs.mirrorWeights items:{mesh}"));
    let now = maps(&e, mesh);
    let points = e.scene.item(mesh).unwrap().mesh.open().vertices.clone();
    let mut checked = 0;
    for (i, p) in points.iter().enumerate() {
        if p.x >= -1e-4 {
            continue;
        }
        let j = points
            .iter()
            .position(|q| q.distance(DVec3::new(-p.x, p.y, p.z)) < 1e-6)
            .unwrap();
        let want = good[&right].get(&(i as u32)).copied().unwrap_or(0.);
        let got = now[&left].get(&(j as u32)).copied().unwrap_or(0.);
        assert!((want - got).abs() < 1e-9, "point {j}: {got} vs {want}");
        checked += 1;
    }
    assert!(checked > 0);
    assert!(
        err(
            &mut e,
            &format!("operandi.acs.mirrorWeights items:{mesh} from:middle")
        )
        .contains("right")
    );
}

/// How far the left side's points are nudged, so they no longer sit at
/// their right twins' mirror spots (far past the position tolerance).
const NUDGE: f64 = 0.004;

#[test]
fn topology_mirror_pairs_points_that_moved_off_their_mirror_spots() {
    let (mut e, mesh) = rigged();
    ok(
        &mut e,
        &format!("operandi.acs.bind items:{mesh} type:distance"),
    );
    let name = |e: &Editor, role: &str| e.scene.item(joint(e, role)).unwrap().name.clone();
    let (left, right) = (name(&e, "leg.L.thigh"), name(&e, "leg.R.thigh"));
    let good = maps(&e, mesh);
    let rest = e.scene.item(mesh).unwrap().mesh.open().vertices.clone();
    // The pairs by the even rest shape.
    let twin = |i: usize| {
        let p = rest[i];
        rest.iter()
            .position(|q| q.distance(DVec3::new(-p.x, p.y, p.z)) < 1e-6)
    };
    // Nudge the left side's points up and spoil the left thigh's weights.
    {
        let item = e.scene.item_mut(mesh).unwrap();
        let mut m = item.mesh.open().clone();
        for v in m.vertices.iter_mut().filter(|v| v.x > 1e-4) {
            v.y += NUDGE;
        }
        item.mesh = m.into();
    }
    let mut spoilt = good.clone();
    for w in spoilt.get_mut(&left).unwrap().values_mut() {
        *w = 0.;
    }
    set_maps(&mut e, mesh, spoilt);
    // By place, nothing on the left matches any more.
    let by_place = err(&mut e, &format!("operandi.acs.mirrorWeights items:{mesh}"));
    assert!(by_place.contains("No points match"), "{by_place}");
    ok(
        &mut e,
        &format!("operandi.acs.mirrorWeights items:{mesh} symmetry:topology"),
    );
    let now = maps(&e, mesh);
    let mut checked = 0;
    for (i, p) in rest.iter().enumerate() {
        if p.x >= -1e-4 {
            continue;
        }
        let j = twin(i).expect("an even body");
        let want = good[&right].get(&(i as u32)).copied().unwrap_or(0.);
        let got = now[&left].get(&(j as u32)).copied().unwrap_or(0.);
        assert!((want - got).abs() < 1e-9, "point {j}: {got} vs {want}");
        checked += 1;
    }
    assert!(checked > 0);
    assert!(
        err(
            &mut e,
            &format!("operandi.acs.mirrorWeights items:{mesh} symmetry:mirror")
        )
        .contains("position or topology")
    );
}

#[test]
fn optimize_drops_empty_joints_and_select_deforming_picks_the_rest() {
    let (mut e, mesh) = rigged();
    ok(
        &mut e,
        &format!("operandi.acs.bind items:{mesh} type:distance"),
    );
    let head = joint(&e, "head.C.base");
    let head_name = e.scene.item(head).unwrap().name.clone();
    let mut m = maps(&e, mesh);
    m.insert(head_name.clone(), BTreeMap::new());
    set_maps(&mut e, mesh, m);
    let count = skin_joints(&e, mesh).len();
    e.scene.select_item(Some(mesh));
    ok(&mut e, "operandi.acs.selectDeforming");
    let picked = e.scene.selected_items();
    assert!(!picked.contains(&head));
    ok(&mut e, &format!("operandi.acs.optimize items:{mesh}"));
    let left = skin_joints(&e, mesh);
    assert!(!left.contains(&head));
    assert!(left.len() < count);
    assert!(maps(&e, mesh).contains_key(&head_name), "the map stays");
    let mut a = left.clone();
    let mut b = picked.clone();
    a.sort();
    b.sort();
    assert_eq!(a, b, "the deforming joints are the ones Optimize keeps");
}
