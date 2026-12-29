//! What a tap of Space does. The Input Map decides (issue #2653; the
//! maintainer, 2026-12-29: it is the only place for keys):
//!
//! - **Mini Properties** (the factory key): shows or hides the floating
//!   Tool Properties panel (UIC-66).
//! - **Select Next Mode**: with a tool on, only drops it, and the mode and
//!   the selection stay. With no tool on, goes to the next mode. The Toggle
//!   Item Mode key (Shift+Space) then drops a tool first too.
//!
//! Holding Space opens the Dynamic Toolbox either way (space_hold.rs).
//!
//! For two days Preferences > Input > Keys had a Space Bar menu instead;
//! [`Operandi::retire_space_tap`] turns it into keys.
use super::space_mode_keys::{NEXT_MODE_ACTION, TOGGLE_ACTION};
use crate::*;
use serde::{Deserialize, Serialize};

/// The old Preferences > Input > Keys > Space Bar choice, as saved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpaceTap {
    #[default]
    MiniProperties,
    DropAndNextMode,
}

impl SpaceTap {
    /// Nothing to switch over, so nothing to save.
    pub fn is_unset(&self) -> bool {
        *self == Self::MiniProperties
    }
}

/// What letting go of Space runs when it wasn't held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TapAction {
    MiniProperties,
    NextMode,
    /// No key uses Space here: only the hold does something.
    Nothing,
}

impl Operandi {
    /// CV-03 / MP-01 / UIC-66: the key was tapped.
    pub(crate) fn space_tapped(&mut self, ctx: &Context, tap: TapAction) {
        match tap {
            TapAction::MiniProperties => {
                self.mini_properties_anchor = ctx.pointer_hover_pos();
                self.execute(mini_properties::SPACE_LINE);
            }
            // It drops a tool first by itself.
            TapAction::NextMode => {
                self.execute_from(operandi_core::Source::Key, NEXT_MODE_ACTION);
            }
            TapAction::Nothing => {}
        }
        ctx.request_repaint();
    }

    /// With Space on Select Next Mode, a press of the Toggle Item Mode key
    /// with a tool on only drops the tool. True when it did.
    pub(crate) fn item_mode_key_drops(&mut self, ctx: &Context) -> bool {
        let next_mode_on_space = self
            .bindings
            .get(NEXT_MODE_ACTION)
            .is_some_and(|chord| input::same_chord(chord, "Space"));
        if !next_mode_on_space {
            return false;
        }
        let Some(chord) = self.bindings.get(TOGGLE_ACTION).cloned() else {
            return false;
        };
        let hit = ctx.input(|i| {
            i.events.iter().find_map(|event| match event {
                Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } if input::matches_chord(&chord, *key, *modifiers) => Some((*modifiers, *key)),
                _ => None,
            })
        });
        let Some((modifiers, key)) = hit else {
            return false;
        };
        if !self.drop_any_tool() {
            return false;
        }
        ctx.input_mut(|i| i.consume_key(modifiers, key));
        ctx.request_repaint();
        true
    }

    /// Drops the tool that is on, whichever kind, as the Drop key does.
    /// False when none is on. Dimensions runs beside the tools and isn't
    /// one of them here (DMN-01).
    pub(crate) fn drop_any_tool(&mut self) -> bool {
        if self.utility.is_some() {
            self.drop_utility();
        } else if self.sculpt.brush.is_some() {
            self.drop_sculpt();
        } else if self.painting.brush.tool.is_some() {
            self.drop_paint();
        } else if self.draw.is_some() {
            self.drop_draw();
        } else if self.vertex_weld || (self.tool_is_active() && !self.dimensions_alone()) {
            self.execute_from(operandi_core::Source::Key, "Drop");
        } else {
            return false;
        }
        true
    }
}
