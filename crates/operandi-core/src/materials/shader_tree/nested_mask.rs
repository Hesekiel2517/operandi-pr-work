//! A layer mask nested inside the layer it masks (spec nested-masks
//! NMK-01..NMK-34). The mask is the masked layer's child here; an LXO file
//! links it instead (`lxo/shading_import.rs`). Its own effect doesn't
//! matter and is left alone, so it has it again once it is dragged out
//! (NMK-03, NMK-32).
use super::{Drop, Node, NodeId, NodeKind, ShaderTree, TextureSource};

/// Whether a scene has a nested mask, which older builds don't apply.
pub(crate) fn has_nested_masks(scene: &crate::Scene) -> bool {
    let tree = &scene.shader_tree;
    tree.nodes
        .iter()
        .any(|n| n.parent.is_some() && tree.is_nested_mask(n.id))
}

impl ShaderTree {
    /// The one mask nested in texture or Material layer `id` (NMK-20).
    pub fn nested_mask(&self, id: NodeId) -> Option<&Node> {
        self.get(id).filter(|n| n.takes_mask())?;
        self.children(Some(id)).next()
    }

    /// Whether `id` is nested in another layer, as its mask.
    pub fn is_nested_mask(&self, id: NodeId) -> bool {
        self.get(id)
            .and_then(|n| self.get(n.parent?))
            .is_some_and(Node::takes_mask)
    }

    /// Where a layer goes that lands directly above `id`: above the masked
    /// layer when `id` is nested in one, which has room for one mask.
    pub(crate) fn place_above(&self, id: NodeId) -> Option<Drop> {
        let mut node = self.get(id)?;
        // The depth bound guards a corrupt parent loop.
        for _ in 0..self.nodes.len() {
            match node.parent.and_then(|p| self.get(p)) {
                Some(p) if p.takes_mask() => node = p,
                _ => break,
            }
        }
        let index = self.children(node.parent).position(|n| n.id == node.id)?;
        Some(Drop {
            parent: node.parent,
            index,
        })
    }

    /// Why `mask` can't be nested in `target`, if it can't.
    pub fn nesting_problem(&self, mask: NodeId, target: NodeId) -> Option<&'static str> {
        let (Some(mask), Some(held)) = (self.get(mask), self.get(target)) else {
            return Some("That layer no longer exists");
        };
        if !matches!(mask.kind, NodeKind::Texture(_)) {
            return Some("Only a texture layer can be a mask");
        }
        if self.is_within(target, mask.id) {
            return Some("A layer can't mask itself");
        }
        match &held.kind {
            NodeKind::Texture(t) if matches!(t.source, TextureSource::Occlusion(_)) => {
                return Some("An Occlusion layer can't have a mask");
            }
            NodeKind::Texture(_) | NodeKind::Material(_) => {}
            _ => return Some("Only a texture or a Material can have a mask"),
        }
        // A mask in a nested mask would do nothing (NMK-22).
        self.is_nested_mask(target)
            .then_some("That layer is a mask itself, and a mask can't have its own")
    }
}
