//! The reach bands of a Mesh Stack level's tool pipe steps (NG-285; node
//! graph plan 4.3, #1405): a thin band under the chain from Symmetry or
//! Set Work Plane up to the next step of its kind, with a dot under each
//! step that uses what it sets. The band is drawn when its step's box is,
//! so the later boxes sit on top of it.

use super::stack_canvas::{BOX_W, box_height};
use crate::node_canvas::canvas::BoxFrame;
use eframe::egui::{Align2, Color32, FontId, Pos2, Rect, Stroke, Vec2};
use operandi_core::stack_level::{StackBand, StackGraph};

/// A band's height, and the gap above each band, in page units.
const BAND_H: f32 = 10.;
const BAND_GAP: f32 = 6.;
/// One row per kind, so Symmetry and Work Plane never overlap.
const KINDS: [&str; 2] = ["symmetry", "workPlane"];
/// Room the bands take under the chain, in page units.
pub(crate) const BANDS_ROOM: f32 = (BAND_H + BAND_GAP) * KINDS.len() as f32 + BAND_GAP;
/// A reached step's dot radius and the label's size, in page units.
const DOT_R: f32 = 3.;
const LABEL_SIZE: f32 = 9.;
/// How strongly the band is filled, and its outline's width in points.
const FILL: f32 = 0.35;
const OUTLINE: f32 = 1.;

/// The lowest edge of the chain's boxes, in page units.
pub(crate) fn chain_bottom(g: &StackGraph) -> f32 {
    g.nodes
        .iter()
        .filter(|n| matches!(n.role, "base" | "step" | "result"))
        .map(box_height)
        .fold(0., f32::max)
}

fn label(kind: &str) -> &'static str {
    if kind == "symmetry" {
        "Symmetry"
    } else {
        "Work Plane"
    }
}

fn colour(kind: &str) -> Color32 {
    if kind == "symmetry" {
        Color32::from_rgb(110, 170, 230)
    } else {
        crate::theme::orange()
    }
}

/// The band's page rectangle: from the middle of its step to the middle
/// of the step that ends it.
fn band_rect(g: &StackGraph, at: &[Pos2], b: &StackBand) -> Option<Rect> {
    let x = |key: &str| {
        let i = g.nodes.iter().position(|n| n.key == key)?;
        Some(at[i].x + BOX_W * 0.5)
    };
    let row = KINDS.iter().position(|k| *k == b.kind)? as f32;
    let top = chain_bottom(g) + BAND_GAP + row * (BAND_H + BAND_GAP);
    Some(Rect::from_min_max(
        Pos2::new(x(&b.from)?, top),
        Pos2::new(x(&b.until)?, top + BAND_H),
    ))
}

/// Draws the bands that start at the box just drawn.
pub(crate) fn paint_bands(frame: &BoxFrame, g: &StackGraph, at: &[Pos2]) {
    let key = &frame.canvas_box.id.0;
    let t = frame.transform;
    let painter = frame.painter.with_clip_rect(frame.panel);
    for b in g.bands.iter().filter(|b| &b.from == key) {
        let Some(page) = band_rect(g, at, b) else {
            continue;
        };
        let rect = t.rect_to_screen(page);
        let c = colour(b.kind);
        let round = rect.height() * 0.5;
        painter.rect_filled(rect, round, c.gamma_multiply(FILL));
        painter.rect_stroke(
            rect,
            round,
            Stroke::new(OUTLINE, c),
            eframe::egui::StrokeKind::Inside,
        );
        for step in &b.reaches {
            let Some(i) = g.nodes.iter().position(|n| &n.key == step) else {
                continue;
            };
            let centre = t.to_screen(Pos2::new(at[i].x + BOX_W * 0.5, page.center().y));
            painter.circle_filled(centre, DOT_R * t.zoom, c);
        }
        painter.text(
            rect.left_center() + Vec2::new(rect.height(), 0.),
            Align2::LEFT_CENTER,
            label(b.kind),
            FontId::proportional((LABEL_SIZE * t.zoom).max(1.)),
            frame.canvas_box.look.text,
        );
    }
}
