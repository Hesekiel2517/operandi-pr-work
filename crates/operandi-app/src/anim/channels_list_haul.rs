//! The Channels panel's Haul column (spec v1.1 CHL-180..185): which mouse
//! button and drag direction haul each selected channel in the 3D view.
//!
//! - A selected channel with no assignment of its own shows the implicit
//!   one: left button, sideways (CHL-181).
//! - Hovering an empty cell shows the faint "unassigned" mouse (CHL-182).
//! - Pressing a button on a cell and dragging sideways or up and down
//!   assigns that button and direction, selects the channel and turns the
//!   Channel Haul tool on (CHL-183). The assignment is scene data
//!   (`Animation::hauls`), set by `operandi.channel.haulAssign`, so it is
//!   one undo step, is saved, and comes back when the item is reselected.
//! - A click without a drag opens Clear This / Clear All (CHL-184), run as
//!   `operandi.channel.haulClear`.
//! - A merged row whose channels disagree shows the "mixed" mark: the
//!   plain mouse with the any-direction arrow, drawn solid.
//!
//! Provisional (docs/SPECIFICATION_QUESTIONS.md, CHL-180..185 and OH-Q9):
//! Clear All clears the items the panel is showing.
use crate::anim::channels_list_icons::paint_haul;
use crate::anim::channels_list_rows::RowFor;
use crate::unavailable::Gate;
use crate::*;
use operandi_core::Scene;
use operandi_core::animation::ChannelKey;
use operandi_core::haul::{Axis, Button, Slot};
use std::collections::BTreeSet;

/// How far a press must move before it picks a direction, points.
const DRAG_PICK: f32 = 4.;

/// The tool line that turns Channel Haul on (CHL-183).
pub(crate) const TOOL_ON: &str = "tool.set channel.haul on";

/// The button `b` as a haul button.
fn button_of(b: PointerButton) -> Option<Button> {
    match b {
        PointerButton::Primary => Some(Button::Left),
        PointerButton::Middle => Some(Button::Middle),
        PointerButton::Secondary => Some(Button::Right),
        _ => None,
    }
}

/// The word a command line uses for `button`.
pub(crate) fn button_word(button: Button) -> &'static str {
    match button {
        Button::Left => "left",
        Button::Middle => "middle",
        Button::Right => "right",
    }
}

/// The word a command line uses for `axis`.
pub(crate) fn axis_word(axis: Axis) -> &'static str {
    match axis {
        Axis::Sideways => "sideways",
        Axis::Up => "up",
    }
}

/// What a Haul cell shows for its channels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CellMark {
    /// Nothing assigned and not selected: blank (faint mouse on hover).
    Empty,
    /// Every channel of the row hauls the same way.
    One(Slot),
    /// The merged row's channels disagree.
    Mixed,
}

/// What the cell for `keys` shows: each channel's own assignment, else the
/// implicit one when the row is selected (CHL-181); channels that disagree
/// give [`CellMark::Mixed`].
pub(crate) fn cell_mark(scene: &Scene, keys: &[ChannelKey], selected: bool) -> CellMark {
    let mut slots = keys.iter().map(|k| {
        scene
            .animation
            .hauls
            .get(k)
            .copied()
            .or(selected.then_some(Slot::IMPLICIT))
    });
    let Some(first) = slots.next() else {
        return CellMark::Empty;
    };
    if slots.any(|s| s != first) {
        return CellMark::Mixed;
    }
    first.map_or(CellMark::Empty, CellMark::One)
}

/// What the cell asks for this frame.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum HaulAsk {
    None,
    /// Assign this slot to the row's channels, select them and turn the
    /// tool on.
    Assign(Slot),
    /// Clear the row's own assignments (Clear This Hauling Assignment).
    ClearThis,
    /// Clear every assignment on the items shown (Clear All Hauling
    /// Assignments).
    ClearAll,
}

/// Draws a Haul cell for a row whose channels are `keys`.
pub(crate) fn cell(
    ui: &mut Ui,
    id: Id,
    rect: Rect,
    scene: &Scene,
    keys: &[ChannelKey],
    selected: bool,
) -> HaulAsk {
    let own = keys.iter().any(|k| scene.animation.hauls.contains_key(k));
    let any = !scene.animation.hauls.is_empty();
    cell_with(ui, id, rect, cell_mark(scene, keys, selected), own, any)
}

/// A Haul cell showing `mark`; `own`: the row's channels have an
/// assignment of their own (Clear This); `any`: some channel does (Clear
/// All). Shared by the Channels panel's Haul column and the Properties
/// panel's channel rows (UIC-326).
pub(crate) fn cell_with(
    ui: &mut Ui,
    id: Id,
    rect: Rect,
    mark: CellMark,
    own: bool,
    any: bool,
) -> HaulAsk {
    let hit = ui.interact(rect, id, Sense::click_and_drag());
    match mark {
        CellMark::One(slot) => paint_haul(
            ui,
            rect,
            Some(button_index(slot.button)),
            Some(slot.axis == Axis::Up),
            false,
        ),
        CellMark::Mixed => paint_haul(ui, rect, None, None, false),
        CellMark::Empty if hit.hovered() => paint_haul(ui, rect, None, None, true),
        CellMark::Empty => {}
    }
    // UIC-04, UIC-326: explain why the mark can remain after Clear (OH-30).
    let hint = if !own && mark == CellMark::One(Slot::IMPLICIT) {
        "Selected channels use the left button sideways by default. Drag here to choose an \
         assignment, or deselect the channel to stop hauling it."
    } else {
        "Drag here with a mouse button, sideways or up and down, to haul this channel with \
         that button and direction. Click for the clear menu."
    };
    let hit = hit.on_hover_text(hint);
    let mut ask = HaulAsk::None;
    if let Some((slot, _)) = pick_slot(ui, id, &hit) {
        ask = HaulAsk::Assign(slot);
    }
    egui::Popup::menu(&hit).show(|ui| {
        if ui
            .gated(
                crate::unavailable::unless(own, "This channel has no assignment of its own"),
                egui::Button::new("Clear This Hauling Assignment"),
            )
            .clicked()
        {
            ask = HaulAsk::ClearThis;
            ui.close();
        }
        if ui
            .gated(
                crate::unavailable::unless(any, "No channel has an assignment"),
                egui::Button::new("Clear All Hauling Assignments"),
            )
            .clicked()
        {
            ask = HaulAsk::ClearAll;
            ui.close();
        }
    });
    ask
}

/// A drag on a haul cell (CHL-183, UIC-326): once the press has moved
/// [`DRAG_PICK`] points, the button and direction it picked, and whether
/// Ctrl was held (replace rather than add). Once per drag. On a Mac,
/// Cmd+left stands for the middle button and Cmd+Shift+left for the
/// right (DL-Q04, as in the 3D view).
pub(crate) fn pick_slot(ui: &Ui, id: Id, hit: &Response) -> Option<(Slot, bool)> {
    let picked = id.with("picked");
    if hit.drag_stopped() {
        ui.data_mut(|d| d.remove::<bool>(picked));
        return None;
    }
    if !hit.dragged() || ui.data(|d| d.get_temp::<bool>(picked).unwrap_or(false)) {
        return None;
    }
    let total = hit
        .interact_pointer_pos()
        .zip(ui.input(|i| i.pointer.press_origin()))
        .map(|(p, o)| p - o)
        .unwrap_or_default();
    if total.length() < DRAG_PICK {
        return None;
    }
    let mods = ui.input(|i| i.modifiers);
    let button = [
        PointerButton::Primary,
        PointerButton::Middle,
        PointerButton::Secondary,
    ]
    .into_iter()
    .find(|b| hit.dragged_by(*b))
    .and_then(|b| match (b, crate::haul_view::trackpad_button(mods)) {
        (PointerButton::Primary, Some(stand_in)) => Some(stand_in),
        _ => button_of(b),
    })?;
    ui.data_mut(|d| d.insert_temp(picked, true));
    let axis = if total.y.abs() > total.x.abs() {
        Axis::Up
    } else {
        Axis::Sideways
    };
    Some((Slot { button, axis }, mods.ctrl))
}

/// `button` as the haul mark's index (0 left, 1 middle, 2 right).
pub(crate) fn button_index(button: Button) -> usize {
    match button {
        Button::Left => 0,
        Button::Middle => 1,
        Button::Right => 2,
    }
}

/// The items the panel's rows show (Clear All's reach, OH-Q9).
pub(crate) fn shown_items(rows: &[RowFor]) -> BTreeSet<u64> {
    let mut items = BTreeSet::new();
    for row in rows {
        match row {
            RowFor::Channel(keys) => items.extend(keys.iter().map(|k| k.item)),
            RowFor::Item(item) => {
                items.insert(*item);
            }
            _ => {}
        }
    }
    items
}

impl Operandi {
    /// Does what a Haul cell asked (CHL-183, 184); answers the command
    /// lines to run, each action as one undo step (FreeHaul stage 1).
    pub(crate) fn channels_list_haul(&mut self, keys: &[ChannelKey], ask: HaulAsk) -> Vec<String> {
        let list = keys
            .iter()
            .map(ChannelKey::text)
            .collect::<Vec<_>>()
            .join(",");
        match ask {
            HaulAsk::None => Vec::new(),
            HaulAsk::Assign(slot) => {
                let mut lines = vec![
                    format!(
                        "operandi.channel.haulAssign channels:{list} button:{} axis:{}",
                        button_word(slot.button),
                        axis_word(slot.axis)
                    ),
                    format!("operandi.channel.select channels:{list}"),
                ];
                if self.editor.session.channel_haul.is_none() {
                    lines.push(TOOL_ON.into());
                }
                self.status = "Hauling assigned; Channel Haul is on".into();
                lines
            }
            HaulAsk::ClearThis => vec![format!("operandi.channel.haulClear channels:{list}")],
            HaulAsk::ClearAll => {
                let items: Vec<String> = shown_items(&self.channels_list.rows)
                    .iter()
                    .map(u64::to_string)
                    .collect();
                if items.is_empty() {
                    return Vec::new();
                }
                vec![format!(
                    "operandi.channel.haulClear items:{}",
                    items.join(",")
                )]
            }
        }
    }
}
