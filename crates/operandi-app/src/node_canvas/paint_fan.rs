//! What the canvas draws over its boxes: the port fan's hollow dots and
//! their label pills (NG-78, NG-94), and the drop shadow under a raised
//! box (NG-76a).
use super::geometry::ScreenGeometry;
use super::style::PaintStyle;
use eframe::egui::epaint::{CornerRadius, Shadow};
use eframe::egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, vec2};

/// The pill around a fan label: padding either side of the text and its
/// border width, in points (NG-94).
const PILL_PAD_X: f32 = 5.;
const PILL_PAD_Y: f32 = 1.5;
const PILL_BORDER: f32 = 1.;
/// Space between a fan dot and its pill, in points.
const PILL_GAP: f32 = 5.;
/// The fan's label size, in points: readable at any zoom (NG-78).
const FAN_TEXT: f32 = 11.;
/// The raised box's shadow: its offset, blur and how dark it is
/// (NG-76a, "a deep drop shadow").
const SHADOW_OFFSET: [i8; 2] = [0, 6];
const SHADOW_BLUR: u8 = 18;
const SHADOW_SPREAD: u8 = 2;
const SHADOW_ALPHA: u8 = 170;

/// Every port fan that's up: a hollow dot in its type's shape and colour
/// per port, with the port's name in a pill beside it, away from the box.
pub(crate) fn paint_fans(painter: &Painter, geo: &ScreenGeometry, p: &PaintStyle) {
    let zoom = geo.transform().zoom;
    let radius = (p.port_radius * zoom).max(p.port_min);
    for dot in geo.dots().iter().filter(|d| d.fan) {
        let model = geo.model();
        let Some(port) = model
            .index_of(&dot.port.node)
            .and_then(|i| model.boxes[i].port(&dot.port.port, dot.port.side))
        else {
            continue;
        };
        super::paint::paint_dot(painter, dot.pos, radius, port.shape, port.colour, false);
        let label = port.label.as_deref().unwrap_or(&port.name);
        let away = dot.edge.out();
        let anchor = dot.pos + away * (radius + PILL_GAP);
        let align = match (away.x, away.y) {
            (x, _) if x < 0. => Align2::RIGHT_CENTER,
            (x, _) if x > 0. => Align2::LEFT_CENTER,
            (_, y) if y < 0. => Align2::CENTER_BOTTOM,
            _ => Align2::CENTER_TOP,
        };
        paint_pill(painter, p, anchor, align, label);
    }
}

/// A label in a rounded pill with a thin border (NG-94), anchored by
/// `align` at `at`.
pub(crate) fn paint_pill(painter: &Painter, p: &PaintStyle, at: Pos2, align: Align2, text: &str) {
    let galley = painter.layout_no_wrap(
        text.to_owned(),
        FontId::proportional(FAN_TEXT),
        Color32::PLACEHOLDER,
    );
    let size = galley.size() + vec2(PILL_PAD_X, PILL_PAD_Y) * 2.;
    let pill = align.anchor_size(at, size);
    let round = CornerRadius::from(size.y / 2.);
    painter.rect(
        pill,
        round,
        p.pill_fill,
        Stroke::new(PILL_BORDER, p.pill_border),
        StrokeKind::Inside,
    );
    let text_colour = p.label_colour.unwrap_or(p.pill_border.gamma_multiply(2.));
    painter.galley(pill.min + vec2(PILL_PAD_X, PILL_PAD_Y), galley, text_colour);
}

/// The deep drop shadow under a raised box (NG-76a).
pub(crate) fn paint_shadow(painter: &Painter, r: Rect, corner: CornerRadius) {
    let shadow = Shadow {
        offset: SHADOW_OFFSET,
        blur: SHADOW_BLUR,
        spread: SHADOW_SPREAD,
        color: Color32::from_black_alpha(SHADOW_ALPHA),
    };
    painter.add(shadow.as_shape(r, corner));
}
