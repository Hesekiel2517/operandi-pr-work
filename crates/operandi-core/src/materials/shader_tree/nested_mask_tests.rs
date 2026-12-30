//! Tests for masks nested in a texture layer (spec nested-masks, NMK).
use super::*;
use crate::shader_eval::{Ch, Context};
use crate::{Command, Editor, persistence};

const BASE: f64 = 0.1;
const TEXTURE: f64 = 0.9;

fn set(tree: &mut ShaderTree, id: NodeId, f: impl FnOnce(&mut Node)) {
    let mut node = tree.get(id).unwrap().clone();
    f(&mut node);
    tree.replace(node).unwrap();
}

/// A Constant layer at the top of the tree, below the Base Shader.
fn constant(tree: &mut ShaderTree, effect: TextureEffect, amount: f64) -> NodeId {
    let id = tree.add(NewLayer::Constant, None).unwrap();
    set(tree, id, |n| {
        if let NodeKind::Texture(t) = &mut n.kind {
            t.effect = effect;
            t.source = TextureSource::Constant {
                color: [amount; 3],
                value: amount,
            };
        }
    });
    id
}

/// NMK-10's setup: a material at 0.1 and a texture at 0.9 over it.
fn measured() -> (ShaderTree, NodeId) {
    let mut tree = ShaderTree::default();
    set(&mut tree, 4, |n| {
        if let NodeKind::Material(m) = &mut n.kind {
            m.diffuse_color = [BASE; 3];
        }
    });
    let texture = constant(&mut tree, TextureEffect::DiffuseColor, TEXTURE);
    (tree, texture)
}

fn shown(tree: &ShaderTree) -> f64 {
    let ctx = Context {
        item: 1,
        ancestors: &[],
        material: "Default",
        part: None,
        sets: &[],
        locators: &[],
    };
    let surface = tree.evaluate(&ctx);
    surface.get(Ch::DiffuseColor).constant().unwrap()[0]
}

fn masked_by(mask: f64) -> f64 {
    BASE + (TEXTURE - BASE) * mask
}

fn assert_shows(tree: &ShaderTree, mask: f64) {
    let (got, want) = (shown(tree), masked_by(mask));
    assert!((got - want).abs() < 1e-9, "{got}, not {want}");
}

fn nest(tree: &mut ShaderTree, mask: NodeId, target: NodeId) {
    let drop = Drop {
        parent: Some(target),
        index: 0,
    };
    tree.move_to(&[mask], drop).unwrap();
}

fn order(tree: &ShaderTree, parent: Option<NodeId>) -> Vec<NodeId> {
    tree.children(parent).map(|n| n.id).collect()
}

#[test]
fn a_nested_mask_works_whatever_its_effect() {
    for effect in [TextureEffect::LayerMask, TextureEffect::DiffuseColor] {
        for amount in [0., 0.25, 0.75, 1.] {
            let (mut tree, texture) = measured();
            let mask = constant(&mut tree, effect, amount);
            nest(&mut tree, mask, texture);
            assert_shows(&tree, amount);
            set(&mut tree, mask, |n| n.layer.invert = true);
            assert_shows(&tree, 1. - amount);
            set(&mut tree, mask, |n| n.layer.opacity = 0.5);
            assert_shows(&tree, 1. - amount / 2.);
            set(&mut tree, mask, |n| n.layer.enable = false);
            assert_shows(&tree, 1.);
        }
    }
}

#[test]
fn a_mask_nested_in_a_mask_does_nothing() {
    let (mut tree, texture) = measured();
    let mask = constant(&mut tree, TextureEffect::DiffuseColor, 0.25);
    let inner = constant(&mut tree, TextureEffect::DiffuseColor, 0.);
    // As a file may hold it; the panel refuses to make one.
    nest(&mut tree, inner, mask);
    nest(&mut tree, mask, texture);
    assert_shows(&tree, 0.25);
    let other = constant(&mut tree, TextureEffect::Bump, 0.);
    assert!(tree.nesting_problem(other, mask).is_some());
}

/// NMK-15: a nested mask works on a Material too.
#[test]
fn a_material_takes_a_mask() {
    let (mut tree, texture) = measured();
    tree.remove(&[texture]).unwrap();
    let group = tree.add(NewLayer::Group, None).unwrap();
    let material = tree.add(NewLayer::Material, Some(group)).unwrap();
    set(&mut tree, material, |n| {
        if let NodeKind::Material(m) = &mut n.kind {
            m.diffuse_color = [TEXTURE; 3];
        }
    });
    let mask = constant(&mut tree, TextureEffect::DiffuseColor, 0.25);
    assert!(tree.nesting_problem(mask, group).is_some());
    assert!(tree.nesting_problem(mask, 3).is_some(), "the Base Shader");
    assert!(tree.nesting_problem(mask, material).is_none());
    nest(&mut tree, mask, material);
    tree.validate().unwrap();
    assert_shows(&tree, 0.25);
}

/// NMK-26: with a nested mask, a Layer Mask below doesn't count.
#[test]
fn a_nested_mask_counts_instead_of_the_one_below() {
    let (mut tree, texture) = measured();
    let below = constant(&mut tree, TextureEffect::LayerMask, 0.);
    let mask = constant(&mut tree, TextureEffect::Bump, 0.75);
    let index = order(&tree, None)
        .iter()
        .position(|&n| n == texture)
        .unwrap()
        + 1;
    tree.move_to(
        &[below],
        Drop {
            parent: None,
            index,
        },
    )
    .unwrap();
    assert_shows(&tree, 0.);
    nest(&mut tree, mask, texture);
    assert_shows(&tree, 0.75);
}

/// NMK-12, 23, 24: each mask is laid over an open one with its own blend
/// mode, and the lower of two Layer Mask siblings masks the upper.
#[test]
fn sibling_masks_both_count() {
    use BlendMode::{Add, Multiply, Normal};
    for (lower, upper, mask) in [
        ((Normal, 0.5), (Normal, 0.25), 1. - 0.5 * 0.75),
        ((Normal, 0.25), (Normal, 0.5), 1. - 0.25 * 0.5),
        ((Normal, 0.), (Normal, 0.), 1.),
        ((Multiply, 0.5), (Multiply, 0.25), 1. - 0.5 * 0.75),
        ((Normal, 0.5), (Add, 0.25), 1. + 0.5 * 0.25),
        ((Normal, 1.), (Add, 0.25), 1.25),
        ((Add, 0.5), (Normal, 0.75), 1. - 1.5 * 0.25),
        ((Add, 0.5), (Normal, 0.), 0.),
    ] {
        let mut tree = ShaderTree::default();
        set(&mut tree, 4, |n| {
            if let NodeKind::Material(m) = &mut n.kind {
                m.diffuse_color = [BASE; 3];
            }
        });
        // Each new layer lands above the ones before.
        for (blend, amount) in [lower, upper] {
            let id = constant(&mut tree, TextureEffect::LayerMask, amount);
            set(&mut tree, id, |n| n.layer.blend = blend);
        }
        constant(&mut tree, TextureEffect::DiffuseColor, TEXTURE);
        assert_shows(&tree, mask);
    }
}

/// NMK-14: a colored picture masks by its brightness; its alpha is ignored.
#[test]
fn a_colored_picture_masks_by_brightness() {
    let (mut tree, texture) = measured();
    let mask = tree.add(NewLayer::ImageMap, None).unwrap();
    set(&mut tree, mask, |n| {
        if let NodeKind::Texture(t) = &mut n.kind
            && let TextureSource::ImageMap { image, settings } = &mut t.source
        {
            *image = Some(7);
            settings.measured = true;
        }
    });
    nest(&mut tree, mask, texture);
    let ctx = Context {
        item: 1,
        ancestors: &[],
        material: "Default",
        part: None,
        sets: &[],
        locators: &[],
    };
    let surface = tree.evaluate(&ctx);
    for (color, bright) in [([1., 0., 0.], 0.30), ([0., 1., 0.], 0.59), ([1.; 3], 1.)] {
        let [r, g, b] = color;
        let got = surface.get(Ch::DiffuseColor).eval(&|_, _| [r, g, b, 0.5]);
        assert!(
            (got[0] - masked_by(bright)).abs() < 1e-9,
            "{color:?}: {got:?}"
        );
    }
}

/// NMK-12: a picture on Add makes its layer stronger than full, in sums
/// and products only: a mix stops at 1 in Cycles.
#[test]
fn a_picture_on_add_goes_past_one() {
    let (mut tree, texture) = measured();
    let mask = tree.add(NewLayer::ImageMap, None).unwrap();
    set(&mut tree, mask, |n| {
        n.layer.blend = BlendMode::Add;
        if let NodeKind::Texture(t) = &mut n.kind
            && let TextureSource::ImageMap { image, settings } = &mut t.source
        {
            *image = Some(7);
            settings.measured = true;
        }
    });
    nest(&mut tree, mask, texture);
    let ctx = Context {
        item: 1,
        ancestors: &[],
        material: "Default",
        part: None,
        sets: &[],
        locators: &[],
    };
    let surface = tree.evaluate(&ctx);
    for gray in [0., 0.251, 0.749, 1.] {
        let got = surface
            .get(Ch::DiffuseColor)
            .eval(&|_, _| [gray, gray, gray, 1.]);
        assert!((got[0] - masked_by(1. + gray)).abs() < 1e-9, "{got:?}");
    }
}

/// NMK-20, NMK-21: one mask each; Undo brings the old one back.
#[test]
fn a_second_mask_replaces_the_first() {
    let (mut tree, texture) = measured();
    let first = constant(&mut tree, TextureEffect::DiffuseColor, 0.);
    let second = constant(&mut tree, TextureEffect::Bump, 0.75);
    let mut e = Editor::default();
    e.scene.shader_tree = tree.into();
    let nest = |e: &mut Editor, ids: Vec<NodeId>| {
        e.dispatch(Command::ShaderTree(ShaderTreeEdit::Move {
            ids,
            drop: Drop {
                parent: Some(texture),
                index: 0,
            },
        }))
    };
    nest(&mut e, vec![first]).unwrap();
    assert_shows(&e.scene.shader_tree, 0.);
    let before = e.scene.clone();
    // Two at once, and layers that aren't textures, change nothing.
    assert!(nest(&mut e, vec![first, second]).is_err());
    assert!(nest(&mut e, vec![4]).is_err());
    assert_eq!(e.scene, before);

    nest(&mut e, vec![second]).unwrap();
    let tree = &e.scene.shader_tree;
    assert_eq!(order(tree, Some(texture)), [second]);
    assert!(tree.get(first).is_none());
    assert_eq!(tree.effect_label(tree.get(second).unwrap()), "Layer Mask");
    assert_shows(tree, 0.75);

    let after = e.scene.clone();
    let file = std::env::temp_dir().join(format!("operandi-nested-{}.opscene", std::process::id()));
    persistence::save(&file, &e.scene).unwrap();
    let loaded = persistence::load(&file).unwrap().shader_tree;
    assert_eq!(order(&loaded, Some(texture)), [second]);
    assert_shows(&loaded, 0.75);
    let _ = std::fs::remove_file(file);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene, after);

    // Out again: a normal layer with the effect it had (NMK-32).
    let out = Drop {
        parent: None,
        index: 0,
    };
    let ids = vec![second];
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::Move { ids, drop: out }))
        .unwrap();
    let tree = &e.scene.shader_tree;
    assert_eq!(
        tree.effect_label(tree.get(second).unwrap()),
        TextureEffect::Bump.label()
    );
    e.dispatch(Command::Undo).unwrap();
    // The mask goes with the layer it masks (NMK-33).
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::Remove(vec![texture])))
        .unwrap();
    assert!(e.scene.shader_tree.get(second).is_none());
}

#[test]
fn a_copy_of_a_nested_mask_goes_above_the_masked_layer() {
    let (mut tree, texture) = measured();
    let mask = constant(&mut tree, TextureEffect::DiffuseColor, 0.25);
    nest(&mut tree, mask, texture);
    let above = tree.place_above(mask).unwrap();
    assert_eq!(above.parent, None);
    assert_eq!(order(&tree, None)[above.index], texture);
}
