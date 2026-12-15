//! The Channel Haul tool's app side (FreeHaul stage 1; CHL-183, CHL-185,
//! CHL-213): its start command, its Tool Properties body, and the rows it
//! lists.
//!
//! The tool is a task slot in core (`ToolSession::channel_haul`,
//! `Command::ArmChannelHaul`); C over a 3D view and the Haul column's
//! assignment drag turn it on, its own key or Q / Esc turn it off (UIC-66).
//! Tool Properties lists the channels a drag would change now, which core
//! works out (`haul_assign::haul_targets`): the explicit assignments of the
//! selected items plus the selected channels (the implicit left / sideways
//! for those without one). The rows are read-only; assignments are made in
//! the Channels panel's Haul column.
use crate::anim::channels_list_haul::button_index;
use crate::anim::channels_list_icons::paint_haul;
use crate::anim::channels_list_ui::display_name;
use crate::commands::command_handlers::{Commands, on};
use crate::*;
use operandi_core::animation::ChannelKey;
use operandi_core::command_runtime::CommandState;
use operandi_core::haul::{Axis, Button, Slot};

/// The tool's command name: the key's, the menu's and the registry's.
pub(crate) const ACTION: &str = "Channel Haul";

/// The key that turns Channel Haul on over a 3D view (CHL-213).
pub(crate) const KEY: &str = "C";

/// Width of a row's haul mark (the mouse and the direction arrow), points.
const MARK_WIDTH: f32 = 36.;

/// One channel Channel Haul would change now.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HaulRow {
    pub key: ChannelKey,
    pub slot: Slot,
    /// The channel's name as the Channels panel shows it, with its item.
    pub name: String,
}

/// "Left button, sideways": a slot in words.
pub(crate) fn slot_text(slot: Slot) -> String {
    let button = match slot.button {
        Button::Left => "Left",
        Button::Middle => "Middle",
        Button::Right => "Right",
    };
    let axis = match slot.axis {
        Axis::Sideways => "sideways",
        Axis::Up => "up and down",
    };
    format!("{button} button, {axis}")
}

/// Turns the tool on (the handler of the "Channel Haul" command) and shows
/// it lit while it is on.
pub(crate) fn register(r: &mut Commands) {
    on(r, &["channel haul"], |a, _| {
        a.run(Command::ArmChannelHaul);
    });
    r.answer(ACTION, |a, _| {
        CommandState::lit(a.editor.session.channel_haul.is_some())
    })
    .unwrap_or_else(|e| panic!("{e}"));
}

impl Operandi {
    /// The channels a haul would change now, with the slot driving each.
    pub(crate) fn channel_haul_rows(&self) -> Vec<HaulRow> {
        let scene = &self.editor.scene;
        operandi_core::haul_assign::haul_targets(
            scene,
            &self.editor.anim.selected_channels,
            &scene.selected_items(),
        )
        .into_iter()
        .map(|(key, slot)| {
            let item = scene
                .item(key.item)
                .map_or_else(|| key.item.to_string(), |i| i.name.clone());
            let name = format!("{item}: {}", display_name(scene, &key));
            HaulRow { key, slot, name }
        })
        .collect()
    }

    /// Tool Properties while Channel Haul is on: the list of channels it
    /// would haul now (read-only).
    pub(crate) fn channel_haul_properties(&mut self, ui: &mut Ui) {
        let rows = self.channel_haul_rows();
        if rows.is_empty() {
            ui.weak(
                "Select channels, or items whose channels have a Haul assignment, then drag in a \
                 3D view with the assigned mouse button.",
            );
            return;
        }
        for row in rows {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(
                    vec2(MARK_WIDTH, ui.spacing().interact_size.y),
                    Sense::hover(),
                );
                paint_haul(
                    ui,
                    rect,
                    Some(button_index(row.slot.button)),
                    Some(row.slot.axis == Axis::Up),
                    false,
                );
                ui.label(&row.name);
                ui.weak(slot_text(row.slot));
            });
        }
    }
}
