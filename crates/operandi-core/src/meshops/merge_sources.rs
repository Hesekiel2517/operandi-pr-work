//! What Merge Meshes reads (GitHub #3034, spec
//! merge-meshes-2026-12-31/MERGE-SOURCES.md, MMS-xx): which meshes its
//! links stand for, in which order, and its Mesh Layer, the step of a
//! source's own stack the merge stops at.
use crate::Scene;
use crate::mesh_stack::{MeshStack, OpKind, op_labels};
use crate::mesh_stack_items::{MERGE_MESHES_OP, index_picks};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// Merge Meshes' value holding its Mesh Layer (MMS-42).
pub const MESH_LAYER_KEY: &str = "filterIdent";
/// The Mesh Layer "(none)": every source's finished mesh.
pub const FINISHED: &str = "none";
/// The Mesh Layer Base Mesh: every source without its steps.
pub const BASE_MESH: &str = "__base__";

/// How far up the sources' own stacks an operation reads (MMS-41, MMS-44).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeshLayer {
    /// The finished mesh.
    Finished,
    /// No step at all, for every source.
    Base,
    /// `item`'s mesh after its step `op`; other sources come in finished.
    Step { item: u64, op: u64 },
}

impl MeshLayer {
    /// A saved Mesh Layer: `none`, `__base__`, or a step as
    /// `<item id>:<step id>` (step ids count per stack). Any other text is
    /// the finished mesh (MMS-43).
    pub fn read(text: &str) -> Self {
        if text == BASE_MESH {
            return Self::Base;
        }
        let step = text
            .split_once(':')
            .and_then(|(item, op)| Some((item.parse().ok()?, op.parse().ok()?)));
        step.map_or(Self::Finished, |(item, op)| Self::Step { item, op })
    }

    /// The text [`Self::read`] reads back.
    pub fn text(self) -> String {
        match self {
            Self::Finished => FINISHED.into(),
            Self::Base => BASE_MESH.into(),
            Self::Step { item, op } => format!("{item}:{op}"),
        }
    }

    /// The step of `item`'s `stack` to stop at. A step that is gone or
    /// doesn't run is no limit (MMS-43).
    pub(crate) fn step_in(self, item: u64, stack: &MeshStack) -> Option<u64> {
        match self {
            Self::Step { item: of, op } if of == item => {
                stack.ops.iter().find(|o| o.id == op && o.live())?;
                Some(op)
            }
            _ => None,
        }
    }
}

/// The choices of Mesh Layer for Merge Meshes' `values`, as (saved text,
/// label): "(none)", the steps of the linked meshes with the last link and
/// the last step on top, then Base Mesh (MMS-40, MMS-44). A group's or a
/// child's steps aren't listed (MMS-45); without a source only "(none)" is
/// left (MMS-46). With several stacks to choose from, a step is named with
/// its mesh.
pub fn mesh_layer_choices(scene: &Scene, values: &Value) -> Vec<(String, String)> {
    let mut out = vec![(FINISHED.to_owned(), "(none)".to_owned())];
    let sources = source_ids(values);
    if sources.is_empty() {
        return out;
    }
    let stacks: Vec<_> = sources
        .iter()
        .filter_map(|&id| scene.item(id))
        .filter_map(|i| Some((i, i.mesh_stack.as_ref().filter(|s| !s.ops.is_empty())?)))
        .collect();
    for (item, stack) in stacks.iter().rev() {
        let labels = op_labels(&stack.ops);
        for (op, label) in stack.ops.iter().zip(labels).rev() {
            let layer = MeshLayer::Step {
                item: item.id,
                op: op.id,
            };
            let label = if stacks.len() > 1 {
                format!("{}: {label}", item.name)
            } else {
                label
            };
            out.push((layer.text(), label));
        }
    }
    out.push((BASE_MESH.to_owned(), "Base Mesh".to_owned()));
    out
}

/// What Merge Meshes' panel says when a linked item group adds nothing
/// because Merge Hierarchy is off (MMS-20).
pub fn idle_group(scene: &Scene, type_id: &str, values: &Value) -> Option<String> {
    if type_id != MERGE_MESHES_OP || values["hierarchy"].as_bool() == Some(true) {
        return None;
    }
    let group = source_ids(values)
        .into_iter()
        .find_map(|id| scene.group(id))?;
    Some(format!(
        "Turn on Merge Hierarchy to merge the meshes in {}.",
        group.name
    ))
}

/// The linked ids in link order, each once (MMS-03).
fn source_ids(values: &Value) -> Vec<u64> {
    let mut seen = HashSet::new();
    let list = values["sources"].as_array().into_iter().flatten();
    list.filter_map(Value::as_u64)
        .filter(|&id| id != 0 && seen.insert(id))
        .collect()
}

/// The meshes Merge Meshes on `reader` merges, in order (MMS-10..32).
/// Index counts links; a group is one of them (MMS-30). Bad Index text
/// links nothing: the step then fails with the reason.
pub(crate) fn merged_meshes(values: &Value, scene: &Scene, reader: Option<u64>) -> Vec<u64> {
    let links = source_ids(values);
    let index = values["index"].as_str().unwrap_or_default();
    let Ok(picks) = index_picks(index, links.len()) else {
        return Vec::new();
    };
    let hierarchy = values["hierarchy"].as_bool().unwrap_or(false);
    let mut walk = Walk::new(scene, &links, reader);
    // Every link is walked, picked or not: a mesh belongs to the first
    // link that holds it (MMS-31).
    let found: Vec<Vec<u64>> = links.iter().map(|&id| walk.link(id, hierarchy)).collect();
    picks.into_iter().flat_map(|i| found[i].clone()).collect()
}

/// Finds the meshes under Merge Meshes' links, each one once (MMS-13).
struct Walk<'a> {
    scene: &'a Scene,
    /// Linked by themselves: they come in at their own link.
    linked: HashSet<u64>,
    /// The mesh the result goes to, never merged into itself (MMS-24).
    reader: Option<u64>,
    seen: HashSet<u64>,
    /// Child items by parent, in scene order; made when first needed.
    children: Option<HashMap<u64, Vec<u64>>>,
}

impl<'a> Walk<'a> {
    fn new(scene: &'a Scene, links: &[u64], reader: Option<u64>) -> Self {
        Self {
            scene,
            linked: links.iter().copied().collect(),
            reader,
            seen: HashSet::new(),
            children: None,
        }
    }

    /// The meshes link `id` brings in.
    fn link(&mut self, id: u64, hierarchy: bool) -> Vec<u64> {
        let mut out = Vec::new();
        if self.scene.group(id).is_some() {
            // MMS-20: a group adds something only with Merge Hierarchy on.
            if hierarchy {
                for member in self.scene.group_members(id) {
                    if !self.linked.contains(&member) {
                        self.tree(member, &mut out);
                    }
                }
            }
            return out;
        }
        // An id that names nothing is kept, so it shows as a missing input
        // (SAFE-08).
        let is_mesh = self.scene.item(id).is_none_or(|i| i.is_mesh());
        if is_mesh {
            out.push(id);
        }
        // A Group Locator stands for the meshes under it.
        if hierarchy || !is_mesh {
            for child in self.children_of(id) {
                self.tree(child, &mut out);
            }
        }
        out
    }

    /// `top` and everything under it, children right after their parent
    /// (MMS-12). Items that aren't meshes only pass their children on
    /// (MMS-22).
    fn tree(&mut self, top: u64, out: &mut Vec<u64>) {
        let mut next = vec![top];
        while let Some(id) = next.pop() {
            if self.linked.contains(&id) || !self.seen.insert(id) {
                continue;
            }
            let merges = |i: &crate::Item| i.is_mesh() && i.kit.is_none();
            if Some(id) != self.reader && self.scene.item(id).is_some_and(merges) {
                out.push(id);
            }
            next.extend(self.children_of(id).into_iter().rev());
        }
    }

    fn children_of(&mut self, id: u64) -> Vec<u64> {
        let children = self.children.get_or_insert_with(|| {
            let mut map: HashMap<u64, Vec<u64>> = HashMap::new();
            for item in &self.scene.items {
                if let Some(parent) = item.parent {
                    map.entry(parent).or_default().push(item.id);
                }
            }
            map
        });
        children.get(&id).cloned().unwrap_or_default()
    }
}

/// Takes the deleted group `group` out of every Merge Meshes step, so the
/// links after it move up (MMS-27).
pub(crate) fn unlink_group(scene: &mut Scene, group: u64) {
    let linked = |kind: &OpKind| {
        kind.type_id() == MERGE_MESHES_OP && source_ids(&kind.values()).contains(&group)
    };
    let holders: Vec<u64> = scene
        .items
        .iter()
        .filter(|i| {
            i.mesh_stack
                .iter()
                .flat_map(|s| &s.ops)
                .any(|o| linked(&o.kind))
        })
        .map(|i| i.id)
        .collect();
    for id in holders {
        let Some(stack) = scene.item_mut(id).and_then(|i| i.mesh_stack.as_mut()) else {
            continue;
        };
        for op in stack.ops.iter_mut().filter(|o| linked(&o.kind)) {
            if let OpKind::Op { values, .. } = &mut op.kind
                && let Some(sources) = values["sources"].as_array_mut()
            {
                sources.retain(|v| v.as_u64() != Some(group));
            }
        }
    }
}

/// A Mesh Layer text whose mesh got a new id (`new` finds it): the layer
/// follows the mesh (MMS-48), or is dropped with it.
pub(crate) fn relink_layer(value: &mut Value, new: impl Fn(u64) -> Option<u64>) {
    if let MeshLayer::Step { item, op } = MeshLayer::read(value.as_str().unwrap_or_default()) {
        let layer = new(item).map_or(MeshLayer::Finished, |item| MeshLayer::Step { item, op });
        *value = layer.text().into();
    }
}
