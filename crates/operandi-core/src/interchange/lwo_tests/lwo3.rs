//! Small original IFF fixtures following the Layout 2025 surface structure.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};

fn form(kind: &[u8; 4], body: B) -> B {
    B(body.form(kind))
}

fn param(name: &str, v: &[f64]) -> B {
    let kind = if v.len() == 3 { "vparam3" } else { "vparam" };
    let mut data = B::default().u32(v.len() as u32);
    for x in v {
        data = data.bytes(&x.to_be_bytes())
    }
    let value = form(b"VALU", B::default().chunk(b"    ", data));
    let value = form(
        b"VALU",
        B::default()
            .chunk(b"    ", B::default().s(kind))
            .bytes(&value.0),
    );
    form(
        b"ENTR",
        B::default()
            .chunk(b"NAME", B::default().s(name))
            .bytes(&value.0),
    )
}

fn material(principled: bool) -> B {
    let mut attrs = param("Color", &[0.25, 0.5, 0.75]);
    let channels = if principled {
        [("Roughness", 0.2), ("Metallic", 0.7)]
    } else {
        [("Diffuse", 0.5), ("Glossiness", 0.7)]
    };
    for (name, v) in channels {
        attrs = attrs.bytes(&param(name, &[v]).0)
    }
    form(
        if principled { b"ATTR" } else { b"SATR" },
        form(b"META", form(b"ADAT", attrs)),
    )
}

fn node(server: &str, id: &str, data: B) -> B {
    let tag = B::default()
        .chunk(b"NRNM", B::default().s("Display label"))
        .chunk(b"NNME", B::default().s(id))
        .bytes(&form(b"NDTA", data).0);
    B::default()
        .chunk(b"NSRV", B::default().s(server))
        .bytes(&form(b"NTAG", tag).0)
}

fn link(to: &str, input: &str, from: &str, output: &str) -> B {
    B::default()
        .chunk(b"INME", B::default().s(to))
        .chunk(b"IINM", B::default().s(input))
        .chunk(b"IINN", B::default().s(from))
        .chunk(b"IONM", B::default().s(output))
}

fn surface(active: &str, disabled: bool) -> B {
    let scalar = form(
        b"SCLR",
        form(
            b"VPRM",
            form(
                b"VPVL",
                B::default().chunk(b"    ", B::default().f(0.8).u16(0)),
            ),
        ),
    );
    let nodes = node("Surface", "end", B::default())
        .bytes(&node("Standard", "old", material(false)).0)
        .bytes(&node("Principled BSDF", "paint", material(true)).0)
        .bytes(&node("Scalar", "control", scalar).0)
        .bytes(
            &node(
                "Unknown",
                "plugin",
                B::default().bytes(b"unreadable plug-in data"),
            )
            .0,
        );
    let wires = link("end", "Material", active, "Material")
        .bytes(&link("paint", "Roughness", "control", "Scalar").0);
    let graph = form(
        b"NROT",
        B::default().chunk(b"NSTA", B::default().u16(u16::from(disabled))),
    )
    .bytes(&form(b"NNDS", nodes).0)
    .bytes(&form(b"NCON", wires).0);
    B::default()
        .chunk(b"    ", B::default().s("Red").s(""))
        .chunk(b"SMAN", B::default().f(0.7))
        .bytes(&form(b"NODS", graph).0)
}

fn object(body: &B) -> Vec<u8> {
    let normal = || B::default().id(b"NORM").u16(3).s("Normals");
    B::default()
        .chunk(b"TAGS", B::default().s("Red").s("Arm"))
        .chunk(b"LAYR", B::default().u16(0).u16(0).v(0., 0., 0.).s("Body"))
        .chunk(
            b"PNTS",
            B::default().v(0., 0., 0.).v(0., 1., 0.).v(1., 1., 0.),
        )
        .chunk(
            b"POLS",
            B::default().id(b"FACE").u16(3).u16(0).u16(1).u16(2),
        )
        .chunk(b"PTAG", B::default().id(b"SURF").u16(0).u16(0))
        .chunk(b"PTAG", B::default().id(b"PART").u16(0).u16(1))
        .chunk(b"VMAP", normal().u16(0).v(0., 1., 0.).u16(1).v(0., 0., 1.))
        .chunk(b"VMAD", normal().u16(0).u16(0).v(1., 0., 0.))
        .chunk(b"FORM", B::default().id(b"SURF").bytes(&body.0))
        .form(b"LWO3")
}

fn input(scene: &Scene, channel: Input) -> f64 {
    let id = item(scene, "Body").id;
    let ctx = Context {
        item: id,
        ancestors: &scene.item_ancestors(id),
        material: "Red",
        part: None,
        sets: &[],
        locators: &scene.locator_frames(id),
    };
    let material = scene.shading_tree().evaluate(&ctx).principled();
    let expr = &material
        .inputs
        .iter()
        .find(|(k, _)| *k == channel)
        .unwrap()
        .1;
    expr.eval(&|_, _| [0.; 4])[0]
}

#[test]
fn standard_linear_color_diffuse_and_smoothing() {
    let scene = import_bytes(&object(&surface("old", false)), "standard").scene;
    let body = item(&scene, "Body");
    assert!(body.mesh.faces[0].smooth);
    assert_eq!(body.mesh.faces[0].part.as_deref(), Some("Arm"));
    assert!(close(
        DVec3::from_array(base_colour(&scene, body.id, "Red")),
        DVec3::new(0.125, 0.25, 0.375)
    ));
    assert!((input(&scene, Input::Roughness) - 0.3).abs() < 1e-5);
}

#[test]
fn authored_normals_follow_corner_overrides_and_winding() {
    let scene = import_bytes(&object(&surface("old", false)), "normals").scene;
    let normals = &item(&scene, "Body").mesh.attributes.corner_normals["Normals"][0];
    assert_eq!(
        normals.normals().collect::<Vec<_>>(),
        [Some(DVec3::X), None, Some(-DVec3::Z)]
    );
}

#[test]
fn principled_uses_references_and_obeys_disabled_connections() {
    for (disabled, expected) in [(false, 0.8), (true, 0.2)] {
        let scene = import_bytes(&object(&surface("paint", disabled)), "principled").scene;
        assert!((input(&scene, Input::Metallic) - 0.7).abs() < 1e-5);
        assert!((input(&scene, Input::Roughness) - expected).abs() < 1e-5);
    }
}

#[test]
fn unsupported_nodes_survive_native_reopen_with_diagnostic() {
    let raw = surface("plugin", false).chunk(b"DATA", B(vec![7; 65536]));
    let imported = import_bytes(&object(&raw), "opaque");
    assert!(
        imported
            .notes
            .iter()
            .any(|s| s.contains("Unsupported material node"))
    );
    let reopened =
        crate::persistence::decode(&crate::persistence::encode(&imported.scene).unwrap()).unwrap();
    let restored: Vec<u8> = reopened
        .shader_tree
        .nodes
        .iter()
        .flat_map(|n| n.extras.tags())
        .filter(|t| t.kind.starts_with("LWO3.SURF.v1."))
        .flat_map(|t| STANDARD.decode(&t.value).unwrap())
        .collect();
    assert_eq!(restored.len(), raw.0.len());
    assert_eq!(restored, raw.0);
    assert_eq!(item(&reopened, "Body").mesh.faces[0].material, "Red");
}

#[test]
fn dangling_material_keeps_geometry_and_truncated_surface_fails() {
    let mut surf = surface("missing", false);
    let imported = import_bytes(&object(&surf), "missing");
    assert!(
        imported
            .notes
            .iter()
            .any(|n| n.contains("Missing material node"))
    );
    assert_eq!(item(&imported.scene, "Body").mesh.faces.len(), 1);
    surf.0.truncate(surf.0.len() - 10);
    let path = scratch("broken").join("broken.lwo");
    fs::write(&path, object(&surf)).unwrap();
    assert!(import(&path).is_err());
}

#[test]
#[ignore = "Set OPERANDI_LWO3_PROBE to the generated Layout 2025 Wired.lwo fixture"]
fn layout_2025_connected_surface() {
    let path = PathBuf::from(std::env::var_os("OPERANDI_LWO3_PROBE").unwrap());
    let imported = import(&path).unwrap();
    let scene = &imported.scene;
    let body = item(scene, "Body");
    assert_eq!(body.mesh.attributes.point_weights["Weight"][&2], 0.5);
    assert!(body.mesh.attributes.relative_morphs.contains_key("Smile"));
    assert!(body.mesh.uv_maps.contains_key("UVMap"));
    assert!(body.mesh.faces[0].smooth);
    assert_eq!(body.mesh.faces[0].part.as_deref(), Some("Arm"));
    assert!(
        close(
            DVec3::from_array(base_colour(scene, body.id, "Red")),
            DVec3::splat(0.502)
        ),
        "{:?}",
        imported.notes
    );
    assert!(
        (input(scene, Input::Roughness) - 0.1).abs() < 1e-5,
        "{:?}",
        imported.notes
    );
    let reopened = crate::persistence::decode(&crate::persistence::encode(scene).unwrap()).unwrap();
    assert!((input(&reopened, Input::Roughness) - 0.1).abs() < 1e-5);
}
