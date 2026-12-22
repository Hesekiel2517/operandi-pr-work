//! Texture bakes (render/bake_items/textures.rs): what a texture says about
//! its bake, what is wrong with one, the list and its undo, and save/reopen
//! at native version 186.
use glam::DVec2;
use operandi_core::bake_items::checks::bake_problems;
use operandi_core::bake_items::textures::{TextureBake, TextureMap};
use operandi_core::bake_items::{BakeItem, BakeKind};
use operandi_core::paint::{NewImage, PaintEdit, TextureKind};
use operandi_core::shader_tree::{NodeId, NodeKind, TextureEffect, TextureLayer, TextureSource};
use operandi_core::texture_locator::{TangentType, TextureItem, TextureLocator};
use operandi_core::*;

fn line(e: &mut Editor, text: &str) -> Result<Option<String>> {
    command_line::run_line(e, text).expect("a headless command line")
}
fn ok(e: &mut Editor, text: &str) {
    line(e, text).unwrap_or_else(|err| panic!("{text}: {err}"));
}
fn fails(e: &mut Editor, text: &str) -> String {
    let before = e.scene.clone();
    let err = line(e, text).expect_err(text);
    assert!(e.scene == before, "{text} changed the scene");
    err
}
fn item(e: &Editor) -> &BakeItem {
    &e.scene.bake_items[0]
}

/// A new mesh item: a unit square filling each UV map of `maps`.
fn square(e: &mut Editor, name: &str, maps: &[&str]) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = name.into();
    let corners = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]].map(DVec2::from);
    item.mesh.vertices = corners.iter().map(|c| c.extend(0.)).collect();
    let face = Face {
        vertices: vec![0, 1, 2, 3],
        uv: None,
        material: String::new(),
        smooth: false,
        part: None,
        material_label: None,
    };
    item.mesh.faces = vec![face].into();
    for map in maps {
        let uvs = vec![corners.map(Some).to_vec()];
        item.mesh.uv_maps.insert((*map).into(), uvs);
    }
    item.id
}

/// An Image Map layer with a new image of its own, laid out by `mesh`'s
/// first UV map.
fn texture(e: &mut Editor, name: &str, effect: TextureEffect, mesh: u64) -> NodeId {
    let image = NewImage {
        name: Some(name.into()),
        resolution: 64,
        ..Default::default()
    };
    e.dispatch(Command::Paint(PaintEdit::AddTexture {
        kind: TextureKind::Color,
        image,
        selected: None,
        item: Some(mesh),
    }))
    .unwrap();
    let id = e
        .scene
        .shader_tree
        .nodes
        .iter()
        .map(|n| n.id)
        .max()
        .unwrap();
    layer(e, id).effect = effect;
    id
}

fn layer(e: &mut Editor, id: NodeId) -> &mut TextureLayer {
    let node = e.scene.shader_tree.nodes.iter_mut().find(|n| n.id == id);
    match &mut node.unwrap().kind {
        NodeKind::Texture(t) => t,
        _ => panic!("not a texture"),
    }
}

fn locator(e: &mut Editor, id: NodeId, change: impl FnOnce(&mut TextureLocator)) {
    let at = layer(e, id).locator.unwrap();
    let item = e.scene.item_mut(at).unwrap();
    match &mut item.texture {
        Some(TextureItem::Locator(l)) => change(l),
        _ => panic!("not a texture locator"),
    }
}

/// Low (UV maps Bake and Other), High (no UV map), a normal and a
/// displacement texture for Low, and a bake item into both.
fn scene() -> (Editor, [u64; 2], [NodeId; 2]) {
    let mut e = Editor::default();
    let low = square(&mut e, "Low", &["Bake", "Other"]);
    let high = square(&mut e, "High", &[]);
    let normal = texture(&mut e, "Bumps", TextureEffect::Normal, low);
    let height = texture(&mut e, "Height", TextureEffect::Displacement, low);
    ok(
        &mut e,
        "operandi.bake.item.add kind:textures fromSource:true distance:0.5",
    );
    ok(
        &mut e,
        "operandi.bake.item.link list:textures ids:{Bumps},{Height}",
    );
    ok(&mut e, "operandi.bake.item.link list:sources ids:High");
    (e, [low, high], [normal, height])
}

fn bake(e: &Editor, layer: NodeId) -> TextureBake {
    TextureBake::new(&e.scene, item(e), layer).unwrap()
}

fn says(e: &Editor, stops: bool, text: &str) {
    let found = bake_problems(&e.scene, item(e));
    let one = found.iter().any(|p| p.stops == stops && p.text == text);
    assert!(one, "{text}: {found:?}");
}

#[test]
fn the_texture_says_the_map_the_uv_map_and_the_green() {
    let (mut e, [low, high], [normal, height]) = scene();
    assert_eq!(item(&e).name, "Texture Bake Item");
    assert_eq!(item(&e).textures, [normal, height]);
    assert_eq!(bake_problems(&e.scene, item(&e)), []);
    let made = bake(&e, normal);
    assert_eq!(made.map, TextureMap::TangentNormal);
    assert_eq!(made.item.uv_map, "Bake", "from the locator");
    assert_eq!(
        (made.invert_green, made.tangent),
        (false, TangentType::DpduDpdv)
    );
    // With no meshes listed the ones with the texture's UV map are targets.
    let plan = made.plan(&e.scene);
    // Its old picture doesn't bake into the new one.
    let shown = |s: &Scene, id| s.shader_tree.get(id).unwrap().layer.enable;
    assert!(!shown(&plan.scene, normal) && shown(&plan.scene, height));
    assert!(shown(&e.scene, normal), "the scene stays");
    assert_eq!((plan.targets, plan.sources), (vec![low], Some(vec![high])));
    assert_eq!(plan.outputs.len(), 1);
    let displacement = bake(&e, height);
    assert_eq!(displacement.map, TextureMap::Displacement);
    assert!(displacement.plan(&e.scene).outputs.is_empty());

    locator(&mut e, normal, |l| {
        l.uv_map = Some("Other".into());
        l.tangent = TangentType::DpduCross;
    });
    let texture = layer(&mut e, normal);
    texture.effect = TextureEffect::Normal;
    if let TextureSource::ImageMap { settings, .. } = &mut texture.source {
        settings.invert_green = true;
    }
    let made = bake(&e, normal);
    assert_eq!(made.item.uv_map, "Other");
    assert_eq!(
        (made.invert_green, made.tangent),
        (true, TangentType::DpduCross)
    );
    layer(&mut e, normal).effect = TextureEffect::ObjectNormal;
    let made = bake(&e, normal);
    assert_eq!(made.map, TextureMap::WorldNormal);
    assert!(!made.invert_green);
    // Switched off in the Shader Tree it still bakes.
    let nodes = &mut e.scene.shader_tree.nodes;
    nodes
        .iter_mut()
        .find(|n| n.id == normal)
        .unwrap()
        .layer
        .enable = false;
    assert_eq!(bake_problems(&e.scene, item(&e)), []);
}

#[test]
fn a_texture_without_a_uv_map_takes_the_listed_targets_first_one() {
    let (mut e, _, [normal, height]) = scene();
    for texture in [normal, height] {
        locator(&mut e, texture, |l| l.uv_map = None);
    }
    says(
        &e,
        true,
        "Pick a UV Map in its Texture Locator, or list the meshes to bake into",
    );
    ok(&mut e, "operandi.bake.item.link list:targets ids:Low");
    assert_eq!(bake(&e, normal).item.uv_map, "Bake");
    assert_eq!(bake_problems(&e.scene, item(&e)), []);
    square(&mut e, "Another", &["Different"]);
    ok(&mut e, "operandi.bake.item.link list:targets ids:Another");
    says(
        &e,
        true,
        "Pick a UV Map in its Texture Locator: the targets' first ones differ",
    );
}

#[test]
fn a_texture_that_cannot_bake_is_left_out_by_name() {
    let (mut e, _, [normal, height]) = scene();
    layer(&mut e, normal).effect = TextureEffect::Roughness;
    let why = "Its Effect is Roughness; only Normal, Object Normal and Displacement can be baked";
    says(&e, false, &format!("Bumps: {why}, left out"));
    // Alone it stops the item.
    ok(
        &mut e,
        "operandi.bake.item.link list:textures mode:remove ids:Height",
    );
    says(&e, true, why);
    ok(
        &mut e,
        "operandi.bake.item.link list:textures mode:set ids:Height",
    );
    locator(&mut e, height, |l| l.repeat = [2.0, 1.0]);
    says(
        &e,
        false,
        "Its Texture Locator doesn't show the image straight on the UV map, so the bake won't line up",
    );
    let distance = "A displacement bake needs Bake from Source with a Distance and no Cage";
    ok(&mut e, "operandi.bake.item.set cage:Shell");
    says(&e, true, distance);
    ok(&mut e, "operandi.bake.item.set cage:{} distance:0");
    says(&e, true, distance);
    ok(
        &mut e,
        "operandi.bake.item.link list:textures mode:remove ids:Height",
    );
    says(&e, true, "Pick the textures to bake into");
}

#[test]
fn each_kind_has_its_own_settings_and_lists() {
    let (mut e, _, [normal, _]) = scene();
    fails(&mut e, "operandi.bake.item.set width:512");
    fails(&mut e, "operandi.bake.item.set uvMap:Bake");
    fails(&mut e, "operandi.bake.item.add kind:textures save:true");
    fails(&mut e, "operandi.bake.item.add kind:pictures");
    fails(
        &mut e,
        "operandi.bake.item.link list:outputs ids:{Final Color Output}",
    );
    // A layer that shows no image can't be listed.
    fails(
        &mut e,
        "operandi.bake.item.link list:textures ids:{Base Material}",
    );
    ok(
        &mut e,
        &format!("operandi.bake.item.link list:textures mode:set ids:{normal}"),
    );
    assert_eq!(item(&e).textures, [normal]);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(item(&e).textures.len(), 2);
    let read = line(&mut e, "operandi.bake.item.query").unwrap().unwrap();
    let read: serde_json::Value = serde_json::from_str(&read).unwrap();
    assert_eq!(read[0]["kind"], "textures");
    assert_eq!(read[0]["textures"][0], normal);
    ok(&mut e, "operandi.bake.item.add");
    assert_eq!(e.scene.bake_items[1].kind, BakeKind::Outputs);
    let link = format!("operandi.bake.item.link item:{{Bake Item}} list:textures ids:{normal}");
    fails(&mut e, &link);
}

#[test]
fn texture_bakes_save_and_reopen_as_version_186() {
    let version = |scene: &Scene| {
        let bytes = persistence::encode(scene).unwrap();
        let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        (doc["version"].as_u64().unwrap(), bytes)
    };
    let (e, ..) = scene();
    let (number, saved) = version(&e.scene);
    assert_eq!(number, 186);
    let reopened = persistence::decode(&saved).unwrap();
    assert_eq!(reopened.bake_items, e.scene.bake_items);
    let older = String::from_utf8(saved).unwrap();
    let older = older.replacen("\"version\":186", "\"version\":185", 1);
    let older = older.replacen("\"version\": 186", "\"version\": 185", 1);
    assert!(persistence::decode(older.as_bytes()).is_err());
}
