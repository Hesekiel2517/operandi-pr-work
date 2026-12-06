//! The UV view's GPU layers (uv_gpu.rs), in the order the shapes they
//! replace were drawn: Distortion, the selected polygons' fill, Overlap,
//! Flipped, the wireframe, seams, then the selected edges or the points.
//!
//! Layers that depend only on the map are made once per mesh version and
//! kept with its `UvData`; the ones the selection colours are made again
//! only when the selection or the selection mode changes. Colours come
//! from the viewport palette, so a layer remembers the colours it was made
//! with and a theme change makes it again.
use super::uv_cache::UvData;
use super::uv_gpu::{Fills, Layer, Segments};
use super::*;
use std::cell::RefCell;
use std::sync::Arc;

/// The wire's, seams', selected edges' widths and the points' radii in
/// points, as the shapes drew them.
const WIRE_WIDTH: f32 = 1.0;
const SEAM_WIDTH: f32 = 1.5;
const SELECTED_EDGE_WIDTH: f32 = 2.5;
const POINT_RADIUS: f32 = 2.;
const SELECTED_POINT_RADIUS: f32 = 3.5;

/// One memoised layer: the inputs it was made from, and the layer.
type Memo<K> = RefCell<Option<(K, Arc<Layer>)>>;

fn memo<K: PartialEq>(cell: &Memo<K>, key: K, make: impl FnOnce() -> Arc<Layer>) -> Arc<Layer> {
    let mut slot = cell.borrow_mut();
    if let Some((k, layer)) = slot.as_ref()
        && *k == key
    {
        return layer.clone();
    }
    let layer = make();
    *slot = Some((key, layer.clone()));
    layer
}

/// What the selection layers were made from.
#[derive(Clone, PartialEq)]
struct SelectionKey {
    mode: Mode,
    faces: Vec<u32>,
    edges: Vec<(u32, u32)>,
    vertices: Vec<u32>,
    colours: [Color32; 3],
}

/// The layers kept with one mesh version's `UvData`.
#[derive(Default)]
pub(super) struct GpuLayers {
    distortion: Memo<()>,
    overlap: Memo<()>,
    flipped: Memo<()>,
    wire: Memo<Color32>,
    seams: Memo<()>,
    points: Memo<Color32>,
    selection: Memo<SelectionKey>,
}

/// Every layer a UV view shows this frame, bottom first.
pub(super) fn layers(
    data: &UvData,
    mesh: &operandi_core::Mesh,
    uv: &UvView,
    sel: &operandi_core::Selection,
) -> Vec<Arc<Layer>> {
    use theme::viewport as palette;
    let g = &data.gpu;
    let polygons = &data.geometry.polygons;
    let tinted = |flags: &mut dyn Iterator<Item = Option<Color32>>| {
        let mut f = Fills::default();
        for ((_, _, q), c) in polygons.iter().zip(flags) {
            if let Some(c) = c {
                f.polygon(q, c);
            }
        }
        f.finish()
    };
    let mut out = Vec::new();
    if uv.show_distortion {
        out.push(memo(&g.distortion, (), || {
            tinted(&mut data.distortion(mesh).iter().map(|&c| Some(c)))
        }));
    }
    let selection = selection_layers(data, sel);
    if sel.mode == Mode::Polygon {
        out.push(selection.clone());
    }
    if uv.show_overlap {
        out.push(memo(&g.overlap, (), || {
            tinted(&mut data.overlap().iter().map(|&o| o.then_some(OVERLAP)))
        }));
    }
    if uv.show_flipped {
        out.push(memo(&g.flipped, (), || {
            tinted(&mut data.flipped().iter().map(|&o| o.then_some(FLIPPED)))
        }));
    }
    let wire = palette::wireframe();
    out.push(memo(&g.wire, wire, || {
        let mut s = Segments::default();
        for &(a, b) in &data.geometry.wire {
            s.line(a, b, WIRE_WIDTH, wire);
        }
        s.finish()
    }));
    out.push(memo(&g.seams, (), || {
        let mut s = Segments::default();
        for &(a, b) in &data.geometry.seams {
            s.line(a, b, SEAM_WIDTH, SEAM);
        }
        s.finish()
    }));
    match sel.mode {
        Mode::Edge => out.push(selection),
        Mode::Vertex => {
            out.push(memo(&g.points, wire, || points_layer(data, wire)));
            out.push(selection);
        }
        _ => {}
    }
    out.retain(|l| !l.is_empty());
    out
}

/// Every UV point once (a point's corners in several polygons share a
/// spot unless a seam splits it), as the unselected dots.
fn points_layer(data: &UvData, colour: Color32) -> Arc<Layer> {
    let mut corners: Vec<(u32, u64, u64)> = data
        .geometry
        .polygons
        .iter()
        .flat_map(|(_, v, q)| {
            v.iter()
                .zip(q)
                .map(|(&p, w)| (p, w.x.to_bits(), w.y.to_bits()))
        })
        .collect();
    corners.sort_unstable();
    corners.dedup();
    let mut s = Segments::default();
    for (_, x, y) in corners {
        s.dot(
            DVec2::new(f64::from_bits(x), f64::from_bits(y)),
            POINT_RADIUS,
            colour,
        );
    }
    s.finish()
}

/// The selection's layer for the mode: the selected polygons' fill, the
/// selected edges, or the selected points' dots.
fn selection_layers(data: &UvData, sel: &operandi_core::Selection) -> Arc<Layer> {
    use theme::viewport as palette;
    let key = SelectionKey {
        mode: sel.mode,
        faces: if sel.mode == Mode::Polygon {
            sel.faces.to_vec()
        } else {
            Vec::new()
        },
        edges: if sel.mode == Mode::Edge {
            sel.edges.to_vec()
        } else {
            Vec::new()
        },
        vertices: if sel.mode == Mode::Vertex {
            sel.vertices.to_vec()
        } else {
            Vec::new()
        },
        colours: [
            palette::selection_fill(),
            palette::selection(),
            palette::wireframe(),
        ],
    };
    let colours = key.colours;
    memo(&data.gpu.selection, key, || {
        let polygons = &data.geometry.polygons;
        match sel.mode {
            Mode::Polygon => {
                let faces: std::collections::HashSet<u32> = sel.faces.iter().copied().collect();
                let mut f = Fills::default();
                for (p, _, q) in polygons {
                    if faces.contains(p) {
                        f.polygon(q, colours[0]);
                    }
                }
                f.finish()
            }
            Mode::Edge => {
                let edges: std::collections::HashSet<(u32, u32)> = sel
                    .edges
                    .iter()
                    .map(|&(a, b)| (a.min(b), a.max(b)))
                    .collect();
                let mut s = Segments::default();
                for (_, v, q) in polygons {
                    for i in 0..v.len() {
                        let j = (i + 1) % v.len();
                        if edges.contains(&(v[i].min(v[j]), v[i].max(v[j]))) {
                            s.line(q[i], q[j], SELECTED_EDGE_WIDTH, colours[1]);
                        }
                    }
                }
                s.finish()
            }
            Mode::Vertex => {
                let points: std::collections::HashSet<u32> = sel.vertices.iter().copied().collect();
                let mut s = Segments::default();
                for (_, v, q) in polygons {
                    for (p, w) in v.iter().zip(q) {
                        if points.contains(p) {
                            s.dot(*w, SELECTED_POINT_RADIUS, colours[1]);
                        }
                    }
                }
                s.finish()
            }
            Mode::Item => Segments::default().finish(),
        }
    })
}
