//! The plain value of one texture effect, as a texture bake reads it
//! (render/bake_items/textures.rs; research TBE-01..04): what the material
//! and the layers under the baked texture give for it, before any light.
//!
//! The renderer hands it over in the place of a material value output, so
//! the bake asks for that output and gets this instead.
use super::{Ch, Context};
use crate::material_values::MaterialValue;
use crate::shader_tree::{NodeId, NodeKind, ShaderTree, TextureEffect};

/// The channel a bake takes. Set on the texture baked into
/// (`LayerExtras::baked`), in the bake's own copy of the scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BakedValue(pub Ch);

impl BakedValue {
    /// `None` for effects that give the surface no plain value.
    pub fn new(effect: TextureEffect) -> Option<Self> {
        Ch::of_effect(effect).map(Self)
    }

    /// The material value whose place this takes: one with as many numbers.
    pub fn place(self) -> MaterialValue {
        match self.0.is_color() {
            true => MaterialValue::DiffuseCoefficient,
            false => MaterialValue::DriverA,
        }
    }
}

impl ShaderTree {
    /// What this copy of the tree is baked for.
    pub fn baked_value(&self) -> Option<BakedValue> {
        self.nodes.iter().find_map(|n| n.extras.baked)
    }

    /// The layers a bake leaves out in `ctx`: where the baked texture
    /// reaches the surface, it and what lies above it in the tree
    /// (TBE-04, TBE-07). The groups around it stay, and Shaders and Render
    /// Outputs, which have no value of their own.
    pub(super) fn over_baked(&self, ctx: &Context) -> Vec<NodeId> {
        // More than one when it sits in a Library group used twice.
        let reaches = |id: &NodeId| self.layer_applies(*id, ctx);
        let baked = self.nodes.iter().filter(|n| n.extras.baked.is_some());
        let baked: Vec<NodeId> = baked.map(|n| n.id).filter(reaches).collect();
        if baked.is_empty() {
            return Vec::new();
        }
        let has_value =
            |kind: &NodeKind| !matches!(kind, NodeKind::Shader(_) | NodeKind::RenderOutput(_));
        let around = |id: NodeId| baked.iter().any(|&b| b != id && self.is_within(b, id));
        let rows = self.rows(&|_| false);
        let lowest = rows.iter().rposition(|(n, _)| baked.contains(&n.id));
        let above = rows.iter().take(lowest.map_or(0, |at| at + 1));
        above
            .filter(|(n, _)| has_value(&n.kind) && !around(n.id))
            .map(|(n, _)| n.id)
            .collect()
    }
}
