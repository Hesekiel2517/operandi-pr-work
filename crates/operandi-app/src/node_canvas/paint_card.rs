//! The card look (`PaintStyle::card`; NG-90, Sylvain 2026-12-21, "mockup
//! style"), drawn as `docs/design/node-graph/mockup/mesh-stack-mockup.html`
//! draws its nodes and frames. Every size below is the mockup's CSS, in
//! page units unless it says points; the colours come from the level
//! (`BoxLook`) and the style (`CardLook`).
//!
//! - A node is a card: a soft drop shadow, a body, a header band with the
//!   family stripe down its left end (`BoxLook::strip`), the icon and the
//!   title left-aligned after it. A compact node is all header.
//! - A frame has a dashed border, no title band: its title sits in a chip
//!   at the top-left, as wide as what it holds.
//! - A box may carry a round count badge on its top-right corner.
use super::model::{Badge, CanvasBox, Display};
use super::style::{CardLook, PaintStyle};
use super::view::Transform;
use eframe::egui::epaint::{CornerRadius, Mesh, Shadow};
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    Color32, FontId, Galley, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2,
};
use std::sync::Arc;

/// The family stripe's width (mockup `.node.step .hd`, a 4 px gradient
/// stop).
const STRIPE_W: f32 = 4.;
/// The header's padding and the gap between its parts (mockup `.hd`:
/// `padding: 0 8px; gap: 6px`).
const TITLE_PAD: f32 = 8.;
const TITLE_GAP: f32 = 6.;
/// An icon's side (mockup `.hd .ico`).
const ICON: f32 = 16.;
/// The drop shadow (mockup `.node`: `0 2px 6px`), in points at 100%.
const SHADOW_Y: f32 = 2.;
const SHADOW_BLUR: f32 = 6.;
/// The border, and the ring a selected box adds outside it (mockup
/// `.node.sel`: `0 0 0 1px`), in points.
const OUTLINE: f32 = 1.;
const RING: f32 = 1.;
/// A padlock's room at the header's right end, in points beside the
/// zoomed padding (paint.rs draws it 8 points wide).
const LOCK_ROOM: f32 = 12.;
/// A frame's corner (mockup `.frame`: `border-radius: 8px`).
const FRAME_CORNER: f32 = 8.;
/// The dashed border's dash and gap: a 1 px CSS dashed border.
const DASH: f32 = 4.;
const DASH_GAP: f32 = 3.;
/// Straight pieces per rounded corner of the dashed border.
const ARC_STEPS: usize = 4;
/// The accent's strength in the tint over a frame being edited in place
/// (mockup `.frame.on`: `rgba(242,163,58,.04)`, in the selection's
/// colour, as its border).
const EDITING_TINT: f32 = 0.04;
/// How strong the accent border of a frame being edited is (the brief's
/// "lower strength" for mockup `.frame.on`, so it doesn't read as
/// selected).
const EDITING_STRENGTH: f32 = 0.6;
/// The title chip (mockup `.frame .ft`): inset from the frame's corner,
/// height, padding, gap, corner and text size.
const CHIP_INSET: [f32; 2] = [8., 3.];
const CHIP_H: f32 = 20.;
const CHIP_PAD: f32 = 8.;
const CHIP_GAP: f32 = 6.;
const CHIP_CORNER: f32 = 6.;
const CHIP_TEXT: f32 = 12.;
/// About how wide the lead mark (▾) is at the chip's text size: the
/// level hit-tests it without fonts (`chip_lead_rect`).
const LEAD_W: f32 = 9.;
/// The count badge (mockup `.node .ord`): height, padding, text size,
/// and how far it pokes out past the box's right and top edges.
const BADGE_H: f32 = 18.;
const BADGE_PAD: f32 = 4.;
const BADGE_TEXT: f32 = 10.;
const BADGE_OUT: [f32; 2] = [7., 9.];
/// The badge's number (mockup `.ord`: `color: #1b1c1f`).
const BADGE_INK: Color32 = Color32::from_rgb(0x1b, 0x1c, 0x1f);
/// The canvas has no bold face (it uses only egui), so the badge's
/// number is drawn twice this many points apart, as the mockup's bold.
const BOLD_SHIFT: f32 = 0.5;
/// The dot grid (mockup `.canvas`: one dot every 20 px); when the zoom
/// brings the dots closer than `GRID_MIN` points, every other one goes.
const GRID_STEP: f32 = 20.;
const GRID_MIN: f32 = 14.;
/// A grid dot's side, in points (the mockup's 1 px radial dot).
const GRID_DOT: f32 = 2.;

/// The page's dot grid, panning and zooming with the page.
pub(super) fn paint_grid(painter: &Painter, t: Transform, colour: Color32) {
    let clip = painter.clip_rect();
    let mut step = GRID_STEP * t.zoom;
    if !step.is_finite() || step <= 0. {
        return;
    }
    while step < GRID_MIN {
        step *= 2.;
    }
    let origin = t.to_screen(Pos2::ZERO);
    let first = |o: f32, low: f32| o + ((low - o) / step).ceil() * step;
    let dot = vec2(GRID_DOT, GRID_DOT);
    // One mesh for every dot: a frame may hold thousands of them.
    let mut mesh = Mesh::default();
    let mut y = first(origin.y, clip.top());
    while y <= clip.bottom() {
        let mut x = first(origin.x, clip.left());
        while x <= clip.right() {
            mesh.add_colored_rect(Rect::from_center_size(pos2(x, y), dot), colour);
            x += step;
        }
        y += step;
    }
    painter.add(Shape::mesh(mesh));
}

/// The header band of box `b` drawn at `r`: all of a compact box.
pub(crate) fn header_rect(b: &CanvasBox, r: Rect, zoom: f32) -> Rect {
    if b.display == Display::Compact {
        r
    } else {
        Rect::from_min_size(r.min, vec2(r.width(), (b.header_h * zoom).min(r.height())))
    }
}

/// A node card: shadow, body, header band with its stripe, border and
/// title. The caller adds the marks and the ports.
pub(super) fn paint_node(
    painter: &Painter,
    zoom: f32,
    p: &PaintStyle,
    card: &CardLook,
    b: &CanvasBox,
    r: Rect,
) {
    let corner = CornerRadius::from(p.corner * zoom);
    // A raised box already has its own deeper shadow (NG-76a).
    if !b.raised {
        let shadow = Shadow {
            offset: [0, (SHADOW_Y * zoom).round().clamp(0., 127.) as i8],
            blur: (SHADOW_BLUR * zoom).round().clamp(0., 255.) as u8,
            spread: 0,
            color: card.shadow,
        };
        painter.add(shadow.as_shape(r, corner));
    }
    painter.rect_filled(r, corner, b.look.fill);
    let header = header_rect(b, r, zoom);
    let round = if b.display == Display::Compact {
        corner
    } else {
        CornerRadius {
            sw: 0,
            se: 0,
            ..corner
        }
    };
    if let Some(band) = b.look.header {
        painter.rect_filled(header, round, band);
    }
    if let Some(strip) = b.look.strip {
        // The header's own shape cut to its left end, so the stripe
        // follows the rounded corners.
        let stripe =
            Rect::from_min_size(header.min, vec2((STRIPE_W * zoom).max(1.), header.height()));
        painter
            .with_clip_rect(stripe.intersect(painter.clip_rect()))
            .rect_filled(header, round, strip);
    }
    let border = if b.selected { p.accent } else { b.look.outline };
    painter.rect_stroke(r, corner, Stroke::new(OUTLINE, border), StrokeKind::Inside);
    if b.selected {
        painter.rect_stroke(r, corner, Stroke::new(RING, p.accent), StrokeKind::Outside);
    }
    paint_title(painter, zoom, p, b, header);
}

/// What the title leaves free at the header's right end, on screen: the
/// level's own room, the go-in mark's square and the padlock.
pub(crate) fn end_room(b: &CanvasBox, zoom: f32) -> f32 {
    let mut room = b.look.end_room * zoom;
    if b.opens {
        // `geometry::go_in_mark` sits in the header's last square.
        room += b.header_h * zoom;
    }
    if b.look.locked {
        room += LOCK_ROOM;
    }
    room
}

/// How wide a card must be, in page units, for its icon, a title
/// `title_w` page units wide and `end_room` side by side.
pub(crate) fn card_width(b: &CanvasBox, title_w: f32) -> f32 {
    let icon = if b.icon.is_some() {
        ICON + TITLE_GAP
    } else {
        0.
    };
    TITLE_PAD + icon + title_w + TITLE_PAD + end_room(b, 1.)
}

/// Where the title of box `b` starts and ends on its header, on screen:
/// after the padding and the icon, before the padding and `end_room`.
pub(crate) fn title_span(b: &CanvasBox, header: Rect, zoom: f32) -> (f32, f32) {
    let mut x = header.left() + TITLE_PAD * zoom;
    if b.icon.is_some() {
        x += (ICON + TITLE_GAP) * zoom;
    }
    let end = header.right() - TITLE_PAD * zoom - end_room(b, zoom);
    (x, end)
}

/// The icon and the title, left-aligned on the header's middle; the
/// title is cut with "…" where its room ends (mockup `.hd .nm`).
fn paint_title(painter: &Painter, zoom: f32, p: &PaintStyle, b: &CanvasBox, header: Rect) {
    let Some(size) = p.title.at(zoom) else {
        return;
    };
    let mid = header.center().y;
    if let Some(icon) = b.icon {
        let side = ICON * zoom;
        let at = pos2(header.left() + TITLE_PAD * zoom, mid - side / 2.);
        let uv = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
        painter.image(
            icon.texture,
            Rect::from_min_size(at, vec2(side, side)),
            uv,
            icon.tint,
        );
    }
    let (x, end) = title_span(b, header, zoom);
    let galley = cut_text(painter, &b.title, size, b.look.text, end - x);
    painter.galley(pos2(x, mid - galley.size().y / 2.), galley, b.look.text);
}

/// `text` on one line, cut with "…" to `width` points.
fn cut_text(painter: &Painter, text: &str, size: f32, colour: Color32, width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), FontId::proportional(size), colour);
    job.wrap = TextWrapping::truncate_at_width(width.max(1.));
    painter.layout_job(job)
}

/// A frame: its faint fill, the banks, a dashed border (solid in the
/// accent when selected) and the title chip.
pub(super) fn paint_frame(
    painter: &Painter,
    geo: &super::geometry::ScreenGeometry,
    p: &PaintStyle,
    card: &CardLook,
    b: &CanvasBox,
    r: Rect,
) {
    let zoom = geo.transform().zoom;
    let corner = CornerRadius::from(FRAME_CORNER * zoom);
    painter.rect_filled(r, corner, b.look.fill);
    let editing = b.look.editing;
    if editing {
        painter.rect_filled(r, corner, p.accent.gamma_multiply(EDITING_TINT));
    }
    super::paint_banks::paint_banks_in(
        painter,
        geo,
        b,
        r,
        corner,
        card.bank_fill,
        Some(card.bank_line),
    );
    if b.selected {
        painter.rect_stroke(
            r,
            corner,
            Stroke::new(OUTLINE, p.accent),
            StrokeKind::Inside,
        );
        painter.rect_stroke(r, corner, Stroke::new(RING, p.accent), StrokeKind::Outside);
    } else {
        let colour = if editing {
            p.accent.gamma_multiply(EDITING_STRENGTH)
        } else {
            b.look.outline
        };
        painter.extend(Shape::dashed_line(
            &round_rect_points(r.shrink(OUTLINE / 2.), FRAME_CORNER * zoom),
            Stroke::new(OUTLINE, colour),
            (DASH * zoom).max(1.),
            (DASH_GAP * zoom).max(1.),
        ));
    }
    paint_chip(painter, zoom, p, card, b, r);
}

/// The outline of `r` with corners of `radius`, closed, clockwise from
/// the top edge's right end.
fn round_rect_points(r: Rect, radius: f32) -> Vec<Pos2> {
    let rad = radius.min(r.width() / 2.).min(r.height() / 2.).max(0.);
    let corners = [
        (pos2(r.right() - rad, r.top() + rad), -90_f32),
        (pos2(r.right() - rad, r.bottom() - rad), 0.),
        (pos2(r.left() + rad, r.bottom() - rad), 90.),
        (pos2(r.left() + rad, r.top() + rad), 180.),
    ];
    let mut points = vec![];
    for (centre, start) in corners {
        for k in 0..=ARC_STEPS {
            let a = (start + 90. * k as f32 / ARC_STEPS as f32).to_radians();
            points.push(centre + vec2(a.cos(), a.sin()) * rad);
        }
    }
    if let Some(first) = points.first().copied() {
        points.push(first);
    }
    points
}

/// The title chip's top-left corner, for a frame drawn at `r`.
fn chip_origin(r: Rect, zoom: f32) -> Pos2 {
    r.min + vec2(CHIP_INSET[0], CHIP_INSET[1]) * zoom
}

/// Where a frame's lead mark (`BoxLook::lead`) sits in its title chip,
/// on screen, with a little room round it: the level's hit area for it.
pub(crate) fn chip_lead_rect(r: Rect, zoom: f32) -> Rect {
    Rect::from_min_size(
        chip_origin(r, zoom),
        vec2((CHIP_PAD + LEAD_W + CHIP_GAP / 2.) * zoom, CHIP_H * zoom),
    )
}

/// The chip's width for content `inner` points wide, kept inside the
/// frame (mockup `.ft`: `width: max-content; max-width: 100% - 16px`).
pub(crate) fn chip_width(frame_w: f32, inner: f32, zoom: f32) -> f32 {
    let most = (frame_w - 2. * CHIP_INSET[0] * zoom).max(0.);
    (inner + 2. * CHIP_PAD * zoom).min(most)
}

/// The chip: the lead mark in the card's mark colour, the icon, the
/// title.
fn paint_chip(
    painter: &Painter,
    zoom: f32,
    p: &PaintStyle,
    card: &CardLook,
    b: &CanvasBox,
    r: Rect,
) {
    if p.title.at(zoom).is_none() || (b.title.is_empty() && b.look.lead.is_none()) {
        return;
    }
    let size = CHIP_TEXT * zoom;
    let gap = CHIP_GAP * zoom;
    let lead = b
        .look
        .lead
        .map(|c| painter.layout_no_wrap(c.to_string(), FontId::proportional(size), card.mark));
    let icon = b.icon.map(|_| ICON * zoom);
    let before = lead.as_ref().map_or(0., |g| g.size().x + gap) + icon.map_or(0., |s| s + gap);
    let most = chip_width(r.width(), f32::INFINITY, zoom) - 2. * CHIP_PAD * zoom;
    let title = cut_text(painter, &b.title, size, b.look.text, most - before);
    let inner = before
        + if b.title.is_empty() {
            0.
        } else {
            title.size().x
        };
    let o = chip_origin(r, zoom);
    let chip = Rect::from_min_size(o, vec2(chip_width(r.width(), inner, zoom), CHIP_H * zoom));
    painter.rect_filled(chip, CHIP_CORNER * zoom, card.chip);
    let painter = painter.with_clip_rect(chip.intersect(painter.clip_rect()));
    let mid = chip.center().y;
    let mut x = chip.left() + CHIP_PAD * zoom;
    if let Some(g) = lead {
        let w = g.size().x;
        painter.galley(pos2(x, mid - g.size().y / 2.), g, card.mark);
        x += w + gap;
    }
    if let (Some(side), Some(i)) = (icon, b.icon) {
        let uv = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
        let at = Rect::from_min_size(pos2(x, mid - side / 2.), vec2(side, side));
        painter.image(i.texture, at, uv, i.tint);
        x += side + gap;
    }
    painter.galley(pos2(x, mid - title.size().y / 2.), title, b.look.text);
}

/// Badge `badge`'s pill for a box drawn at `r`, `text_w` points of text
/// wide: poking out past the box's top-right corner.
pub(crate) fn badge_rect(r: Rect, zoom: f32, text_w: f32) -> Rect {
    let h = BADGE_H * zoom;
    let w = (text_w + 2. * BADGE_PAD * zoom).max(h);
    Rect::from_min_size(
        pos2(
            r.right() + BADGE_OUT[0] * zoom - w,
            r.top() - BADGE_OUT[1] * zoom,
        ),
        vec2(w, h),
    )
}

/// The count badge (mockup `.node .ord`): a pill in the card's mark
/// colour with the number in dark bold.
pub(super) fn paint_badge(painter: &Painter, zoom: f32, fill: Color32, r: Rect, badge: Badge) {
    let galley = painter.layout_no_wrap(
        badge.text(),
        FontId::proportional(BADGE_TEXT * zoom),
        BADGE_INK,
    );
    let pill = badge_rect(r, zoom, galley.size().x);
    painter.rect_filled(pill, pill.height() / 2., fill);
    let at = pill.center() - galley.size() / 2.;
    painter.galley(at, galley.clone(), BADGE_INK);
    painter.galley(at + vec2(BOLD_SHIFT, 0.), galley, BADGE_INK);
}
