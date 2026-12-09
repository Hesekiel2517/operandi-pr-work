//! Single-tag fills share one material instance. RGB in its opaque transparency
//! row is free, and both fill vertex shaders already have access to that table.
use super::*;
use operandi_core::shader_eval::{Ch, Expr, Surface};
use operandi_core::shader_tree::{ItemMask, NodeKind, TagMask, TagType};

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Diffuse {
    /// All folded inputs except diffuse colour. Changing any of these takes
    /// the normal rebuild path, even when the two colours happen to match.
    shape: Arc<Surface>,
    colour: Color32,
    pub(super) slot: u32,
}

impl MaterialLooks {
    pub(super) fn prepare_diffuse(&mut self, old: &Self) {
        self.diffuse.clear();
        let Some(solid) = self.solid else { return };
        // Keep the untouched scene's tree absent in MaterialLooks: the mesh
        // and instance builders use that shortcut on large unshaded imports.
        let default = self.tree.is_none().then(|| Self {
            tree: Some(Default::default()),
            ..Self::default()
        });
        let tags = self.diffuse_tags();
        for tag in tags {
            let Some(mut surface) = default.as_ref().unwrap_or(self).surface(0, &tag, None, 0)
            else {
                continue;
            };
            if surface.node.is_some()
                || surface.shader_mask.is_some()
                || surface.channels.iter().any(|e| e.constant().is_none())
                || self.clear_of(&surface, true).is_some()
                || self.cut_share(&surface) > 0.
                || surface.principled().displacement.is_some()
            {
                continue;
            }
            let (base, textures) = Self::base_of(&surface);
            let Some(value) = base.constant() else {
                continue;
            };
            let colour = self.colour_of(value);
            let params = self
                .principled_of(&surface, textures, colour.is_none())
                .unwrap_or_default();
            let slot = self
                .programs
                .lock()
                .diffuse_slot(&tag, colour.unwrap_or(solid), params);
            surface.channels[Ch::DiffuseColor as usize] = Expr::scalar(0.);
            let shape = old
                .diffuse
                .get(&tag)
                .filter(|d| *d.shape == surface)
                .map_or_else(|| Arc::new(surface), |d| Arc::clone(&d.shape));
            self.diffuse.insert(
                tag,
                Diffuse {
                    shape,
                    slot,
                    colour: colour.unwrap_or(solid),
                },
            );
        }
    }

    fn diffuse_tags(&self) -> BTreeSet<String> {
        let mut tags = BTreeSet::from([operandi_core::material::DEFAULT_MATERIAL.to_owned()]);
        let Some(tree) = &self.tree else { return tags };
        let mut masked = BTreeSet::new();
        for node in &tree.nodes {
            let NodeKind::Group(group) = &node.kind else {
                continue;
            };
            if group.tag_type == TagType::Material
                && let TagMask::Name(tag) = &group.tag
            {
                tags.insert(tag.clone());
            }
            if group.item == ItemMask::All
                && (group.tag_type == TagType::Material || group.tag == TagMask::All)
            {
                continue;
            }
            // An item, part or selection-set mask can give this tag more than
            // one colour. A nested mask does not disqualify unrelated tags.
            let tag = std::iter::successors(Some(node), |n| tree.get(n.parent?)).find_map(|n| {
                match &n.kind {
                    NodeKind::Group(g) if g.tag_type == TagType::Material => {
                        if let TagMask::Name(tag) = &g.tag {
                            Some(tag)
                        } else {
                            None
                        }
                    }
                    _ => None,
                }
            });
            let Some(tag) = tag else {
                return BTreeSet::new();
            };
            masked.insert(tag.clone());
        }
        tags.retain(|tag| !masked.contains(tag));
        tags
    }

    pub(super) fn diffuse_tag(&self, item: &Item, patches: bool) -> Option<Arc<str>> {
        if self.diffuse.is_empty() || patches {
            return None;
        }
        let summary = item.mesh.face_summary();
        let [tag] = summary.materials.as_slice() else {
            return None;
        };
        let tag = Self::key(tag);
        self.diffuse.contains_key(tag).then(|| Arc::from(tag))
    }

    /// Texture programs and slots remain valid across a diffuse-only edit.
    /// Keep them for neighbouring textured meshes, even in a mixed scene.
    pub(super) fn only_diffuse_edit(&self, old: &Self) -> bool {
        let Some((a, b)) = self.tree.as_ref().zip(old.tree.as_ref()) else {
            return false;
        };
        self.solid.is_some()
            && a.nodes != b.nodes
            && a.nodes.len() == b.nodes.len()
            && a.node_graphs == b.node_graphs
            && a.node_views == b.node_views
            && a.outputs == b.outputs
            && a.next_id == b.next_id
            && a.nodes.iter().zip(&b.nodes).all(|(new, old)| {
                if new == old {
                    return true;
                }
                let NodeKind::Material(after) = &new.kind else {
                    return false;
                };
                let mut before = old.clone();
                let NodeKind::Material(m) = &mut before.kind else {
                    return false;
                };
                m.diffuse_color = after.diffuse_color;
                before == *new
            })
    }

    pub(super) fn same_diffuse(&self, old: &Self, tag: &str, selected: &Option<Picked>) -> bool {
        // A component highlight with partial opacity has its underlying
        // colour baked in. Selecting or deselecting one polygon still patches
        // only that polygon; recolouring the highlighted mesh refreshes it.
        let tinted = selected.as_ref().is_some_and(|(whole, faces, mirrors)| {
            *whole || !faces.is_empty() || !mirrors.is_empty()
        });
        self.flat(tag) == old.flat(tag)
            && self
                .diffuse
                .get(tag)
                .zip(old.diffuse.get(tag))
                .is_some_and(|(a, b)| a.shape == b.shape && (!tinted || a.colour == b.colour))
    }
}

impl Programs {
    fn diffuse_slot(
        &mut self,
        tag: &str,
        colour: Color32,
        params: operandi_core::blender_principled::Params,
    ) -> u32 {
        let slot = if let Some(&slot) = self.diffuse_slots.get(tag) {
            slot
        } else {
            let instance = self.add(Made {
                program: None,
                params: Some(params),
                untextured: None,
                list: None,
                clear: None,
                cut: 0.,
            });
            self.diffuse_slots.insert(tag.to_owned(), instance.id);
            instance.id
        };
        let at = self.instances[slot as usize][2] as usize;
        let rows = params.rows();
        self.params[at..at + rows.len()].copy_from_slice(&rows);
        let [r, g, b, _] = colour.to_array().map(|v| f32::from(v) / 255.);
        self.clear[slot as usize] = [r, g, b, 0.];
        slot
    }
}
