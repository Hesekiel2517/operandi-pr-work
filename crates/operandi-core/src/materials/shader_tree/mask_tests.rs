//! Tests for group masks.
use super::*;

#[test]
fn textures_may_hold_mask_textures_but_nothing_else() {
    let mut tree = ShaderTree::default();
    let outer = tree.add(NewLayer::Constant, None).unwrap();
    let mask = tree.add(NewLayer::ImageMap, None).unwrap();
    let inner = tree.add(NewLayer::Constant, None).unwrap();
    // A mask, and a mask on that mask (v0.1 nesting).
    tree.move_to(
        &[mask],
        Drop {
            parent: Some(outer),
            index: 0,
        },
    )
    .unwrap();
    tree.move_to(
        &[inner],
        Drop {
            parent: Some(mask),
            index: 0,
        },
    )
    .unwrap();
    tree.validate().unwrap();
    assert!(
        tree.move_to(
            &[4],
            Drop {
                parent: Some(outer),
                index: 0
            }
        )
        .is_err()
    );
    // Add Layer with a mask selected lands at the top level, not in it.
    let material = tree.add(NewLayer::Material, Some(inner)).unwrap();
    assert_eq!(tree.get(material).unwrap().parent, None);
}

#[test]
fn none_tag_shows_in_the_effect_column() {
    let mut tree = ShaderTree::default();
    let group = tree.add(NewLayer::Group, None).unwrap();
    let mut node = tree.get(group).unwrap().clone();
    assert_eq!(tree.effect_label(&node), "(all)");
    if let NodeKind::Group(g) = &mut node.kind {
        g.tag = TagMask::None;
        g.item = ItemMask::ItemGroup(7);
    }
    tree.replace(node.clone()).unwrap();
    assert_eq!(tree.effect_label(&node), "(none)");
}
