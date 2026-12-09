//! Shading per Instancer copy (RP2-Q12, provisional). Acceptance criteria:
//!
//! 1. Each copy of an Instancer carries its own non-zero random id; an
//!    ordinary mesh carries 0.
//! 2. The ids repeat on every evaluation and change with the Instancer's
//!    Seed.
//! 3. A Variation Texture with the Particle source renders each copy at
//!    its own random number (Object Info Random), and an ordinary mesh at 0.
use super::*;
use operandi_core::evaluate::Purpose;
use operandi_core::gradient::{Curve, Key, KeyShape};
use operandi_core::item_list::AddItemKind;
use operandi_core::replicator::{self, Replicator};
use operandi_core::shader_tree::{Layer, Node, TextureEffect, TextureLayer, TextureSource};
use operandi_core::vertex_map_texture::{Variation, VariationSource};
use operandi_core::{Command, Editor, Mesh};

/// A glowing unit box whose Luminous Color is a Particle Variation Texture
/// (black at 0 to white at 1), copied by an Instancer onto points at
/// x = -3 and 3. Returns the editor and the Instancer.
fn scene() -> (Editor, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let cloud = e.scene.active().unwrap().id;
    e.scene.item_mut(cloud).unwrap().mesh = Mesh {
        vertices: vec![DVec3::new(-3., 0., 0.), DVec3::new(3., 0., 0.)],
        ..Default::default()
    }
    .into();
    e.dispatch(Command::NewMesh).unwrap();
    let proto = e.scene.active().unwrap().id;
    e.scene.item_mut(proto).unwrap().mesh =
        Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap().into();
    let tree = &mut e.scene.shader_tree;
    if let Some(NodeKind::Material(m)) = tree
        .nodes
        .iter_mut()
        .find(|n| n.id == 4)
        .map(|n| &mut n.kind)
    {
        m.diffuse_color = [0.; 3];
        m.specular_amount = 0.;
        m.luminous_intensity = 1.;
    }
    let key = |at: f64, v: f64| Key {
        at,
        out: [v, v, v, 1.],
        shape: KeyShape::Linear,
    };
    let id = tree.next_id;
    tree.next_id += 1;
    tree.nodes.insert(
        3,
        Node {
            extras: Default::default(),
            id,
            parent: None,
            name: "Layer".into(),
            layer: Layer::default(),
            kind: NodeKind::Texture(TextureLayer {
                source: TextureSource::Variation(Box::new(Variation {
                    source: VariationSource::Particle,
                    color: Curve {
                        keys: vec![key(0., 0.), key(1., 1.)],
                    },
                    ..Default::default()
                })),
                effect: TextureEffect::LuminousColor,
                locator: None,
                legacy_projection: None,
                legacy_axis: None,
                ignore_scale_group: false,
                node_input: None,
            }),
        },
    );
    tree.validate().unwrap();
    e.dispatch(Command::AddItem(AddItemKind::Replicator))
        .unwrap();
    let rep = e.scene.selection.item.unwrap();
    e.dispatch(Command::SetReplicator {
        item: rep,
        settings: Box::new(Replicator {
            point_source: cloud,
            prototype: proto,
            ..Default::default()
        }),
    })
    .unwrap();
    (e, rep)
}

/// (x, random id) of each rendered mesh, by x.
fn ids(e: &Editor) -> Vec<(f32, u32)> {
    let mut out: Vec<(f32, u32)> = scene_meshes(&e.evaluated(Purpose::Final))
        .unwrap()
        .iter()
        .filter(|m| replicator::copy_replicator(m.item_id).is_some())
        .map(|m| (m.transform.map_or(0., |t| t[3]), m.random_id))
        .collect();
    out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    out
}

#[test]
fn copies_carry_their_own_random_ids() {
    let (mut e, rep) = scene();
    let got = ids(&e);
    assert_eq!(got.len(), 2);
    assert!(got.iter().all(|c| c.1 != 0), "{got:?}");
    assert_ne!(got[0].1, got[1].1);
    assert_eq!(ids(&e), got, "repeatable");
    // An ordinary mesh: 0.
    assert_eq!(replicator::shading_random(&e.scene, rep), 0);
    // Another Seed, other numbers.
    let mut s = e
        .scene
        .item(rep)
        .unwrap()
        .replicator
        .as_deref()
        .unwrap()
        .clone();
    s.seed += 1;
    e.dispatch(Command::SetReplicator {
        item: rep,
        settings: Box::new(s),
    })
    .unwrap();
    let other = ids(&e);
    assert_ne!(other[0].1, got[0].1);
    assert_ne!(other[1].1, got[1].1);
}

#[cfg(feature = "cycles")]
#[test]
fn particle_variation_renders_each_copy_at_its_number() {
    let (e, _) = scene();
    let meshes = scene_meshes(&e.evaluated(Purpose::Final)).unwrap();
    let grey_at = |x: f64| {
        let eye = DVec3::new(x, 0.0, 5.5);
        let mut settings = Settings::studio(
            8,
            8,
            View::perspective(eye, DVec3::X, DVec3::Y, -DVec3::Z, 0.05),
        );
        settings.sun_strength = 0.0;
        settings.world[0].intensity = 0.0;
        settings.samples = 16;
        settings.gpu = false;
        settings.denoise = false;
        let img = render(&meshes, &settings).unwrap();
        let p = (4 * 8 + 4) * 4;
        img.rgba[p]
    };
    for (x, id) in ids(&e) {
        let want = id as f32 / u32::MAX as f32;
        let got = grey_at(f64::from(x));
        assert!((got - want).abs() < 0.04, "copy at {x}: {got} vs {want}");
    }
    // The prototype, an ordinary mesh, renders black (Particle 0).
    let plain = meshes
        .iter()
        .find(|m| replicator::copy_replicator(m.item_id).is_none())
        .unwrap()
        .clone();
    assert_eq!(plain.random_id, 0);
    let eye = DVec3::new(0.0, 0.0, 5.5);
    let mut settings = Settings::studio(
        8,
        8,
        View::perspective(eye, DVec3::X, DVec3::Y, -DVec3::Z, 0.05),
    );
    settings.sun_strength = 0.0;
    settings.world[0].intensity = 0.0;
    settings.samples = 16;
    settings.gpu = false;
    settings.denoise = false;
    let img = render(&[plain], &settings).unwrap();
    let p = (4 * 8 + 4) * 4;
    assert!(img.rgba[p] < 0.04, "{}", img.rgba[p]);
}
