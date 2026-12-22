//! Picking whole meshes from the keyboard (measured 2026-12-22):
//! Swap Active and Background, and the Nth mesh of the Items list.
use crate::{Result, Scene};

/// The selection with its meshes swapped for the background ones (visible
/// and not selected), the first new mesh primary. `None` when there is no
/// background mesh: then nothing changes. Hidden meshes are never picked
/// up, and selected items that aren't meshes stay selected.
pub fn swapped_with_background(scene: &Scene) -> Option<Vec<u64>> {
    let selected = scene.selected_items();
    let background: Vec<u64> = scene
        .tree_order()
        .into_iter()
        .filter(|id| !selected.contains(id))
        .filter(|&id| {
            scene
                .item(id)
                .is_some_and(|i| i.is_mesh() && scene.shows(i))
        })
        .collect();
    (!background.is_empty()).then(|| with_other_items(scene, background))
}

/// The selection with its meshes replaced by the `number`th mesh (from 1)
/// of the Items list. Only meshes count, nested ones in their place.
pub fn nth_mesh(scene: &Scene, number: usize) -> Result<Vec<u64>> {
    let mesh = scene
        .tree_order()
        .into_iter()
        .filter(|&id| scene.item(id).is_some_and(|i| i.is_mesh()))
        .nth(number.wrapping_sub(1))
        .ok_or_else(|| format!("There is no mesh {number} in the list"))?;
    Ok(with_other_items(scene, vec![mesh]))
}

/// `meshes`, then the selected items that aren't meshes.
fn with_other_items(scene: &Scene, mut meshes: Vec<u64>) -> Vec<u64> {
    meshes.extend(
        scene
            .selected_items()
            .into_iter()
            .filter(|&id| scene.item(id).is_some_and(|i| !i.is_mesh())),
    );
    meshes
}
