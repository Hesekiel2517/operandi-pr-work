//! Shader tree edits (ShaderTreeEdit) and how the scene applies them.
use super::*;

/// Edits the Shading panel makes; each is one undo step.
#[derive(Clone, Debug, PartialEq)]
pub enum ShaderTreeEdit {
    Add {
        layer: NewLayer,
        /// The selected row Add Layer places relative to.
        selected: Option<NodeId>,
    },
    Remove(Vec<NodeId>),
    Move {
        ids: Vec<NodeId>,
        drop: Drop,
    },
    /// Eye column; several rows when a click-drag sweeps across them.
    SetEnable {
        ids: Vec<NodeId>,
        enable: bool,
    },
    /// Editor Color of several layers, one undo step (note 10, IC-B3).
    SetEditorColor {
        ids: Vec<NodeId>,
        color: Option<crate::EditorColor>,
    },
    /// Any other single-layer edit (rename, blend, opacity, effect,
    /// channels, Locator setting). `continuing` folds it into the previous
    /// step of the same layer, so one opacity drag is one undo step.
    Replace {
        node: Node,
        continuing: bool,
    },
    /// #299: rename Material Group `group`, which is named after the
    /// material tag it masks, and that tag with it (material_rename.rs).
    RenameMaterial {
        group: NodeId,
        name: String,
    },
    /// MN-07.1: a picture dropped on a surface. A new Image Map layer
    /// showing it goes to the top of the material group masking `tag` (the
    /// polygon's material), or to the tree's top level when no group masks
    /// it. One step.
    AddImageForTag {
        tag: String,
        image: (String, u32, u32),
    },
    /// An Image Map layer's Image: a picture file (added to the scene's
    /// images if new) or `None` to clear it.
    SetImage {
        node: NodeId,
        image: Option<(String, u32, u32)>,
    },
    /// The Texture Locator sub-tab: a locator item's settings and transform
    /// (Position, Rotation and order, Size = scale). `continuing` folds a
    /// drag into one step.
    SetLocator {
        locator: u64,
        settings: Box<crate::texture_locator::TextureLocator>,
        transform: crate::scene::Transform,
        continuing: bool,
    },
    /// Auto Size: the locator of texture layer `layer` moves to the centre
    /// of the surfaces the layer applies to and takes their size.
    AutoSize {
        layer: NodeId,
    },
    /// Apply Scale (group extras §1, XQ-3): bakes Material Group `group`'s
    /// Scale into the materials and texture locators inside it and sets
    /// the Scale back to 100 %.
    ApplyScale {
        group: NodeId,
    },
    /// A Render Output's settings (render outputs v1 §2). `continuing`
    /// folds a drag into one step.
    SetOutput {
        node: NodeId,
        settings: Box<crate::render_outputs::OutputSettings>,
        continuing: bool,
    },
    /// Duplicate (layer menu §2): an independent copy directly above each
    /// top-most layer.
    Duplicate(Vec<NodeId>),
    /// Paste (layer menu §5): the clipboard's layers directly above
    /// `selected`.
    Paste {
        clip: Box<crate::shader_layer_menu::ShaderClipboard>,
        selected: Option<NodeId>,
    },
    /// Paste Values (layer menu §5): `from`'s settings onto layers of the
    /// same type.
    PasteValues {
        from: Box<Node>,
        targets: Vec<NodeId>,
    },
    /// Select Polygons (layer menu §7): the polygons the Material Group
    /// around the layer matches, in Polygon mode.
    SelectPolygons(NodeId),
    /// Change Type (layer menu §6): texture layer `node` becomes a layer
    /// of type `to` in place.
    ChangeType {
        node: NodeId,
        to: NewLayer,
    },
    /// Create Instance (layer menu §3): a linked clone directly above each
    /// top-most layer.
    CreateInstance(Vec<NodeId>),
    /// Drag onto the Library heading (layer menu §4): Material Groups
    /// become Library items.
    ToLibrary(Vec<NodeId>),
    /// Drag a Library item into the tree: a reference at `drop`.
    AddReference {
        library: NodeId,
        drop: Drop,
    },
    /// References ▸ De-Reference: real, unlinked copies in their place.
    DeReference(Vec<NodeId>),
    /// Delete Library items after turning their references into copies.
    DeReferenceAndRemove(Vec<NodeId>),
    /// Lock Preset / Unlock Preset on a Library item.
    SetLocked {
        node: NodeId,
        locked: bool,
    },
    /// Revert to Source: drop instance `node`'s overrides at `paths` (JSON
    /// pointers, shader_instances.rs), or all of them for `None`.
    RevertToSource {
        node: NodeId,
        paths: Option<Vec<String>>,
    },
    /// Import Node Material (NM-05): graphs read by
    /// `node_graph::import` join the Nodes section, each with a Node
    /// Material layer placed as Add Layer places one. `images` are the
    /// graphs' image files with their sizes, for Clips (NM-21).
    ImportNodeGraphs {
        graphs: Vec<crate::node_graph::StoredGraph>,
        images: Vec<(String, u32, u32)>,
        selected: Option<NodeId>,
    },
    /// A shared graph's exposed default (NM-04): every layer using the
    /// graph that doesn't override it follows. `continuing` folds a drag.
    SetNodeGraphDefault {
        graph: u64,
        input: String,
        value: Vec<f64>,
        continuing: bool,
    },
    /// A node-view change in Material Group `group` (node_view.rs,
    /// NE-02..NE-16): one undo step, named after it (NE-18).
    Nodes {
        group: NodeId,
        edit: crate::node_view::NodeEdit,
    },
}

impl crate::Editor {
    pub(crate) fn edit_shader_tree(&mut self, edit: ShaderTreeEdit) -> crate::Result<()> {
        if self.session.pen_draft.is_some() {
            return Err("Finish or Cancel Pen before editing the shader tree".into());
        }
        if self.i2_active() {
            return Err("Finish or Cancel the Extrude stage before editing the shader tree".into());
        }
        self.require_idle()?;
        let mut candidate = self.scene.clone();
        // An older file's materials join the tree on its first edit, so the
        // tree being edited is the one its renders already show.
        candidate.shader_tree = self.scene.render_shader_tree().into_owned();
        let tree_before = candidate.shader_tree.clone();
        let mut unlocking = false;
        let mut next = self.scene.next_id.max(self.next_item_id);
        let mut fold = None;
        let label = match edit {
            ShaderTreeEdit::Add { layer, selected } => {
                let id = candidate.shader_tree.add(layer, selected)?;
                // Every texture layer gets its own locator (spec §1).
                let node = candidate.shader_tree.get(id).expect("just added").clone();
                if let NodeKind::Texture(t) = &node.kind {
                    let settings = crate::Scene::starting_locator(&t.source);
                    let locator = candidate.add_texture_locator(&mut next, &node.name, settings)?;
                    let i = candidate.shader_tree.index(id).expect("just added");
                    if let NodeKind::Texture(t) = &mut candidate.shader_tree.nodes[i].kind {
                        t.locator = Some(locator);
                    }
                }
                format!("Add {}", layer.label())
            }
            ShaderTreeEdit::Remove(ids) => {
                // A source takes its instances with it, a Library item its
                // references (layer menu §3, §4).
                let ids = candidate.shader_tree.with_references(&ids);
                let ids = candidate.shader_tree.with_instances(&ids);
                let before: Vec<u64> = candidate.shader_tree.locators_in(&ids);
                candidate.shader_tree.remove(&ids)?;
                candidate.drop_unused_locators(&before);
                "Delete Shader Layers".into()
            }
            ShaderTreeEdit::Move { ids, drop } => {
                if ids.iter().any(|&id| {
                    candidate
                        .shader_tree
                        .get(id)
                        .is_some_and(|n| n.extras.library)
                }) {
                    return Err(
                        "Drag a Library item into the tree to drop a reference to it".into(),
                    );
                }
                candidate.shader_tree.move_to(&ids, drop)?;
                "Move Shader Layers".into()
            }
            ShaderTreeEdit::SetEnable { ids, enable } => {
                for id in ids {
                    let tree = &mut candidate.shader_tree;
                    let mut node = tree.get(id).ok_or("Missing shader tree layer")?.clone();
                    node.layer.enable = enable;
                    tree.replace(node)?;
                }
                "Shader Layer Visibility".into()
            }
            ShaderTreeEdit::SetEditorColor { ids, color } => {
                for id in ids {
                    let tree = &mut candidate.shader_tree;
                    let mut node = tree.get(id).ok_or("Missing shader tree layer")?.clone();
                    node.layer.editor_color = color;
                    tree.replace(node)?;
                }
                "Editor Color".into()
            }
            ShaderTreeEdit::Replace { node, continuing } => {
                if continuing {
                    fold = Some(node.id);
                }
                candidate.replace_shader_layer(node)?
            }
            ShaderTreeEdit::RenameMaterial { group, name } => {
                candidate.rename_material(group, &name)?;
                format!("Rename Material {}", name.trim())
            }
            ShaderTreeEdit::AddImageForTag { tag, image } => {
                let mask = TagMask::Name(tag);
                let group = candidate
                    .shader_tree
                    .nodes
                    .iter()
                    .find(|n| {
                        n.parent.is_none()
                            && matches!(&n.kind, NodeKind::Group(g)
                                if g.tag_type == TagType::Material && g.tag == mask)
                    })
                    .map(|n| n.id);
                let id = candidate.shader_tree.add(NewLayer::ImageMap, group)?;
                let mut node = candidate.shader_tree.get(id).expect("just added").clone();
                if let NodeKind::Texture(t) = &mut node.kind {
                    let settings = crate::Scene::starting_locator(&t.source);
                    t.locator =
                        Some(candidate.add_texture_locator(&mut next, &node.name, settings)?);
                    if let TextureSource::ImageMap { image: slot, .. } = &mut t.source {
                        let (path, width, height) = image;
                        *slot = Some(candidate.image_for_path(&path, width, height)?);
                    }
                }
                candidate.shader_tree.replace(node)?;
                "Add Image Map".into()
            }
            ShaderTreeEdit::SetImage { node, image } => {
                let tree = &mut candidate.shader_tree;
                let mut layer = tree.get(node).ok_or("Missing shader tree layer")?.clone();
                let NodeKind::Texture(TextureLayer {
                    source: TextureSource::ImageMap { image: slot, .. },
                    ..
                }) = &mut layer.kind
                else {
                    return Err("Only an Image Map layer has an Image".into());
                };
                *slot = match image {
                    Some((path, width, height)) => {
                        Some(candidate.image_for_path(&path, width, height)?)
                    }
                    None => None,
                };
                candidate.shader_tree.replace(layer)?;
                "Shader Image".into()
            }
            ShaderTreeEdit::SetLocator {
                locator,
                settings,
                transform,
                continuing,
            } => {
                settings.validate()?;
                let item = candidate
                    .items
                    .iter_mut()
                    .find(|i| i.id == locator && i.texture_locator().is_some())
                    .ok_or("Missing Texture Locator")?;
                item.texture = Some(crate::texture_locator::TextureItem::Locator(settings));
                item.transform = transform;
                if continuing {
                    fold = Some(locator);
                }
                format!("Edit {}", item.name)
            }
            ShaderTreeEdit::SetOutput {
                node,
                settings,
                continuing,
            } => {
                let name = match candidate.shader_tree.get(node) {
                    Some(n) if matches!(n.kind, NodeKind::RenderOutput(_)) => n.name.clone(),
                    _ => return Err("Select a Render Output".into()),
                };
                if settings.is_default() {
                    candidate.shader_tree.outputs.remove(&node);
                } else {
                    candidate.shader_tree.outputs.insert(node, *settings);
                }
                if continuing {
                    fold = Some(node);
                }
                format!("Edit {name}")
            }
            ShaderTreeEdit::Duplicate(ids) => {
                candidate.duplicate_shader_layers(&mut next, &ids)?;
                "Duplicate Shader Layers".into()
            }
            ShaderTreeEdit::Paste { clip, selected } => {
                candidate.paste_shader_layers(&mut next, &clip, selected)?;
                "Paste Shader Layers".into()
            }
            ShaderTreeEdit::PasteValues { from, targets } => {
                candidate.shader_tree.paste_values(&from, &targets)?;
                "Paste Values".into()
            }
            ShaderTreeEdit::ToLibrary(ids) => {
                candidate.shader_tree.move_to_library(&ids)?;
                "Add to Library".into()
            }
            ShaderTreeEdit::AddReference { library, drop } => {
                candidate.shader_tree.add_reference(library, drop)?;
                "Add Reference".into()
            }
            ShaderTreeEdit::DeReference(ids) => {
                candidate.dereference(&mut next, &ids)?;
                "De-Reference".into()
            }
            ShaderTreeEdit::DeReferenceAndRemove(ids) => {
                let refs = candidate.shader_tree.references_deleted_with(&ids);
                if !refs.is_empty() {
                    candidate.dereference(&mut next, &refs)?;
                }
                let ids = candidate.shader_tree.with_instances(&ids);
                let before: Vec<u64> = candidate.shader_tree.locators_in(&ids);
                candidate.shader_tree.remove(&ids)?;
                candidate.drop_unused_locators(&before);
                "Delete Shader Layers".into()
            }
            ShaderTreeEdit::SetLocked { node, locked } => {
                unlocking = true;
                candidate.shader_tree.set_locked(node, locked)?;
                if locked {
                    "Lock Preset"
                } else {
                    "Unlock Preset"
                }
                .into()
            }
            ShaderTreeEdit::CreateInstance(ids) => {
                candidate.shader_tree.create_instances(&ids)?;
                "Create Instance".into()
            }
            ShaderTreeEdit::RevertToSource { node, paths } => {
                candidate
                    .shader_tree
                    .revert_overrides(node, paths.as_deref())?;
                "Revert to Source".into()
            }
            ShaderTreeEdit::ChangeType { node, to } => {
                candidate.shader_tree.change_type(node, to)?;
                format!("Change Type to {}", to.label())
            }
            ShaderTreeEdit::SelectPolygons(id) => {
                candidate.select_shader_polygons(id)?;
                "Select Polygons".into()
            }
            ShaderTreeEdit::ApplyScale { group } => {
                let Some(NodeKind::Group(g)) =
                    candidate.shader_tree.get(group).map(|n| n.kind.clone())
                else {
                    return Err("Select a Material Group".into());
                };
                let sc = g.scale.clone();
                if sc.scale == 1. {
                    return Err("The group's Scale is already 100%".into());
                }
                let inside: Vec<NodeId> = candidate
                    .shader_tree
                    .nodes
                    .iter()
                    .filter(|n| n.id != group && candidate.shader_tree.is_within(n.id, group))
                    .map(|n| n.id)
                    .collect();
                let mut locators = std::collections::BTreeSet::new();
                for node in &mut candidate.shader_tree.nodes {
                    if !inside.contains(&node.id) {
                        continue;
                    }
                    match &mut node.kind {
                        NodeKind::Material(m) => {
                            let k = sc.scale;
                            if sc.bump_amplitude {
                                m.bump_amplitude *= k;
                            }
                            if sc.absorption_distance {
                                m.absorption_distance *= k;
                            }
                            if sc.displacement_distance {
                                m.displacement_distance *= k;
                            }
                            if sc.subsurface_distance {
                                m.subsurface_distance *= k;
                            }
                        }
                        NodeKind::Texture(t) if !t.ignore_scale_group => {
                            locators.extend(t.locator);
                        }
                        _ => {}
                    }
                }
                // Each locator once, even when several layers share it
                // (layers outside the group then change too; XQ-3).
                for item in &mut candidate.items {
                    if !locators.contains(&item.id) {
                        continue;
                    }
                    let Some(crate::texture_locator::TextureItem::Locator(l)) = &mut item.texture
                    else {
                        continue;
                    };
                    if l.reads_uvs() {
                        if sc.uv {
                            l.repeat = l.repeat.map(|r| r / sc.scale);
                        }
                    } else if sc.size {
                        item.transform.scale *= sc.scale;
                    }
                }
                if let Some(NodeKind::Group(g)) = candidate
                    .shader_tree
                    .nodes
                    .iter_mut()
                    .find(|n| n.id == group)
                    .map(|n| &mut n.kind)
                {
                    g.scale.scale = 1.;
                }
                "Apply Scale".into()
            }
            ShaderTreeEdit::ImportNodeGraphs {
                graphs,
                images,
                selected,
            } => {
                for (path, w, h) in &images {
                    candidate.image_for_path(path, *w, *h)?;
                }
                let n = graphs.len();
                candidate.shader_tree.import_node_graphs(graphs, selected)?;
                if n == 1 {
                    "Import Node Material".into()
                } else {
                    "Import Node Materials".into()
                }
            }
            ShaderTreeEdit::SetNodeGraphDefault {
                graph,
                input,
                value,
                continuing,
            } => {
                candidate
                    .shader_tree
                    .set_node_graph_default(graph, &input, value)?;
                if continuing {
                    fold = Some(graph);
                }
                format!("Edit {input}")
            }
            ShaderTreeEdit::Nodes { group, edit } => {
                let applied = candidate.shader_tree.edit_nodes(group, edit)?;
                if !applied.remove_layers.is_empty() {
                    // NE-06/NE-19: deleting a layer's box is Delete Shader
                    // Layers, in the same step as the rest of the edit.
                    let ids = candidate
                        .shader_tree
                        .with_references(&applied.remove_layers);
                    let ids = candidate.shader_tree.with_instances(&ids);
                    let before: Vec<u64> = candidate.shader_tree.locators_in(&ids);
                    candidate.shader_tree.remove(&ids)?;
                    candidate.drop_unused_locators(&before);
                }
                if applied.continuing {
                    fold = Some(group);
                }
                applied.label
            }
            ShaderTreeEdit::AutoSize { layer } => {
                let locator = match candidate.shader_tree.get(layer).map(|n| &n.kind) {
                    Some(NodeKind::Texture(t)) => t.locator,
                    _ => return Err("Select a texture layer".into()),
                }
                .filter(|&l| candidate.texture_locator(l).is_some())
                .ok_or("That layer has no Texture Locator")?;
                let world = candidate
                    .texture_locator(locator)
                    .is_some_and(|l| l.world_coordinates);
                let (centre, size) = candidate
                    .auto_size_box(layer, world)
                    .ok_or("The layer applies to no polygons")?;
                // The locator's parent (the Texture Group) may be moved:
                // place it in the parent's space.
                let parent = candidate.item(locator).and_then(|i| i.parent);
                let to_parent = match parent {
                    Some(p) => candidate.world_matrix(p)?.inverse(),
                    None => glam::DMat4::IDENTITY,
                };
                let item = candidate.item_mut(locator).expect("checked");
                item.transform.translation = to_parent.transform_point3(centre);
                // A uniform Size stays uniform: all three take the largest
                // side (TL-Q19, chosen). Otherwise each axis takes its own
                // side, and a flat side keeps its size (TL-Q03).
                let scale = item.transform.scale;
                if scale.x == scale.y && scale.y == scale.z {
                    let largest = size.max_element();
                    if largest > 1e-9 {
                        item.transform.scale = glam::DVec3::splat(largest);
                    }
                } else {
                    for k in 0..3 {
                        if size[k] > 1e-9 {
                            item.transform.scale[k] = size[k];
                        }
                    }
                }
                format!("Auto Size {}", item.name)
            }
        };
        // Instances follow their sources; edits made on an instance become
        // its overrides (layer menu §3).
        candidate.shader_tree.sync_instances(Some(&tree_before))?;
        // Wires into layers that went or left their group go too (NE-13).
        candidate.shader_tree.prune_node_views();
        if !unlocking {
            candidate.shader_tree.check_locks(&tree_before)?;
        }
        candidate.shader_tree.validate()?;
        // Planar spec: Size clamps at 0.001 m (SetLocator, Apply Scale,
        // Auto Size).
        candidate.clamp_locator_sizes();
        // Items change only with locators; a full check costs a pass over
        // every mesh, so plain layer edits (opacity drags) skip it.
        if candidate.items.len() != self.scene.items.len()
            || candidate
                .items
                .iter()
                .zip(&self.scene.items)
                .any(|(a, b)| a.id != b.id || a.texture != b.texture || a.transform != b.transform)
        {
            candidate.validate()?;
        }
        if candidate == self.scene {
            return Ok(());
        }
        self.next_item_id = self.next_item_id.max(candidate.next_id);
        // A continuing edit replaces the previous step's result when that
        // step was this same layer's last edit and nothing came after it.
        if fold.is_some()
            && self.history.redo.is_empty()
            && let Some(last) = self.history.undo.last_mut().map(std::sync::Arc::make_mut)
            && last.label == label
            && last.after == self.scene
        {
            last.after = candidate.clone();
            self.scene = candidate;
            return Ok(());
        }
        let before = std::mem::replace(&mut self.scene, candidate);
        self.record(label, before);
        Ok(())
    }
}

impl ShaderTree {
    /// The locators of the texture layers in (or inside) `ids`.
    pub fn locators_in(&self, ids: &[NodeId]) -> Vec<u64> {
        self.nodes
            .iter()
            .filter(|n| ids.iter().any(|&id| self.is_within(n.id, id)))
            .filter_map(|n| match &n.kind {
                NodeKind::Texture(t) => t.locator,
                _ => None,
            })
            .collect()
    }
}

impl crate::Scene {
    /// ShaderTreeEdit::Replace on a candidate scene: one layer's new
    /// settings. Returns the undo step's name.
    fn replace_shader_layer(&mut self, node: Node) -> crate::Result<String> {
        let id = node.id;
        // The Locator setting may only point at a Texture Locator.
        let old = self
            .shader_tree
            .get(id)
            .and_then(|n| match &n.kind {
                NodeKind::Texture(t) => Some(t.locator),
                _ => None,
            })
            .flatten();
        let new = match &node.kind {
            NodeKind::Texture(t) => t.locator,
            _ => None,
        };
        if new != old
            && let Some(l) = new
            && self.texture_locator(l).is_none()
        {
            return Err("The Locator must be a Texture Locator item".into());
        }
        self.shader_tree.replace(node)?;
        // Pointing a layer at another locator leaves the old one
        // unused: it goes, as when the layer is deleted.
        if new != old
            && let Some(old) = old
        {
            self.drop_unused_locators(&[old]);
        }
        let label = format!(
            "Edit {}",
            self.shader_tree
                .get(id)
                .map_or("Shader Layer", |n| n.name.as_str())
        );
        Ok(label)
    }
}
