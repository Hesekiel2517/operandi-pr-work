//! Character rigs through the bridge (BEHAVIOR-ACS-FEATURES ACS-00): a
//! Biped rig made, its guides moved with symmetry and fitted to a mesh,
//! the context switched, the skeleton built and a mesh bound, each by
//! `command_run`, read back with `operandi.acs.query`.
use operandi_mcp::{Bridge, protocol};
use serde_json::{Value, json};

fn call(b: &mut Bridge, name: &str, arguments: Value) -> Result<Value, String> {
    let r = protocol::handle(
        b,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": {"name": name, "arguments": arguments}}),
    )
    .expect("a request gets a response");
    let result = &r["result"];
    if result["isError"] == json!(true) {
        Err(result["content"][0]["text"].as_str().unwrap().to_string())
    } else {
        Ok(result["structuredContent"].clone())
    }
}

fn run(b: &mut Bridge, command: &str, args: Value) {
    if let Err(e) = call(b, "command_run", json!({"command": command, "args": args})) {
        panic!("{command} {args}: {e}");
    }
}

fn rig(b: &mut Bridge) -> Value {
    let out = call(
        b,
        "command_run",
        json!({"command": "operandi.acs.query", "args": {}}),
    )
    .unwrap();
    let v: Value = serde_json::from_str(out["value"].as_str().unwrap()).unwrap();
    v["rigs"][0].clone()
}

fn part<'a>(list: &'a Value, role: &str) -> &'a Value {
    list.as_array()
        .unwrap()
        .iter()
        .find(|p| p["role"] == role)
        .unwrap_or_else(|| panic!("no {role}"))
}

fn at(p: &Value) -> [f64; 3] {
    let a = p["position"].as_array().unwrap();
    [0, 1, 2].map(|i| a[i].as_f64().unwrap())
}

#[test]
fn acs_biped_guides_skeleton_and_bind_through_the_bridge() {
    let mut b = Bridge::new();
    run(&mut b, "operandi.acs.rigAdd", json!({"height": 1.8}));
    let r = rig(&mut b);
    assert_eq!(r["context"], "guide");
    assert_eq!(r["preset"], "acs3Biped");
    assert_eq!(r["guides"].as_array().unwrap().len(), 84);
    let root = r["root"].as_u64().unwrap();

    // ACS-31: moving the left shin guide moves the right one, mirrored.
    run(
        &mut b,
        "operandi.acs.guideMove",
        json!({"guide": "leg.L.shin", "position": "0.15,0.5,0.04"}),
    );
    let r = rig(&mut b);
    let k = at(part(&r["guides"], "leg.R.shin"));
    assert!(
        (k[0] + 0.15).abs() < 1e-9 && (k[1] - 0.5).abs() < 1e-9,
        "{k:?}"
    );

    // ACS-11/22: options.
    run(
        &mut b,
        "operandi.acs.options",
        json!({"rig": root, "spine": 2, "upperArmTwist": 1}),
    );
    assert_eq!(rig(&mut b)["options"]["spine"], 2);

    // ACS-34: fit to a body-shaped box.
    run(&mut b, "mesh.new", json!({}));
    let added = call(&mut b, "primitive_add", json!({"shape": "cube"})).unwrap();
    let mesh = added["active"]["item"].as_u64().unwrap();
    for (name, v) in [
        ("scl.X", 0.6),
        ("scl.Y", 1.7),
        ("scl.Z", 0.3),
        ("pos.Y", 0.85),
    ] {
        run(
            &mut b,
            "transform.channel",
            json!({"name": name, "value": v, "item": mesh}),
        );
    }
    run(
        &mut b,
        "operandi.acs.guideFit",
        json!({"rig": root, "mesh": mesh}),
    );
    let r = rig(&mut b);
    let size = r["referenceSize"].as_f64().unwrap();
    assert!((size - 1.7).abs() < 1e-6, "{size}");

    // ACS-32/40: build; one vertebra and one upper arm twist joint a side
    // fewer than ACS3's 92 joints.
    run(&mut b, "operandi.acs.build", json!({"rig": root}));
    let r = rig(&mut b);
    assert_eq!(r["joints"].as_array().unwrap().len(), 92 - 1 - 2);
    let hips = at(part(&r["joints"], "spine.C.root"));
    let guide = at(part(&r["guides"], "spine.C.root"));
    assert_eq!(hips, guide);

    // ACS-01/02: the context switch is read back.
    run(
        &mut b,
        "operandi.acs.context",
        json!({"rig": root, "context": "animate"}),
    );
    assert_eq!(rig(&mut b)["context"], "animate");

    // ACS-41: bind the mesh; the rig goes to Form.
    run(
        &mut b,
        "operandi.acs.bind",
        json!({"rig": root, "items": mesh.to_string(), "type": "distance"}),
    );
    let r = rig(&mut b);
    assert_eq!(r["context"], "form");
    assert_eq!(r["boundMeshes"], json!([mesh]));
    assert_eq!(r["bindMeshes"][0]["id"], json!(mesh));

    // ACS3 bind tools: mirror, optimize, unbind keeping maps, then bind
    // again from those maps, all through the bridge.
    for (command, args) in [
        (
            "operandi.acs.mirrorWeights",
            json!({"rig": root, "items": mesh.to_string()}),
        ),
        (
            "operandi.acs.optimize",
            json!({"rig": root, "items": mesh.to_string()}),
        ),
        (
            "operandi.acs.unbind",
            json!({"rig": root, "items": mesh.to_string()}),
        ),
    ] {
        run(&mut b, command, args);
    }
    assert_eq!(rig(&mut b)["boundMeshes"], json!([]));
    let out = call(
        &mut b,
        "command_run",
        json!({"command": "operandi.acs.bindMap", "args": {"rig": root, "item": mesh}}),
    )
    .unwrap();
    let map: Value = serde_json::from_str(out["value"].as_str().unwrap()).unwrap();
    assert_eq!(map["bound"], false);
    assert!(
        map["joints"]
            .as_array()
            .unwrap()
            .iter()
            .any(|j| !j["map"].is_null())
    );
    run(
        &mut b,
        "operandi.acs.bindFromMap",
        json!({"rig": root, "items": mesh.to_string()}),
    );
    assert_eq!(rig(&mut b)["boundMeshes"], json!([mesh]));

    // Bind proxies, then switch resolutions and detach one proxy.
    run(&mut b, "operandi.acs.proxyAutoSetup", json!({"rig": root}));
    let attach = rig(&mut b)["attach"].clone();
    assert_eq!(attach["resolution"], "Proxy");
    let proxy = attach["attachments"][0]["item"].clone();
    assert_eq!(attach["attachments"][0]["kind"], "proxy");
    run(
        &mut b,
        "operandi.acs.resolutionSet",
        json!({"rig": root, "name": "Default"}),
    );
    run(
        &mut b,
        "operandi.acs.detach",
        json!({"rig": root, "items": proxy.to_string()}),
    );
    let attach = rig(&mut b)["attach"].clone();
    assert_eq!(attach["resolution"], "Default");
    assert!(
        attach["attachments"]
            .as_array()
            .unwrap()
            .iter()
            .all(|a| a["item"] != proxy)
    );
}

#[test]
fn acs_refusals_through_the_bridge() {
    let mut b = Bridge::new();
    let e = call(
        &mut b,
        "command_run",
        json!({"command": "operandi.acs.build", "args": {}}),
    )
    .unwrap_err();
    assert!(e.contains("Add a Biped rig first"), "{e}");
    run(&mut b, "operandi.acs.rigAdd", json!({}));
    let e = call(
        &mut b,
        "command_run",
        json!({"command": "operandi.acs.bind", "args": {}}),
    )
    .unwrap_err();
    assert!(e.contains("Build the skeleton first"), "{e}");
}

fn posed(p: &Value) -> [f64; 3] {
    let a = p["posed"].as_array().unwrap();
    [0, 1, 2].map(|i| a[i].as_f64().unwrap())
}

#[test]
fn acs_spline_spine_through_the_bridge() {
    // ACS3 port phase 2 step 2: build makes the spline spine, its Lower
    // and Upper controllers are moved and turned by command_run, and the
    // joints' posed places are read back with operandi.acs.query.
    let mut b = Bridge::new();
    run(&mut b, "operandi.acs.rigAdd", json!({"height": 2.0}));
    let root = rig(&mut b)["root"].as_u64().unwrap();
    run(&mut b, "operandi.acs.build", json!({"rig": root}));
    run(
        &mut b,
        "operandi.acs.context",
        json!({"rig": root, "context": "animate"}),
    );
    let r = rig(&mut b);
    let upper = part(&r["controllers"], "spine.C.upper");
    assert_eq!(upper["name"], "Spine_Upper (Ctrl)");
    assert_eq!(at(upper), at(part(&r["joints"], "spine.C.chest")));
    let lower = part(&r["controllers"], "spine.C.lower");
    assert_eq!(at(lower), at(part(&r["joints"], "spine.C.vertebra1")));
    assert!(!r["spineRig"].as_array().unwrap().is_empty());
    // At rest every joint is where it was built.
    for j in r["joints"].as_array().unwrap() {
        let (a, p) = (at(j), posed(j));
        assert!((0..3).all(|i| (a[i] - p[i]).abs() < 1e-9), "{}", j["role"]);
    }
    let chest = posed(part(&r["joints"], "spine.C.chest"));
    let v2 = posed(part(&r["joints"], "spine.C.vertebra2"));

    // Upper moved sideways: the chest follows, the middle bends less.
    run(
        &mut b,
        "operandi.acs.controllerMove",
        json!({"rig": root, "controller": "spine.C.upper", "offset": "0.3,0,0"}),
    );
    let r = rig(&mut b);
    let chest2 = posed(part(&r["joints"], "spine.C.chest"));
    let v2b = posed(part(&r["joints"], "spine.C.vertebra2"));
    assert!(chest2[0] - chest[0] > 0.1, "{chest2:?}");
    assert!(v2b[0] - v2[0] > 1e-4 && v2b[0] - v2[0] < chest2[0] - chest[0]);

    // Upper turned by its id; then undo puts the spine back.
    let id = part(&r["controllers"], "spine.C.upper")["id"]
        .as_u64()
        .unwrap();
    run(
        &mut b,
        "operandi.acs.controllerTurn",
        json!({"controller": id.to_string(), "axis": "0,1,0", "angle": 0.5}),
    );
    call(&mut b, "undo", json!({})).unwrap();
    call(&mut b, "undo", json!({})).unwrap();
    let r = rig(&mut b);
    let back = posed(part(&r["joints"], "spine.C.chest"));
    assert!(
        (0..3).all(|i| (back[i] - chest[i]).abs() < 1e-9),
        "{back:?}"
    );

    // A helper isn't a controller.
    let helper = r["spineRig"][0]["id"].as_u64().unwrap();
    let e = call(
        &mut b,
        "command_run",
        json!({"command": "operandi.acs.controllerMove",
               "args": {"controller": helper.to_string(), "offset": "0,1,0"}}),
    )
    .unwrap_err();
    assert!(e.contains("isn't one of the rig's controllers"), "{e}");
}

#[test]
fn acs_stretch_and_panels_through_the_bridge() {
    // ACS3 port phase 2 step 5: the stretch and panel controllers are
    // driven by command_run (controllerScale, panelSet, ikfk) and read back
    // with operandi.acs.query (panels, stretchScale, posed joints).
    let mut b = Bridge::new();
    run(&mut b, "operandi.acs.rigAdd", json!({"height": 2.0}));
    let root = rig(&mut b)["root"].as_u64().unwrap();
    run(&mut b, "operandi.acs.build", json!({"rig": root}));
    run(
        &mut b,
        "operandi.acs.context",
        json!({"rig": root, "context": "animate"}),
    );
    let r = rig(&mut b);
    assert_eq!(
        part(&r["controllers"], "leg.L.stretch")["name"],
        "Left.Leg_Stretch (Ctrl)"
    );
    let panel = part(&r["panels"], "leg.L.panel");
    assert_eq!(panel["channels"]["IKFKBlend"], 1.0);
    assert_eq!(panel["channels"]["IKStretching"], 0.0);
    assert_eq!(r["stretchScale"]["root.C.stretch"], json!([1.0, 1.0, 1.0]));

    // The arm to FK (its default), its stretch controller scaled along Z:
    // the hand moves out along the arm.
    let len = |r: &Value| {
        let (a, c) = (
            posed(part(&r["joints"], "arm.L.arm")),
            posed(part(&r["joints"], "arm.L.hand")),
        );
        (0..3).map(|i| (a[i] - c[i]).powi(2)).sum::<f64>().sqrt()
    };
    let before = len(&r);
    run(
        &mut b,
        "operandi.acs.controllerScale",
        json!({"rig": root, "controller": "arm.L.stretch", "scale": "1,1,1.25"}),
    );
    let r = rig(&mut b);
    assert!(
        (len(&r) - 1.25 * before).abs() < 1e-6,
        "{} vs {before}",
        len(&r)
    );
    assert_eq!(r["stretchScale"]["arm.L.stretch"], json!([1.0, 1.0, 1.25]));

    // IK stretching on the leg: the heel pulled down past the leg's reach,
    // the foot follows it all the way once stretching is on.
    let heel = part(&r["controllers"], "leg.L.ikHeel")["id"]
        .as_u64()
        .unwrap();
    run(
        &mut b,
        "operandi.acs.controllerMove",
        json!({"rig": root, "controller": heel.to_string(), "offset": "0,-0.4,0"}),
    );
    let goal = |r: &Value| posed(part(&r["controllers"], "leg.L.ikGoal"));
    let foot = |r: &Value| posed(part(&r["joints"], "leg.L.foot"));
    let r = rig(&mut b);
    assert!((foot(&r)[1] - goal(&r)[1]).abs() > 0.2);
    run(
        &mut b,
        "operandi.acs.panelSet",
        json!({"rig": root, "panel": "leg.L", "channel": "IKStretching", "value": 1}),
    );
    let r = rig(&mut b);
    let (f, g) = (foot(&r), goal(&r));
    assert!((0..3).all(|i| (f[i] - g[i]).abs() < 1e-6), "{f:?} vs {g:?}");
    assert_eq!(
        part(&r["panels"], "leg.L.panel")["channels"]["IKStretching"],
        1.0
    );

    // The IK/FK switch writes the panel's IKFKBlend.
    run(
        &mut b,
        "operandi.acs.ikfk",
        json!({"rig": root, "limb": "arm.R", "to": "ik"}),
    );
    let r = rig(&mut b);
    assert_eq!(
        part(&r["panels"], "arm.R.panel")["channels"]["IKFKBlend"],
        1.0
    );

    // Undo steps back one command at a time.
    call(&mut b, "undo", json!({})).unwrap();
    call(&mut b, "undo", json!({})).unwrap();
    let r = rig(&mut b);
    assert_eq!(
        part(&r["panels"], "leg.L.panel")["channels"]["IKStretching"],
        0.0
    );

    // Refusals read plainly.
    let e = call(
        &mut b,
        "command_run",
        json!({"command": "operandi.acs.panelSet",
               "args": {"panel": "leg.L", "channel": "Wobble", "value": 1}}),
    )
    .unwrap_err();
    assert!(e.contains("has no channel Wobble"), "{e}");
}

#[test]
fn acs_space_switching_through_the_bridge() {
    // ACS3 port phase 2 step 6: the IK hands start Dynamic; a switch to
    // World keeps the hand in place and frees it from the Root; an Animated
    // space keys the switch; the query reads each controller's spaces.
    let mut b = Bridge::new();
    run(&mut b, "operandi.acs.rigAdd", json!({"height": 1.8}));
    run(&mut b, "operandi.acs.build", json!({}));
    run(
        &mut b,
        "operandi.acs.context",
        json!({"context": "animate"}),
    );
    let root = rig(&mut b)["root"].as_u64().unwrap();
    let hand = |r: &Value| posed(part(&r["controllers"], "arm.L.ikHand"));
    let space = |r: &Value| part(&r["spaces"], "arm.L.ikHand").clone();
    let r = rig(&mut b);
    // IK hands, reverse feet and poles (8), the Base and the head's target.
    assert_eq!(r["spaces"].as_array().unwrap().len(), 10);
    assert_eq!(space(&r)["spaceName"], "Default");
    let before = hand(&r);

    run(
        &mut b,
        "operandi.acs.spaceAnimated",
        json!({"rig": root, "controller": "arm.L.ikHand", "on": true}),
    );
    run(
        &mut b,
        "operandi.acs.spaceSet",
        json!({"rig": root, "controller": "arm.L.ikHand", "space": "world"}),
    );
    run(
        &mut b,
        "operandi.acs.controllerMove",
        json!({"rig": root, "controller": "root.C.main", "offset": "0.5,0,0"}),
    );
    let r = rig(&mut b);
    let s = space(&r);
    assert_eq!(
        (s["spaceName"].as_str(), s["animated"].as_bool()),
        (Some("World"), Some(true))
    );
    let now = hand(&r);
    assert!(
        (0..3).all(|i| (now[i] - before[i]).abs() < 1e-6),
        "{now:?} vs {before:?}"
    );

    // Add the head as a space, then remove it again.
    run(
        &mut b,
        "operandi.acs.spaceAdd",
        json!({"rig": root, "controller": "arm.L.ikHand", "parent": "head.C.base"}),
    );
    assert_eq!(space(&rig(&mut b))["spaces"].as_array().unwrap().len(), 3);
    run(
        &mut b,
        "operandi.acs.spaceRemove",
        json!({"rig": root, "controller": "arm.L.ikHand"}),
    );
    assert_eq!(space(&rig(&mut b))["spaces"].as_array().unwrap().len(), 2);

    // Fixed removes the switcher; undo brings it back.
    run(
        &mut b,
        "operandi.acs.animSpace",
        json!({"rig": root, "controller": "arm.L.ikHand", "space": "fixed"}),
    );
    assert_eq!(rig(&mut b)["spaces"].as_array().unwrap().len(), 9);
    call(&mut b, "undo", json!({})).unwrap();
    assert_eq!(rig(&mut b)["spaces"].as_array().unwrap().len(), 10);

    let e = call(
        &mut b,
        "command_run",
        json!({"command": "operandi.acs.spaceRemove",
               "args": {"controller": "arm.L.ikHand"}}),
    )
    .unwrap_err();
    assert!(e.contains("World and Default"), "{e}");
}

/// ACS3 port phase 3: a BVH imported through the bridge retargets onto
/// the rig, and a pose preset saves and loads.
#[test]
fn acs_retarget_and_presets_through_the_bridge() {
    const BVH: &str = "HIERARCHY
ROOT Hips
{
  OFFSET 0 100 0
  CHANNELS 6 Xposition Yposition Zposition Zrotation Xrotation Yrotation
  JOINT LeftUpLeg
  {
    OFFSET 10 -5 0
    CHANNELS 3 Zrotation Xrotation Yrotation
    End Site
    {
      OFFSET 0 -90 0
    }
  }
}
MOTION
Frames: 2
Frame Time: 0.0416667
0 100 0 0 0 0 0 0 0
0 100 20 0 0 0 0 -45 0
";
    let dir = std::env::temp_dir().join(format!("operandi-acs-retarget-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("walk.bvh");
    std::fs::write(&file, BVH).unwrap();
    let mut b = Bridge::new();
    run(&mut b, "operandi.acs.rigAdd", json!({"height": 1.8}));
    run(&mut b, "operandi.acs.build", json!({}));
    let out = call(
        &mut b,
        "scene_import",
        json!({"path": file.to_str().unwrap()}),
    )
    .unwrap();
    let hips = out["imported"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["name"] == "Hips")
        .expect("Hips imported")["id"]
        .as_u64()
        .unwrap();
    run(&mut b, "operandi.acs.retargetInit", json!({"source": hips}));
    let r = rig(&mut b);
    assert_eq!(r["retarget"]["source"], hips);
    let links = r["retarget"]["links"].as_array().unwrap();
    assert!(
        links
            .iter()
            .any(|l| l["role"] == "leg.L.thigh" && l["sourceName"] == "LeftUpLeg")
    );
    assert!(
        links
            .iter()
            .any(|l| l["role"] == "root.C.main" && l["source"] == hips)
    );
    run(
        &mut b,
        "operandi.acs.retargetBake",
        json!({"from": 0, "to": 1}),
    );
    run(&mut b, "operandi.acs.retargetReduceKeys", json!({}));
    // A pose preset round trip.
    let preset = dir.join("pose.rigpreset");
    run(
        &mut b,
        "operandi.acs.presetSave",
        json!({"kind": "pose", "filename": preset.to_str().unwrap()}),
    );
    assert!(preset.is_file());
    run(
        &mut b,
        "operandi.acs.presetLoad",
        json!({"filename": preset.to_str().unwrap(), "mirror": false}),
    );
    run(&mut b, "operandi.acs.retargetCleanUp", json!({}));
    assert!(rig(&mut b)["retarget"].is_null());
}
