//! Rename Material (GitHub #299): `operandi.material.rename old:<tag>
//! new:<tag>`, one undo step. It renames material tag `old` on every polygon
//! that carries it, in every mesh; every Material Group mask that names it;
//! the stored material settings (`Scene::materials`); and the `<old>
//! Material` layer `ensure_material` put in those groups. A group's label
//! follows only while it still reads `old` (the name Set Material gave
//! it): a group the user named differently keeps its label.
//!
//! Renaming a Material Group in the Shader Tree is a different thing: it
//! changes only the label, and the group keeps masking its tag.
use crate::command_exec::req_str;
use crate::shader_tree::{NodeKind, TagMask, TagType};
use crate::{Command, Editor, Result, Scene};
use serde_json::{Map, Value};

/// The command's name, as scripts and the Shader Tree menu run it.
pub const RENAME_MATERIAL: &str = "operandi.material.rename";

/// The suffix `ensure_material` gives a tag's own Material layer.
const MATERIAL_LAYER_SUFFIX: &str = " Material";

/// The command for `name`, or `None` when it isn't Rename Material.
pub(crate) fn script_command(name: &str, a: &Map<String, Value>) -> Result<Option<Command>> {
    if name != RENAME_MATERIAL {
        return Ok(None);
    }
    Ok(Some(Command::RenameMaterial {
        old: req_str(a, "old")?.to_owned(),
        new: req_str(a, "new")?.to_owned(),
    }))
}

impl Editor {
    /// Rename Material as one undo step ("Rename Material <new>"). A refusal
    /// changes nothing; renaming a material to its own name records nothing.
    pub(crate) fn rename_material(&mut self, old: &str, new: &str) -> Result<()> {
        self.require_idle()?;
        let mut candidate = self.scene.clone();
        if !candidate.rename_material(old, new)? {
            return Ok(());
        }
        let before = std::mem::replace(&mut self.scene, candidate);
        self.record(format!("Rename Material {}", new.trim()), before);
        Ok(())
    }
}

impl Scene {
    /// Renames material tag `old` to `new` (see the module comment). False
    /// when `new` is `old`, so nothing changed.
    pub(crate) fn rename_material(&mut self, old: &str, new: &str) -> Result<bool> {
        let new = new.trim();
        if !self.material_names().iter().any(|m| m == old) {
            return Err(format!("There is no material named {old}"));
        }
        if crate::material::is_default_name(old) {
            return Err(format!(
                "{old} is the default material, which can't be renamed"
            ));
        }
        if new.is_empty() {
            return Err("Type a material name".into());
        }
        if crate::material::is_default_name(new) {
            return Err(format!("{new} is the default material's name"));
        }
        if new == old {
            return Ok(false);
        }
        if self.material_names().iter().any(|m| m == new) {
            return Err(format!("A material named {new} already exists"));
        }
        self.rename_tag_in_tree(old, new);
        self.rename_tag_on_polygons(old, new);
        if let Some(settings) = self.materials.remove(old) {
            self.materials.insert(new.to_owned(), settings);
        }
        Ok(true)
    }

    /// The group masks naming `old`, the labels still reading `old` and
    /// those groups' `<old> Material` layers.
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
