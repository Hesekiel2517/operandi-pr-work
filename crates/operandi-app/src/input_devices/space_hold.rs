//! Tap or hold Space (the maintainer, 2026-12-25; it stays on Space when
//! Mini Properties moves to another key, 2026-12-29).
//!
//! - A tap runs what the Input Map has on Space: Mini Properties on the
//!   factory map, or Select Next Mode (space_tap.rs). It acts when the key
//!   comes up: until then it may be a hold.
//! - Any other command on Space acts on the press and has no hold, so Drop
//!   there keeps its own (drop_hold.rs). Mini Properties on another key
//!   acts on the press too.
//! - Holding the key for [`HOLD_SECONDS`] opens the Dynamic Toolbox beside
//!   the pointer, with or without a tool on. Letting go closes it.
//! - Clicking a tool in it starts the tool; the toolbox stays until the
//!   key comes up, also through clicks and drags outside it. A press still
//!   down in the toolbox finishes first.
//! - A Tool Properties panel that would open by itself for that tool waits
//!   for the release (floating_props.rs), so the two don't pile up. One
//!   that was already showing stays.
//! - A toolbox that is open already (pinned, or by a key the user gave it) is
//!   left alone. That key or its circle during a hold keeps the held one open.
//! - In a text field the key types (`Operandi::keyboard` stops before it).
//! - Input > Keys > Key Toggles off: no hold, and the key acts on the
//!   press (as for the Drop key, drop_hold.rs).
use crate::form_editor::dynamic::OPEN_LINE;
use crate::input_devices::input;
use crate::input_devices::key_dispatch::KeyPress;
use crate::input_devices::keymap::KeyMap;
use crate::input_devices::space_mode_keys::NEXT_MODE_ACTION;
use crate::input_devices::space_tap::TapAction;
use crate::panel_popover::{self, PopPanel};
use crate::*;
use std::time::Duration;

/// How long the key is down before it is a hold, in seconds. The number to
/// tune by feel: shorter opens the toolbox sooner, longer forgives slow
/// taps.
pub(crate) const HOLD_SECONDS: f64 = 0.2;

/// Space while it is down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SpaceHold {
    key: Key,
    /// What letting go runs if it was only a tap.
    tap: TapAction,
    /// When it went down (egui's clock).
    pub(super) since: f64,
    /// It has been down long enough: letting go is no longer a tap.
    long: bool,
    /// Tool Properties already showed when the toolbox opened.
    props_shown: bool,
    /// The key is up; a press in the toolbox finishes first.
    released: bool,
}

/// The chord the hold is on.
const SPACE: &str = "Space";

/// This frame's fresh press of `chord`, if any.
fn pressed_chord(ctx: &Context, chord: &str) -> Option<(Modifiers, Key)> {
    ctx.input(|i| {
        i.events.iter().find_map(|event| match event {
            Event::Key {
                key,
                pressed: true,
                repeat: false,
                modifiers,
                ..
            } if input::matches_chord(chord, *key, *modifiers) => Some((*modifiers, *key)),
            _ => None,
        })
    })
}

/// The toolbox the hold opens.
fn toolbox() -> Option<PopPanel> {
    panel_popover::line_panel(OPEN_LINE)
}

impl Operandi {
    /// The press of Space or of the Mini Properties key, if this frame has
    /// one that no text field or dialog owns. True when it took the key.
    pub(crate) fn space_hold_key(&mut self, ctx: &Context) -> bool {
        let mini = self
            .bindings
            .get(mini_properties::ACTION)
            .cloned()
            .unwrap_or_default();
        if let Some((modifiers, key)) = pressed_chord(ctx, &mini) {
            ctx.input_mut(|i| i.consume_key(modifiers, key));
            if input::same_chord(&mini, SPACE) {
                self.space_pressed(ctx, key, TapAction::MiniProperties);
            } else {
                self.space_tapped(ctx, TapAction::MiniProperties);
            }
            return true;
        }
        if self.item_mode_key_drops(ctx) {
            return true;
        }
        let Some((modifiers, key)) = pressed_chord(ctx, SPACE) else {
            return false;
        };
        let Some(tap) = self.space_tap_action(ctx, key, modifiers) else {
            return false;
        };
        ctx.input_mut(|i| i.consume_key(modifiers, key));
        self.space_pressed(ctx, key, tap);
        true
    }

    /// What a tap of Space runs with Mini Properties on another key. None
    /// when some other command has Space here: that one acts on the press.
    fn space_tap_action(
        &mut self,
        ctx: &Context,
        key: Key,
        modifiers: Modifiers,
    ) -> Option<TapAction> {
        // Pies open outside the key map.
        let pie = KeyMap::new(&self.bindings, &self.global_keys.extras)
            .bindings
            .iter()
            .any(|b| pie_menu::is_pie(&b.command) && input::same_chord(&b.chord, SPACE));
        if pie {
            return None;
        }
        let press = KeyPress {
            key,
            modifiers,
            digit: false,
            location: None,
        };
        let scope = self.key_scope(ctx);
        let commands = self.key_event_commands(&scope, press);
        match commands.as_slice() {
            [] => Some(TapAction::Nothing),
            [command] if command == NEXT_MODE_ACTION => Some(TapAction::NextMode),
            _ => None,
        }
    }

    /// Space went down: a tap if it is up already (or holds are off), else
    /// the start of a tap or a hold.
    fn space_pressed(&mut self, ctx: &Context, key: Key, tap: TapAction) {
        // Pressed and let go within one slow frame is a tap too.
        let down = ctx.input(|i| i.key_down(key));
        if !down || !self.input_preferences.key_toggles {
            self.space_tapped(ctx, tap);
        } else if let Some(hold) = self.space_hold.as_mut().filter(|h| h.long) {
            // Down again while a press in the toolbox was finishing.
            hold.released = false;
        } else {
            self.space_hold = Some(SpaceHold {
                key,
                tap,
                since: ctx.input(|i| i.time),
                long: false,
                props_shown: false,
                released: false,
            });
            ctx.request_repaint_after(Duration::from_secs_f64(HOLD_SECONDS));
        }
    }

    /// Before egui reads the frame's input: the held key's auto-repeats
    /// don't type into a field clicked meanwhile or press a focused button.
    pub(crate) fn space_hold_take_repeats(&self, input: &mut RawInput) {
        let Some(hold) = self.space_hold.filter(|h| !h.released) else {
            return;
        };
        input.events.retain(|event| match event {
            Event::Key { key, pressed, .. } => !(*key == hold.key && *pressed),
            Event::Text(text) => !(hold.key == Key::Space && text == " "),
            _ => true,
        });
    }

    /// Each frame: opens the toolbox once the key has been down long
    /// enough, and closes it when the key comes up.
    pub(crate) fn space_hold_frame(&mut self, ctx: &Context) {
        let Some(mut hold) = self.space_hold else {
            return;
        };
        let (now, key_up, left_window) = ctx.input(|i| {
            let left = i
                .events
                .iter()
                .any(|e| matches!(e, Event::WindowFocused(false)));
            (i.time, !i.key_down(hold.key), left)
        });
        if !hold.long && (key_up || left_window) {
            self.space_hold = None;
            // However late a slow frame reports it, nothing opened yet.
            if !left_window {
                self.space_tapped(ctx, hold.tap);
            }
            return;
        }
        hold.released |= key_up || left_window;
        if !hold.long {
            let left = HOLD_SECONDS - (now - hold.since);
            if left > 0. {
                ctx.request_repaint_after(Duration::from_secs_f64(left));
                return;
            }
            hold.long = true;
            hold.props_shown = self.floating_props_shown();
            self.open_held_toolbox();
            ctx.request_repaint();
        }
        self.space_hold = Some(hold);
        if hold.released && !self.pressing_held_toolbox(ctx) {
            self.space_hold = None;
            if self.toolbox_held() {
                self.panel_popovers.active = None;
            }
            ctx.request_repaint();
        }
    }

    /// Opens the Dynamic Toolbox for the hold, unless it is open already or
    /// a dialog came up since the press.
    fn open_held_toolbox(&mut self) {
        let Some(panel) = toolbox() else {
            return;
        };
        if self.panel_popover_open(&panel) || self.has_modal() {
            return;
        }
        self.execute_from(operandi_core::Source::Key, OPEN_LINE);
        if let Some(open) = self.panel_popovers.active.as_mut()
            && open.panel == panel
        {
            open.held = true;
        }
    }

    /// The open popover is there only while the key is down.
    pub(crate) fn toolbox_held(&self) -> bool {
        self.panel_popovers.active.as_ref().is_some_and(|p| p.held)
    }

    /// A mouse press that started in the held toolbox is still down: its
    /// click or drag ends before the toolbox goes.
    fn pressing_held_toolbox(&self, ctx: &Context) -> bool {
        let Some(rect) = self
            .panel_popovers
            .active
            .as_ref()
            .filter(|p| p.held)
            .and_then(|p| p.rect)
        else {
            return false;
        };
        ctx.input(|i| {
            i.pointer.any_down()
                && [i.pointer.press_origin(), i.pointer.latest_pos()]
                    .into_iter()
                    .flatten()
                    .any(|p| rect.contains(p))
        })
    }

    /// A Tool Properties panel about to open by itself waits until the held
    /// toolbox closes.
    pub(crate) fn props_wait_for_toolbox(&self) -> bool {
        self.toolbox_held() && self.space_hold.is_some_and(|h| !h.props_shown)
    }
}
