//! The port banks a frame has on its two sides (NG-127e), and the two
//! columns a level opened in its own tab has at the canvas's edges
//! (NG-126, NG-272, NG-467): how deep they are, the room they need, and the
//! box the canvas draws them as. The columns are a frame with nothing but
//! its banks, held to the panel (`CanvasInput::pinned`), with an `in:` port
//! for each row of the left one and an `out:` port for each of the right.
use crate::node_canvas::model::{Banks, BoxId, BoxLook, CanvasBox, Display, Port};
use crate::node_canvas::schematic_look::frame_look;
use eframe::egui::{Color32, Pos2, Rect, vec2};
use operandi_core::rigging::graph_group_arrange::{
    BANK_GAP, BANK_MIN, BANK_PAD, BANK_ROW, CHAR_W, MARGIN, PORT_STEP,
};

/// The columns' box on the canvas: no node of a level has this key.
pub(crate) const COLUMNS: &str = "columns";
/// A frame's padding round what it holds (NG-212h): along the flow the gap
/// between two columns, across it the safe zone, in page units.
pub(crate) const PAD_ALONG: f32 = 64.;
pub(crate) const PAD_ACROSS: f32 = 24.;
/// The columns sit this far in from the visible canvas's edges, in points.
pub(crate) const BAR_INSET: f32 = 4.;

fn widest(names: &[String]) -> f32 {
    names
        .iter()
        .map(|n| n.chars().count() as f32 * CHAR_W)
        .fold(0., f32::max)
}

/// A bank's depth (NG-127e, as group frames): the widest name with a dot
/// each side, a row in a downward flow, the least depth when empty.
fn bank_depth(names: &[String], vertical: bool) -> f32 {
    match (names.is_empty(), vertical) {
        (true, _) => BANK_MIN,
        (false, false) => widest(names) + 2. * BANK_PAD,
        (false, true) => BANK_ROW,
    }
}

/// The room across the flow a frame's banks need, its busiest one's.
pub(crate) fn bank_room(banks: &Banks, busiest: usize) -> f32 {
    busiest as f32 * banks.step + 2. * MARGIN
}

/// Where content `size` long across the flow starts from the frame's edge:
/// after the padding, or centred when the banks need more `room`.
pub(crate) fn lead_across(size: f32, room: f32) -> f32 {
    ((size + 2. * PAD_ACROSS).max(room) - size) / 2.
}

/// A frame's banks for bank names `names` (upstream, downstream), and how
/// many ports its busier bank holds.
pub(crate) fn frame_banks_for(names: &[Vec<String>; 2], vertical: bool) -> (Banks, usize) {
    let [ins, outs] = names;
    let step = if vertical {
        widest(ins).max(widest(outs)) + BANK_GAP
    } else {
        PORT_STEP
    };
    let banks = Banks {
        depth: [bank_depth(ins, vertical), bank_depth(outs, vertical)],
        step,
    };
    (banks, ins.len().max(outs.len()))
}

/// The screen rectangle the columns are held to in `panel`.
pub(crate) fn pin(panel: Rect) -> (BoxId, Rect) {
    (BoxId::new(COLUMNS), panel.shrink(BAR_INSET))
}

/// The page area the nodes, within `nodes`, and the columns need, so Fit
/// leaves the nodes clear of the columns.
pub(crate) fn fit_room(nodes: Rect, banks: &Banks, busiest: usize) -> Rect {
    if nodes.is_negative() {
        return Rect::from_min_size(Pos2::ZERO, vec2(0., 0.));
    }
    let [left, right] = banks.depth.map(|depth| depth + PAD_ALONG);
    let across = lead_across(nodes.height(), bank_room(banks, busiest));
    Rect::from_min_max(
        nodes.min - vec2(left, across),
        nodes.max + vec2(right, across),
    )
}

/// The column at screen point `p` (true: the left one), the columns drawn
/// at `rect` and `zoom`.
pub(crate) fn column_at(rect: Rect, banks: &Banks, zoom: f32, p: Pos2) -> Option<bool> {
    let [left, right] = banks.depth.map(|depth| depth * zoom);
    let input = p.x <= rect.left() + left;
    (rect.contains(p) && (input || p.x >= rect.right() - right)).then_some(input)
}

/// The columns as the canvas draws them, needing the page area `room`.
pub(crate) fn columns_box(room: Rect, banks: Banks, ports: Vec<Port>) -> CanvasBox {
    CanvasBox {
        id: BoxId::new(COLUMNS),
        rect: [room.min.x, room.min.y, room.width(), room.height()],
        ports,
        hidden: false,
        title: String::new(),
        icon: None,
        header_h: 0.,
        look: BoxLook {
            fill: Color32::TRANSPARENT,
            outline: Color32::TRANSPARENT,
            ..frame_look(Color32::TRANSPARENT)
        },
        selected: false,
        movable: false,
        opens: false,
        display: Display::Frame,
        raised: false,
        banks: Some(banks),
        resize_min: None,
        value_w: 0.,
    }
}
