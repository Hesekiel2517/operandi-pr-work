//! Renaming a material (GitHub #299). Assigning material tag `Red` makes a
//! Material Group named `Red` that masks the tag, holding a `Red Material`
//! layer (`ShaderTree::ensure_material`). Renaming that group renames the
//! material itself: the tag on every polygon, every Material Group mask that
//! names it, the stored material settings and the `<tag> Material` layer, so
//! the Statistics panel, Select by tag and Set Material all show the new name.
use crate::shader_tree::{NodeId, NodeKind, TagMask, TagType};
use crate::{Result, Scene};

/// The suffix `ensure_material` gives a tag's own Material layer.
const MATERIAL_LAYER_SUFFIX: &str = " Material";

impl Scene {
    /// The material tag a Material Group stands for: it masks material tag
    /// `tag` and is named after it, as `ensure_material` makes it. A group the
    /// user named differently from its tag is only a label, and renaming it
    /// changes only the label.
    pub fn material_group_tag(&self, group: NodeId) -> Option<String> {
        let node = self.shader_tree.get(group)?;
        match &node.kind {
            NodeKind::Group(g) if g.tag_type == TagType::Material => match &g.tag {
                TagMask::Name(tag)
                    if *tag == node.name && !crate::material::is_default_name(tag) =>
                {
                    Some(tag.clone())
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// Renames material group `group` and the material tag it stands for
    /// to `name` (see the module comment). The caller records the undo step.
    pub(crate) fn rename_material(&mut self, group: NodeId, name: &str) -> Result<()> {
        let old = self
            .material_group_tag(group)
            .ok_or("That group isn't named after a material")?;
        let new = name.trim();
        if new.is_empty() {
            return Err("Type a material name".into());
        }
        if crate::material::is_default_name(new) {
            return Err(format!("{new} is the default material's name"));
        }
        if new == old {
            return Ok(());
        }
        if self.material_names().iter().any(|m| m == new) {
            return Err(format!("A material named {new} already exists"));
        }
        self.rename_tag_in_tree(&old, new);
        self.rename_tag_on_polygons(&old, new);
        if let Some(settings) = self.materials.remove(&old) {
            self.materials.insert(new.to_owned(), settings);
        }
        Ok(())
    }

    /// The group masks naming `old`, the groups named after it and their
    /// `<old> Material` layers.
    fn rename_tag_in_tree(&mut self, old: &str, new: &str) {
        let old_layer = format!("{old}{MATERIAL_LAYER_SUFFIX}");
        let mut groups = Vec::new();
        for node in &mut self.shader_tree.nodes {
            if let NodeKind::Group(g) = &mut node.kind
                && g.tag_type == TagType::Material
                && g.tag == TagMask::Name(old.to_owned())
            {
                g.tag = TagMask::Name(new.to_owned());
                if node.name == old {
                    node.name = new.to_owned();
                }
                groups.push(node.id);
            }
        }
        for node in &mut self.shader_tree.nodes {
            if node.parent.is_some_and(|p| groups.contains(&p))
                && matches!(node.kind, NodeKind::Material(_))
                && node.name == old_layer
            {
                node.name = format!("{new}{MATERIAL_LAYER_SUFFIX}");
            }
        }
    }

    /// Every polygon tagged `old`, in every mesh. A mesh with none keeps
    /// its shared polygon list.
    fn rename_tag_on_polygons(&mut self, old: &str, new: &str) {
        for item in &mut self.items {
            let mesh = &mut item.mesh;
            if !mesh.faces.iter().any(|f| f.material == old) {
                continue;
            }
            for face in mesh.faces.iter_mut() {
                if face.material == old {
                    face.material = new.to_owned();
                }
            }
        }
    }
}
