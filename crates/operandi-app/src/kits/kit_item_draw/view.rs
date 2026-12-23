//! Drawing and picking kit item drawings in a 3D view.
//!
//! Depth-tested lines, rings and polylines become stroke lists kept on the
//! graphics card (the Show UV Seam path, `WorldDraw::kit_drawings`), built
//! once per drawing, selection colour and placement: orbiting re-uses
//! them, and a drag moves them through a matrix. Depth-tested points are
//! camera-facing crosses of constant size, built each frame like a tool's.
//! Overlay marks and labels are painted on top with the locators.
use super::Drawing;
use crate::viewport::kit_tool::draw::color;
use crate::{Camera, DVec3, Pos2, Rect, egui, gpu_scene::EdgeVertex};
use glam::DMat4;
use operandi_core::fxhash::FxHashMap;
use operandi_core::kits::kit_draw_check;
use operandi_kit_api::interaction::{Depth, DrawPrimitive, Primitive, Space, ThemeRole};
use std::sync::Arc;

/// The width of a drawn line, in points (a tool guide's).
const GUIDE_WIDTH: f32 = 1.5;
/// A point's cross reaches this far from its centre, in points.
const POINT_RADIUS: f32 = 5.;
const LABEL_SIZE: f32 = 12.;
/// A dashed polyline's dash and gap on screen, in points.
const DASH: f32 = 4.;
const GAP: f32 = 3.;
/// A depth-tested dashed polyline is dashed in its own space: its extent
/// holds this many dash-and-gap periods, so the pattern scales with it
/// (provisional: a kit item has no screen size of its own).
const DASH_PERIODS: f64 = 48.;
/// The dash's share of a period.
const DASH_SHARE: f64 = 0.6;

/// The colour of `role` on an item that is selected or not. A selected
/// item's guides take the selection colour, like a locator's.
pub(crate) fn role_color(role: ThemeRole, selected: bool) -> egui::Color32 {
    if selected && role == ThemeRole::Guide {
        crate::theme::viewport::selection()
    } else {
        color(role)
    }
}

/// Where a mark's coordinates are, as a world matrix.
fn placement(draw: &DrawPrimitive, world: DMat4) -> DMat4 {
    match draw.space {
        Space::ItemMetres => world,
        _ => DMat4::IDENTITY,
    }
}

/// `draw`'s straight pieces in world space; a dashed polyline's dashes.
pub(crate) fn world_segments(draw: &DrawPrimitive, world: DMat4) -> Vec<[DVec3; 2]> {
    let matrix = placement(draw, world);
    let pieces = kit_draw_check::segments(&draw.primitive);
    let place = |[a, b]: [[f64; 3]; 2]| {
        [
            matrix.transform_point3(DVec3::from(a)),
            matrix.transform_point3(DVec3::from(b)),
        ]
    };
    if !kit_draw_check::dashed(&draw.primitive) {
        return pieces.into_iter().map(place).collect();
    }
    let (lo, hi) = pieces.iter().flatten().fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(lo, hi), p| (lo.min(DVec3::from(*p)), hi.max(DVec3::from(*p))),
    );
    let period = (hi - lo).length() / DASH_PERIODS;
    if period.is_nan() || period <= 0. {
        return pieces.into_iter().map(place).collect();
    }
    let mut out = Vec::new();
    for [a, b] in pieces {
        let (a, b) = (DVec3::from(a), DVec3::from(b));
        let length = a.distance(b);
        let mut at = 0.;
        while at < length {
            let end = (at + period * DASH_SHARE).min(length);
            let piece = [a.lerp(b, at / length), a.lerp(b, end / length)];
            out.push(piece.map(|p| matrix.transform_point3(p)));
            at += period;
        }
    }
    out
}

struct StrokeEntry {
    drawing: u64,
    selected: bool,
    palette: u64,
    matrix: DMat4,
    strokes: Arc<Vec<EdgeVertex>>,
    generation: u64,
}

/// Each drawn item's depth-tested strokes, as the graphics card keeps them.
#[derive(Default)]
pub(crate) struct StrokeCache(FxHashMap<u64, StrokeEntry>);

impl StrokeCache {
    pub(super) fn retain(&mut self, keep: impl Fn(u64) -> bool) {
        self.0.retain(|id, _| keep(*id));
    }

    /// `item`'s depth-tested strokes, their generation and the matrix to
    /// draw them through (`gpu_scene::delta`): rebuilt when the drawing,
    /// the selection, the colours or (outside a drag) the placement change.
    pub(crate) fn strokes(
        &mut self,
        item: u64,
        drawing: &Drawing,
        world: DMat4,
        selected: bool,
        live: bool,
    ) -> (Arc<Vec<EdgeVertex>>, u64, glam::Mat4) {
        let palette = crate::theme::viewport_generation();
        if let Some(entry) = self.0.get(&item)
            && entry.drawing == drawing.id
            && entry.selected == selected
            && entry.palette == palette
            && let Some(d) = crate::gpu_scene::delta(world, entry.matrix, live)
        {
            return (entry.strokes.clone(), entry.generation, d);
        }
        let mut out = Vec::new();
        for draw in drawing
            .list
            .iter()
            .filter(|draw| draw.depth == Depth::Tested)
        {
            let color = role_color(draw.role, selected);
            for [a, b] in world_segments(draw, world) {
                crate::gpu_scene::stroke_width(&mut out, a, b, GUIDE_WIDTH, color);
            }
        }
        let strokes = Arc::new(out);
        let generation = crate::gpu_scene::fresh_generation();
        self.0.insert(
            item,
            StrokeEntry {
                drawing: drawing.id,
                selected,
                palette,
                matrix: world,
                strokes: strokes.clone(),
                generation,
            },
        );
        (strokes, generation, glam::Mat4::IDENTITY)
    }
}

/// Depth-tested points as two camera-facing strokes each, a fixed size on
/// screen, for this frame's shared overlay.
pub(crate) fn append_tested_points(
    drawing: &Drawing,
    world: DMat4,
    selected: bool,
    camera: &Camera,
    rect: Rect,
    edges: &mut Vec<EdgeVertex>,
) {
    let (_, right, up, _) = camera.basis();
    for draw in drawing
        .list
        .iter()
        .filter(|draw| draw.depth == Depth::Tested)
    {
        let Primitive::Point { position } = draw.primitive else {
            continue;
        };
        let point = placement(draw, world).transform_point3(DVec3::from(position));
        let Some(scale) = camera.metres_per_pixel(point, rect) else {
            continue;
        };
        let color = role_color(draw.role, selected);
        for axis in [right, up] {
            let delta = axis * scale * f64::from(POINT_RADIUS);
            crate::gpu_scene::stroke_width(edges, point - delta, point + delta, GUIDE_WIDTH, color);
        }
    }
}

/// Paint `drawing`'s overlay marks and labels; with `tested` also its
/// depth-tested ones (a view without the graphics-card path).
pub(crate) fn paint(
    drawing: &Drawing,
    world: DMat4,
    selected: bool,
    camera: &Camera,
    rect: Rect,
    painter: &egui::Painter,
    tested: bool,
) {
    for draw in &drawing.list {
        if draw.depth == Depth::Tested && !tested {
            continue;
        }
        let color = role_color(draw.role, selected);
        let stroke = egui::Stroke::new(GUIDE_WIDTH, color);
        let at = |p: [f64; 3]| {
            camera.project(
                placement(draw, world).transform_point3(DVec3::from(p)),
                rect,
            )
        };
        match &draw.primitive {
            Primitive::Point { position } => {
                if let Some((point, _)) = at(*position) {
                    painter.circle_filled(point, POINT_RADIUS, color);
                }
            }
            Primitive::Label { position, text } => {
                if let Some((point, _)) = at(*position) {
                    painter.text(
                        point,
                        egui::Align2::LEFT_BOTTOM,
                        text,
                        egui::FontId::proportional(LABEL_SIZE),
                        color,
                    );
                }
            }
            primitive => {
                let dashed = kit_draw_check::dashed(primitive);
                let screen = draw.depth == Depth::Overlay && dashed;
                // Overlay dashes are dashed on screen; tested ones in item space.
                let segments = if screen {
                    let m = placement(draw, world);
                    kit_draw_check::segments(primitive)
                        .into_iter()
                        .map(|[a, b]| {
                            [
                                m.transform_point3(DVec3::from(a)),
                                m.transform_point3(DVec3::from(b)),
                            ]
                        })
                        .collect()
                } else {
                    world_segments(draw, world)
                };
                for [a, b] in segments {
                    if let Some((a, b)) = camera.project_segment(a, b, rect) {
                        if screen {
                            painter.extend(egui::Shape::dashed_line(&[a, b], stroke, DASH, GAP));
                        } else {
                            painter.line_segment([a, b], stroke);
                        }
                    }
                }
            }
        }
    }
}

/// How far `p` is from `drawing`'s nearest line, ring, polyline or point
/// on screen, in points (labels don't pick).
pub(crate) fn distance(
    drawing: &Drawing,
    world: DMat4,
    camera: &Camera,
    rect: Rect,
    p: Pos2,
) -> Option<f32> {
    let mut nearest: Option<f32> = None;
    let mut near = |d: f32| nearest = Some(nearest.map_or(d, |n| n.min(d)));
    for draw in &drawing.list {
        match &draw.primitive {
            Primitive::Label { .. } => {}
            Primitive::Point { position } => {
                let point = placement(draw, world).transform_point3(DVec3::from(*position));
                if let Some((q, _)) = camera.project(point, rect) {
                    near(q.distance(p));
                }
            }
            _ => {
                for [a, b] in world_segments(draw, world) {
                    if let Some((a, b)) = camera.project_segment(a, b, rect) {
                        near(crate::input::segment_distance(p, a, b));
                    }
                }
            }
        }
    }
    nearest
}

impl crate::viewport::KitItemDrawings for super::ItemDraws {
    fn add_to_world(
        &mut self,
        draw: &mut crate::gpu::WorldDraw,
        item: crate::viewport::KitItemView<'_>,
    ) {
        let Some(drawing) = self.drawing(item.id).cloned() else {
            return;
        };
        let (strokes, generation, placement) =
            self.strokes
                .strokes(item.id, &drawing, item.world, item.selected, item.live);
        if !strokes.is_empty() {
            draw.kit_drawings
                .push((item.id, generation, strokes, placement));
        }
        append_tested_points(
            &drawing,
            item.world,
            item.selected,
            item.camera,
            item.rect,
            &mut draw.overlay.edges,
        );
    }
}
