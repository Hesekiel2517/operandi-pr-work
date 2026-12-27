//! Static Mesh items (huge-scene-memory spec, HS-11..HS-16): a frozen mesh
//! for very dense data (CAD, scans). It is geometry only, usually triangulated,
//! and can be placed, hidden, parented and rendered like a mesh, but never
//! edited: no command may change its points or polygons, and none of them
//! can be selected (HS-13).
//!
//! A static mesh is an ordinary mesh item with `ItemCommon::static_mesh`
//! set, so everything that draws, renders, saves or exports a mesh item
//! does the same for it. What makes it static is one rule for every
//! command (`Editor::refuse_static_edits`, called with the geometry-lock
//! rule after each command) rather than a check in each tool.
//!
//! Change Type (HS-14) is `ItemCommonEdit::StaticMesh`: to a static mesh
//! it triangulates; back, the item becomes editable with its stored polygons.
//!
//! Memory (HS-11): a static mesh is kept packed (`MeshSlot::pack`, a few
//! long lists instead of a record per polygon, about a quarter of the
//! size). Code that reads one through `item.mesh` opens a full copy for
//! as long as it is needed; `Scene::pack_static` gives it back, after
//! every command here and after every frame in the app. Code that runs
//! every frame should look at a static mesh with `item.mesh.read()`,
//! which opens nothing.
use crate::polygons::polygon_triple::{QuadCut, triple_faces_with_refusals};
use crate::{Editor, Item, Mesh, PolygonRepresentation, Result, Scene};
use std::collections::HashMap;

/// What the user is told when a command would change a static mesh.
pub const REFUSED: &str =
    "Static Mesh items can't be edited. Use Change Type > Mesh in the Items list first";

impl crate::ItemData {
    /// A Static Mesh item (HS-14).
    pub fn is_static_mesh(&self) -> bool {
        self.common.static_mesh
    }
}

/// `mesh` as a static mesh holds it (HS-12): triangulated in Triple's order,
/// with its materials, UVs and other maps. Morph maps are dropped.
/// Polygons that can't be triangulated are kept as they are.
pub fn triangulated(mesh: &Mesh) -> Result<Mesh> {
    triangulated_with_refusals(mesh).map(|(mesh, _)| mesh)
}

/// Also count faces refused by Triple (provisional, HS-Q10). Recorded
/// degenerate faces already have their own import note.
pub(crate) fn triangulated_with_refusals(mesh: &Mesh) -> Result<(Mesh, usize)> {
    if mesh.attributes.representations.iter().any(|r| {
        matches!(
            r,
            PolygonRepresentation::Subdivs | PolygonRepresentation::CatmullClark
        )
    }) {
        // HS-12 freezes subdivision at its current level. Provisional:
        // the user freezes it first (docs/SPECIFICATION_QUESTIONS.md).
        return Err(
            "A Static Mesh can't hold subdivision polygons. Freeze the mesh first (Polygon > Freeze)"
                .into(),
        );
    }
    let split: Vec<u32> = (0..mesh.faces.len())
        .filter(|&f| {
            mesh.faces[f].vertices.len() > 3
                && !mesh.is_polyline(f)
                && !mesh.attributes.degenerate_faces.contains(&(f as u32))
        })
        .map(|f| f as u32)
        .collect();
    let mut refused = 0;
    let mut out = if split.is_empty() {
        mesh.clone()
    } else {
        match triple_faces_with_refusals(mesh, &split, QuadCut::CornerOrder, |_, _| {
            refused += 1;
            Ok(())
        })? {
            Some(tripled) => tripled.mesh,
            None => mesh.clone(),
        }
    };
    if !out.attributes.relative_morphs.is_empty() {
        out.attributes.relative_morphs.clear();
    }
    Ok((out, refused))
}

/// `item.setType` on mesh item `id` (HS-14): `type` "staticMesh" or
/// "mesh" as the Change Type command. `None` for any other item (a
/// light's types are its own: "Mesh" there is a Mesh Light).
pub(crate) fn set_type(e: &Editor, id: u64, name: &str) -> Option<crate::Command> {
    let item = e.scene.item(id)?;
    if !item.is_mesh() {
        return None;
    }
    let on = TYPE_WORDS
        .iter()
        .find(|(word, _)| word.eq_ignore_ascii_case(name))?
        .1;
    Some(crate::Command::EditItemCommon {
        items: vec![id],
        edit: crate::item_common::ItemCommonEdit::StaticMesh(on),
    })
}

/// `item.setType`'s type words for a mesh item, with whether each is the
/// static type. Provisional names (docs/SPECIFICATION_QUESTIONS.md).
const TYPE_WORDS: [(&str, bool); 3] =
    [("mesh", false), ("staticMesh", true), ("Static Mesh", true)];

/// One sweep of the open copies that packed meshes were given by being
/// read (`MeshSlot::has_spare_open`), over every item list that shares
/// them.
///
/// For holders of an item list they can only read, such as a list shared
/// between the scene and its undo steps: an open copy can't be dropped
/// through a shared reference (code may still be reading the mesh it
/// handed out), so the holder swaps in a list without them and the old
/// one, open copies and all, goes when its last holder lets go.
///
/// Lists that differ in one item share all the others, and each shared
/// item holds one mesh for all of them. So first every list is looked
/// through (`find`), then each is swapped (`without`), and an item gets
/// one replacement however many lists it is in: were each list to make
/// its own, the next read would open the mesh once per list.
#[derive(Default)]
pub struct OpenCopySweep {
    /// Item address -> the item (kept, so that its address isn't used
    /// again meanwhile) and its replacement.
    fresh: HashMap<usize, (Item, Item)>,
}

impl OpenCopySweep {
    /// Adds the items here that hold an open copy, and says whether there
    /// is one. One look per item; copies no other item.
    pub fn find(&mut self, items: &[Item]) -> bool {
        let mut any = false;
        for item in items.iter().filter(|i| i.mesh.has_spare_open()) {
            any = true;
            // A copied handle shares the item, open copy and all; only a
            // copy of the item's data leaves it behind (`Item::deep_copy`).
            self.fresh
                .entry(item.addr())
                .or_insert_with(|| (item.clone(), item.deep_copy()));
        }
        any
    }

    /// `items` with the found ones replaced, or `None` when it has none
    /// of them. Every other item is copied as cheaply as any scene copy
    /// (shared handles).
    pub fn without(&self, items: &[Item]) -> Option<Vec<Item>> {
        let fresh = |item: &Item| {
            item.mesh
                .has_spare_open()
                .then(|| self.fresh.get(&item.addr()))
                .flatten()
                .map(|(_, fresh)| fresh)
        };
        items.iter().any(|item| fresh(item).is_some()).then(|| {
            items
                .iter()
                .map(|item| fresh(item).unwrap_or(item).clone())
                .collect()
        })
    }
}

impl Scene {
    /// Packs every Static Mesh that has an open copy (see the module
    /// comment); says how many it packed. Cheap when there are none: one
    /// look per item.
    pub fn pack_static(&mut self) -> usize {
        // Looked for without borrowing the items mutably: that would give
        // the item list a new stamp every frame, and the picking cache
        // would compare every item again on each pointer move
        // (stamped_items.rs, huge-scene B4).
        let open: Vec<usize> = (0..self.items.len())
            .filter(|&k| self.items[k].common.static_mesh && !self.items[k].mesh.is_packed())
            .collect();
        let mut packed = 0;
        for k in open {
            if self.items[k].mesh.pack() {
                packed += 1;
            }
        }
        packed
    }

    /// Change Type (HS-14): the meshes `ids` get when they become static
    /// meshes (`on`) or editable meshes again, by item index. Errors name
    /// the first item that can't change; nothing has changed then.
    pub(crate) fn retyped_static(
        &self,
        ids: &[u64],
        on: bool,
    ) -> Result<Vec<(usize, Option<Mesh>)>> {
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            let index = self.item_index(*id).ok_or("Missing item")?;
            let item = &self.items[index];
            if !item.is_mesh() || item.instance_of.is_some() || item.reference.is_some() {
                return Err(format!("{} isn't a mesh item", item.name));
            }
            if item.is_static_mesh() == on {
                out.push((index, None));
                continue;
            }
            if on && (item.mesh_stack.is_some() || item.multires.is_some()) {
                return Err(format!(
                    "{} has a Mesh Stack or sculpt levels. Freeze them before changing it to a Static Mesh",
                    item.name
                ));
            }
            let mesh = on
                .then(|| triangulated(&item.mesh).map_err(|e| format!("{}: {e}", item.name)))
                .transpose()?;
            out.push((index, mesh));
        }
        Ok(out)
    }
}

impl Editor {
    /// HS-13, one rule for every command: a static mesh's points, polygons
    /// and maps are as they were before the command (`initial`), or the
    /// command is refused and nothing changes. Change Type itself turns
    /// the flag on or off in the same command, so it passes.
    pub(crate) fn refuse_static_edits(&self, initial: &Scene) -> Result<()> {
        for (_, item, old) in self.scene.items_changed_from(initial) {
            if !item.is_static_mesh() {
                continue;
            }
            // (The stamps say so at once: a packed mesh nobody wrote to
            // keeps its stamp. Slots compare without opening either.)
            if old.is_static_mesh() && old.mesh != item.mesh {
                return Err(REFUSED.into());
            }
        }
        Ok(())
    }
}
