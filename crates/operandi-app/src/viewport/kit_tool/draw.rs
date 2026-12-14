//! Validate and draw one owned API 4 overlay list in the viewport.
use crate::{Camera, DVec3, Pos2, Rect, egui, gpu_scene, theme::viewport as palette};
use operandi_kit_api::{
    identity::HandleId,
    interaction::{Depth, DrawPrimitive, Primitive, Space, ThemeRole},
};
use std::collections::HashSet;

/// Initial host limits bound expansion and text layout in one paint pass.
const MAX_PRIMITIVES: usize = 128;
const MAX_LABEL_BYTES: usize = 256;
const MAX_COORDINATE: f64 = 1e12;
const RING_SEGMENTS: usize = 32;
const HANDLE_RADIUS: f32 = 5.;
const GUIDE_WIDTH: f32 = 1.5;
const LABEL_SIZE: f32 = 12.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DrawError {
    Limit,
    InvalidPrimitive,
    UndeclaredHandle,
    UnsupportedDepth,
}

#[derive(Default, Debug)]
pub(crate) struct KitDraw(Vec<DrawPrimitive>);

impl KitDraw {
    pub(crate) fn validate(
        list: Vec<DrawPrimitive>,
        declared: &[HandleId],
    ) -> Result<Self, DrawError> {
        if list.len() > MAX_PRIMITIVES {
            return Err(DrawError::Limit);
        }
        let mut seen = HashSet::new();
        for draw in &list {
            if let Some(id) = draw.handle
                && (!declared.contains(&id) || !seen.insert(id))
            {
                return Err(DrawError::UndeclaredHandle);
            }
            if draw.depth == Depth::Tested
                && (draw.space == Space::LogicalPoints
                    || matches!(draw.primitive, Primitive::Label { .. }))
            {
                return Err(DrawError::UnsupportedDepth);
            }
            validate_primitive(draw)?;
        }
        Ok(Self(list))
    }

    pub(crate) fn paint(&self, camera: &Camera, rect: Rect, painter: &egui::Painter) {
        let painter = painter.with_clip_rect(rect);
        for draw in self.0.iter().filter(|draw| draw.depth == Depth::Overlay) {
            let color = color(draw.role);
            let stroke = egui::Stroke::new(GUIDE_WIDTH, color);
            match &draw.primitive {
                Primitive::Point { position } => {
                    if let Some((point, _)) = project(draw.space, *position, camera, rect) {
                        painter.circle_filled(point, HANDLE_RADIUS, color);
                    }
                }
                Primitive::Label { position, text } => {
                    if let Some((point, _)) = project(draw.space, *position, camera, rect) {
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
                    for segment in segments(primitive) {
                        if let Some((a, b)) = project_segment(draw.space, segment, camera, rect) {
                            painter.line_segment([a, b], stroke);
                        }
                    }
                }
            }
        }
    }

    /// Add depth-tested marks to the existing GPU overlay pass. A point
    /// uses two camera-facing strokes of constant logical size.
    pub(crate) fn append_tested(
        &self,
        camera: &Camera,
        rect: Rect,
        edges: &mut Vec<gpu_scene::EdgeVertex>,
    ) {
        let (_, right, up, _) = camera.basis();
        for draw in self.0.iter().filter(|draw| draw.depth == Depth::Tested) {
            let color = color(draw.role);
            if let Primitive::Point { position } = draw.primitive {
                let point = DVec3::from(position);
                // The logical size stays fixed when orbiting or resizing.
                if let Some(scale) = camera.metres_per_pixel(point, rect) {
                    let half_width = scale * f64::from(HANDLE_RADIUS);
                    for axis in [right, up] {
                        let delta = axis * half_width;
                        gpu_scene::stroke_width(
                            edges,
                            point - delta,
                            point + delta,
                            GUIDE_WIDTH,
                            color,
                        );
                    }
                }
            } else {
                for [a, b] in segments(&draw.primitive) {
                    gpu_scene::stroke_width(edges, a.into(), b.into(), GUIDE_WIDTH, color);
                }
            }
        }
    }

    /// Use the same projected shapes for pointer capture. The host supplies
    /// the depth test for pickable world guides, evaluated only on press.
    pub(crate) fn handle_at(
        &self,
        camera: &Camera,
        rect: Rect,
        point: Pos2,
        visible: impl Fn(Pos2, f64) -> bool,
    ) -> Option<HandleId> {
        if !rect.contains(point) {
            return None;
        }
        self.0
            .iter()
            .filter_map(|draw| {
                let id = draw.handle?;
                let (distance, depth, closest) = proximity(draw, camera, rect, point)?;
                (distance <= HANDLE_RADIUS
                    && (draw.depth == Depth::Overlay || visible(closest, depth)))
                .then_some((draw.depth == Depth::Tested, depth, distance, id))
            })
            .min_by(|a, b| {
                a.0.cmp(&b.0)
                    .then(a.1.total_cmp(&b.1))
                    .then(a.2.total_cmp(&b.2))
                    .then(a.3.cmp(&b.3))
            })
            .map(|(_, _, _, id)| id)
    }
}

fn validate_primitive(draw: &DrawPrimitive) -> Result<(), DrawError> {
    let position = |p: &[f64; 3]| {
        p.iter().all(|v| v.abs() <= MAX_COORDINATE)
            && (draw.space == Space::WorldMetres || p[2] == 0.)
    };
    let valid = match &draw.primitive {
        Primitive::Line { start, end } => position(start) && position(end),
        Primitive::Ring {
            center,
            normal,
            radius,
        } => {
            position(center)
                && normal.iter().all(|v| v.abs() <= MAX_COORDINATE)
                && DVec3::from(*normal).try_normalize().is_some()
                && *radius > 0.
                && *radius <= MAX_COORDINATE
                && (draw.space == Space::WorldMetres || (normal[0] == 0. && normal[1] == 0.))
        }
        Primitive::Point { position: p } => position(p),
        Primitive::Label { position: p, text } => {
            if text.len() > MAX_LABEL_BYTES {
                return Err(DrawError::Limit);
            }
            position(p) && !text.chars().any(char::is_control) && draw.handle.is_none()
        }
    };
    valid.then_some(()).ok_or(DrawError::InvalidPrimitive)
}

fn color(role: ThemeRole) -> egui::Color32 {
    match role {
        ThemeRole::Guide => palette::shaded_wireframe(),
        ThemeRole::Handle => palette::selection(),
        ThemeRole::Active => palette::rollover(),
        ThemeRole::Text => crate::theme::color(crate::theme::ColorId::Text),
    }
}

fn project(space: Space, p: [f64; 3], camera: &Camera, rect: Rect) -> Option<(Pos2, f64)> {
    match space {
        Space::WorldMetres => camera.project(p.into(), rect),
        Space::LogicalPoints => Some((rect.min + egui::vec2(p[0] as f32, p[1] as f32), 0.)),
    }
}

fn project_segment(
    space: Space,
    [a, b]: [[f64; 3]; 2],
    camera: &Camera,
    rect: Rect,
) -> Option<(Pos2, Pos2)> {
    match space {
        Space::WorldMetres => camera.project_segment(a.into(), b.into(), rect),
        Space::LogicalPoints => Some((
            project(space, a, camera, rect)?.0,
            project(space, b, camera, rect)?.0,
        )),
    }
}

fn segments(primitive: &Primitive) -> impl Iterator<Item = [[f64; 3]; 2]> {
    let count = match primitive {
        Primitive::Ring { .. } => RING_SEGMENTS,
        Primitive::Line { .. } => 1,
        _ => 0,
    };
    (0..count).filter_map(move |index| match *primitive {
        Primitive::Line { start, end } => Some([start, end]),
        Primitive::Ring {
            center,
            normal,
            radius,
        } => {
            let (u, v) = DVec3::from(normal).normalize().any_orthonormal_pair();
            let at = |index| {
                let (sin, cos) =
                    (std::f64::consts::TAU * index as f64 / RING_SEGMENTS as f64).sin_cos();
                (DVec3::from(center) + radius * (u * cos + v * sin)).to_array()
            };
            Some([at(index), at(index + 1)])
        }
        _ => None,
    })
}

fn proximity(
    draw: &DrawPrimitive,
    camera: &Camera,
    rect: Rect,
    point: Pos2,
) -> Option<(f32, f64, Pos2)> {
    if let Primitive::Point { position } = draw.primitive {
        let (mark, depth) = project(draw.space, position, camera, rect)?;
        return Some((mark.distance(point), depth, mark));
    }
    segments(&draw.primitive)
        .filter_map(|[a, b]| {
            let (a, b) = if draw.space == Space::WorldMetres
                && camera.view == crate::camera::View::Perspective
            {
                let (eye, _, _, forward) = camera.basis();
                let (a, b) =
                    crate::camera::clip_to_near(a.into(), b.into(), eye, forward, camera.near())?;
                (a.to_array(), b.to_array())
            } else {
                (a, b)
            };
            let (a_screen, a_depth) = project(draw.space, a, camera, rect)?;
            let (b_screen, b_depth) = project(draw.space, b, camera, rect)?;
            let span = b_screen - a_screen;
            let length = span.length_sq();
            let t = if length > 0. {
                ((point - a_screen).dot(span) / length).clamp(0., 1.)
            } else {
                0.
            };
            let close = a_screen + span * t;
            let depth = match draw.space {
                Space::LogicalPoints => 0.,
                Space::WorldMetres => {
                    let along = crate::picking::span_world_parameter(camera, t, a_depth, b_depth);
                    a_depth + along * (b_depth - a_depth)
                }
            };
            Some((close.distance(point), depth, close))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)))
}
