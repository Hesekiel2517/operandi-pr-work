//! The Cage drawing style of meshes shown at the picked morph
//! (MORPH-PUSH.md MCG-06..18): the view draws the mesh without the morph
//! solid, as a picture only, and this adds the morphed one over it: Shade's
//! fill with the picked polygons, Wireframe's edges and Vector's lines, all
//! drawn by the graphics card (graphics/morph_cage_gpu.rs). Points, picked
//! edges, the rollover and picking keep to the morphed mesh, which is what
//! the shown scene holds.
use super::orbit_items::OrbitItems;
use super::*;
use crate::item_kinds_gpu::KindDraw;
use crate::morph_cage_gpu::{self, LineList};
use crate::onion_gpu;
use crate::subdivision_view::SubdivisionCache;
use crate::view::morph_cage_look::MorphCageLook;
use operandi_core::{Item, Scene};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The mesh content and smoothing a list was made from.
type From = (u64, Option<operandi_core::subdivision::SubdivisionSettings>);

fn from(item: &Item) -> From {
    (item.mesh.stamp(), item.subdivision.clone())
}

/// One mesh in Cage: the document's item and the morphed one's lines.
struct Caged {
    base: Item,
    base_from: From,
    lines: Option<(From, From, Arc<LineList>, Arc<LineList>)>,
}

/// What the fill was made from: each mesh with its matrix and picked
/// polygons, and the two colors.
#[derive(PartialEq)]
struct FillFrom {
    meshes: Vec<(u64, From, glam::DMat4, Vec<u32>)>,
    shade: Option<[u8; 4]>,
    picked: [u8; 4],
}

#[derive(Default)]
pub(crate) struct MorphCage {
    items: BTreeMap<u64, Caged>,
    /// The view being drawn shows no cages: `items` are another view's.
    hidden: bool,
    /// Smooth surfaces of the unmorphed meshes: the view's own cache holds
    /// the morphed ones' under the same item numbers.
    surfaces: SubdivisionCache,
    fill: Option<(FillFrom, Option<Arc<onion_gpu::Payload>>)>,
}

impl MorphCage {
    /// Finds the meshes of `shown` this view draws as a cage.
    pub(super) fn refresh(
        &mut self,
        editor: &Editor,
        display: &view_display::ViewDisplay,
        shown: &Scene,
    ) {
        if !display.settings.drawing.morph_cage.cage || editor.edit_morph().is_none() {
            // Another view may show them: only a dropped morph lets go.
            self.hidden = true;
            if editor.edit_morph().is_none() {
                *self = Self::default();
            }
            return;
        }
        self.hidden = false;
        let mut old = std::mem::take(&mut self.items);
        for item in &shown.items {
            let Some(base) = editor.morph_cage_base(item) else {
                continue;
            };
            let base_from = from(base);
            let kept = old.remove(&item.id);
            let caged = kept.filter(|c| c.base_from == base_from);
            let caged = caged.unwrap_or_else(|| Caged {
                base: base.clone(),
                base_from,
                lines: None,
            });
            self.items.insert(item.id, caged);
        }
    }

    /// The unmorphed mesh the view draws for item `id`, if it is a cage.
    pub(super) fn base(&self, id: u64) -> Option<&Item> {
        let caged = self.items.get(&id).filter(|_| !self.hidden);
        caged.map(|c| &c.base)
    }

    pub(super) fn surfaces(&self) -> &SubdivisionCache {
        &self.surfaces
    }

    /// Adds the morphed meshes to the frame `world`, which already draws
    /// the unmorphed ones.
    pub(super) fn add_to_world(
        &mut self,
        display: &view_display::ViewDisplay,
        shown: &Scene,
        surfaces: &SubdivisionCache,
        orbit: &OrbitItems,
        world: &mut crate::gpu::WorldDraw,
    ) {
        if self.hidden || self.items.is_empty() {
            return;
        }
        let drawn: Vec<(&Item, glam::DMat4)> = world
            .items
            .iter()
            .filter(|(.., group, _)| *group != crate::gpu::LookGroup::Hidden)
            .filter(|(id, ..)| self.items.contains_key(id))
            .filter_map(|(id, ..)| Some((shown.item(*id)?, orbit.matrix(shown, *id)?)))
            .collect();
        let drawing = &display.settings.drawing;
        let look = drawing.morph_cage;
        let fills_picked = drawing.selections && drawing.selected_filling;
        if let Some(payload) = self.fill(&drawn, shown, surfaces, look, fills_picked) {
            world.kinds.push(KindDraw {
                kind: morph_cage_gpu::FILL,
                item: 0,
                world: glam::DMat4::IDENTITY,
                selected: false,
                payload,
            });
        }
        for (item, matrix) in drawn {
            let Some(caged) = self.items.get_mut(&item.id) else {
                continue;
            };
            let (wires, vectors) = caged.lines(item, &self.surfaces, surfaces);
            for (switch, lines) in [(look.wireframe, wires), (look.vector, vectors)] {
                if switch.on && lines.len() > 0 {
                    world.kinds.push(KindDraw {
                        kind: morph_cage_gpu::LINES,
                        item: item.id,
                        world: matrix,
                        selected: false,
                        payload: Arc::new(morph_cage_gpu::Payload {
                            lines,
                            color: switch.rgba(),
                        }),
                    });
                }
            }
        }
    }

    /// Shade's fill, and the picked polygons in the selection's color.
    fn fill(
        &mut self,
        drawn: &[(&Item, glam::DMat4)],
        shown: &Scene,
        surfaces: &SubdivisionCache,
        look: MorphCageLook,
        fills_picked: bool,
    ) -> Option<Arc<onion_gpu::Payload>> {
        let selection = &shown.selection;
        let picks = fills_picked && selection.mode == Mode::Polygon;
        let bytes = |c: [f32; 4]| c.map(|v| (v * 255.).round() as u8);
        let picked = palette::selection_fill();
        let strength = palette::selection_fill_strength();
        let made_from = FillFrom {
            meshes: drawn
                .iter()
                .map(|(item, matrix)| {
                    let faces = if picks {
                        selection.faces_of(item.id).to_vec()
                    } else {
                        Vec::new()
                    };
                    (item.id, from(item), *matrix, faces)
                })
                .collect(),
            shade: look.shade.on.then(|| bytes(look.shade.rgba())),
            picked: bytes([
                f32::from(picked.r()) / 255.,
                f32::from(picked.g()) / 255.,
                f32::from(picked.b()) / 255.,
                strength,
            ]),
        };
        if let Some((from, payload)) = &self.fill
            && *from == made_from
        {
            return payload.clone();
        }
        let mut payload = onion_gpu::Payload::empty();
        for ((item, matrix), (.., faces)) in drawn.iter().zip(&made_from.meshes) {
            let faces: std::collections::HashSet<u32> = faces.iter().copied().collect();
            let color = |f: usize| match faces.contains(&(f as u32)) {
                true => Some(made_from.picked),
                false => made_from.shade,
            };
            if made_from.shade.is_none() && faces.is_empty() {
                continue;
            }
            match smooth(surfaces, item) {
                Some(s) => payload.add_polygons(&s.mesh, *matrix, |f| color(s.sources[f])),
                None => payload.add_polygons(&item.mesh, *matrix, color),
            }
        }
        let payload = (!payload.is_empty()).then(|| Arc::new(payload));
        self.fill = Some((made_from, payload.clone()));
        payload
    }

    #[cfg(test)]
    pub(crate) fn caged(&self) -> Vec<u64> {
        let shown = self.items.keys().filter(|_| !self.hidden);
        shown.copied().collect()
    }

    /// How many lines Wireframe and Vector have for item `id`.
    #[cfg(test)]
    pub(crate) fn counts(&self, id: u64) -> (usize, usize) {
        let lines = self.items.get(&id).and_then(|c| c.lines.as_ref());
        lines.map_or((0, 0), |(.., w, v)| (w.len(), v.len()))
    }

    #[cfg(test)]
    pub(crate) fn triangles(&self) -> u64 {
        let payload = self.fill.as_ref().and_then(|(_, p)| p.as_ref());
        payload.map_or(0, |p| p.triangles())
    }
}

impl Caged {
    /// The morphed mesh's edges and the lines from each moved point's old
    /// place to its new one, in the item's own space.
    fn lines(
        &mut self,
        morphed: &Item,
        base_surfaces: &SubdivisionCache,
        surfaces: &SubdivisionCache,
    ) -> (Arc<LineList>, Arc<LineList>) {
        let now = from(morphed);
        if let Some((base, made, wires, vectors)) = &self.lines
            && *base == self.base_from
            && *made == now
        {
            return (wires.clone(), vectors.clone());
        }
        let (mut wires, mut vectors) = (LineList::default(), LineList::default());
        let edges = morphed.mesh.edges();
        if operandi_core::subdivision::slot_has_smooth(&morphed.mesh) {
            // Traced over the smooth surface, as the plain wire is.
            let wanted = edges.into_iter().collect();
            let traced = crate::subdivision_view::edge_segments(
                surfaces,
                morphed,
                glam::DMat4::IDENTITY,
                &wanted,
            );
            for (a, b) in traced.into_iter().flat_map(|(_, segments)| segments) {
                wires.push(a, b);
            }
        } else {
            let at = &morphed.mesh.vertices;
            for (a, b) in edges {
                wires.push(at[a as usize], at[b as usize]);
            }
        }
        let places = |cache: &SubdivisionCache, item: &Item| {
            cache
                .shown_points(item)
                .unwrap_or_else(|| item.mesh.vertices.to_vec())
        };
        let (old, new) = (&self.base.mesh.vertices, &morphed.mesh.vertices);
        let (old_at, new_at) = (places(base_surfaces, &self.base), places(surfaces, morphed));
        for i in 0..old.len().min(new.len()) {
            if old[i] != new[i] {
                vectors.push(old_at[i], new_at[i]);
            }
        }
        let (wires, vectors) = (Arc::new(wires), Arc::new(vectors));
        self.lines = Some((self.base_from.clone(), now, wires.clone(), vectors.clone()));
        (wires, vectors)
    }
}

/// The smooth surface of `item`, if it has Subdivision polygons.
fn smooth(surfaces: &SubdivisionCache, item: &Item) -> Option<crate::subdivision_view::Surface> {
    operandi_core::subdivision::slot_has_smooth(&item.mesh)
        .then(|| surfaces.get(item))
        .flatten()
}

#[cfg(test)]
#[path = "morph_cage_tests.rs"]
mod tests;
