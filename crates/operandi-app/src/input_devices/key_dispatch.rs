//! Which shortcut actions a key press runs, and running them: the middle
//! of `Operandi::keyboard`, split out of it (split when touched,
//! 2026-12-04) with no change in behaviour.
//!
//! Panel keys (#504 follow-up, Jason 2026-12-04): an Items list key
//! ([`input::items_list_command`]) works over the Items list, and there it
//! wins over the same key's app-wide job (KM-10/KM-11, IM-22).
use crate::input_devices::input;
use crate::{Operandi, Tool, image_viewer_ui, mini_properties, pie_menu, viewport_buttons};
use eframe::egui::{Context, Id, Key, Modifiers, Rect};

/// Where the Items list was drawn, and in which pass.
const ITEMS_LIST_RECTS: &str = "items-list-key-rects";

/// Notes that the Items list (docked or a popover copy) covers `rect` this
/// pass.
pub(crate) fn note_items_list_rect(ctx: &Context, rect: Rect) {
    let id = Id::new(ITEMS_LIST_RECTS);
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        let (drawn, rects) = d.get_temp_mut_or_default::<(u64, Vec<Rect>)>(id);
        if *drawn != pass {
            *drawn = pass;
            rects.clear();
        }
        rects.push(rect);
    });
}

/// Whether the pointer is over the Items list as drawn this pass or the
/// one before (keys may be read before the panels are drawn).
fn pointer_over_items_list(ctx: &Context) -> bool {
    let Some(pointer) = ctx.pointer_hover_pos() else {
        return false;
    };
    let pass = ctx.cumulative_pass_nr();
    let (drawn, rects) = ctx
        .data(|d| d.get_temp::<(u64, Vec<Rect>)>(Id::new(ITEMS_LIST_RECTS)))
        .unwrap_or_default();
    drawn + 1 >= pass && rects.iter().any(|r| r.contains(pointer))
}

/// What the shortcut filter needs to know about where the pointer and the
/// keyboard focus are this frame.
pub(crate) struct KeyScope {
    pub(crate) mode: operandi_core::Mode,
    /// A scene list (Items, Shader Tree...) has the keyboard focus.
    pub(crate) scene_focused: bool,
    /// Delete / Backspace act on the view under the pointer.
    pub(crate) viewport_delete: bool,
    pub(crate) pointer_over_view: bool,
    /// The docked panel under the pointer, when it isn't over a view.
    pub(crate) over_panel: bool,
    pub(crate) hovered_view: u32,
    /// The Items list's own keys apply: the pointer is over it, or it has
    /// the focus and the pointer is off the views (KM-10).
    pub(crate) items_list: bool,
    /// SS-U03: Escape's default Drop Cube fallback for Smooth Shift.
    pub(crate) smooth_shift_default_drop: Option<&'static (&'static str, &'static str)>,
    pub(crate) escape_drops_tool: bool,
}

/// One key press as the shortcut filter sees it.
#[derive(Clone, Copy)]
pub(crate) struct KeyPress {
    pub(crate) key: Key,
    pub(crate) modifiers: Modifiers,
    /// A main-row or keypad digit.
    pub(crate) digit: bool,
    /// For a digit: whether it came from the keypad, when known.
    pub(crate) location: Option<bool>,
}

impl Operandi {
    /// Where keys go this frame; also points the panel and corner targets
    /// at what the pointer is over.
    pub(crate) fn key_scope(&mut self, ctx: &Context) -> KeyScope {
        let focus = Id::new("scene-list-focus");
        if self
            .scene_focus_tab
            .is_some_and(|kind| !self.visible_scene_lists.contains_key(&kind))
        {
            ctx.memory_mut(|m| m.surrender_focus(focus));
            self.scene_focus_tab = None;
        }
        let scene_focused = ctx.memory(|m| m.has_focus(focus));
        let viewport_hovered = ctx
            .pointer_hover_pos()
            .is_some_and(|p| self.viewport_rect.contains(p));
        // View shortcuts (Maximise, Frame All, view type, shading, zoom...)
        // act on the view under the pointer, whichever is active (UIC-70).
        let pointer_over_view = self.pointer_over_a_view(ctx);
        // MN-08.2: the pointer picks the panel, not the keyboard focus.
        let hovered_panel = (!pointer_over_view)
            .then(|| ctx.pointer_hover_pos().and_then(|p| self.dock_panel_at(p)))
            .flatten();
        self.panel_target = hovered_panel;
        let hovered_view = self.view_under_pointer(ctx);
        // Delete / Backspace over a view delete the selection of the
        // selection mode, with the points left unused
        // (input::viewport_delete_action; Jason, 2026-11-21). The pointer
        // picks the target (MN-08.2): a Shader Tree showing beside the view
        // no longer turns the keys off there (bug 2026-11-21, from the
        // docking change of 2026-11-19). With a list focused they delete
        // that list's rows, as before.
        let mode = self.editor.scene.selection.mode;
        let viewport_delete = !scene_focused && pointer_over_view;
        self.corner.target = Some(hovered_view);
        self.corner.target_pointer = ctx.pointer_hover_pos().filter(|_| pointer_over_view);
        // SS-U03: on the factory map, viewport Escape drops armed or live Smooth
        // Shift/Thicken like Q through the default Drop Cube assignment. It is a
        // fallback only: if any other action is bound to the key (available,
        // filtered out or conflicting) or Drop Cube is unbound/rebound, the
        // existing resolution below is left unchanged.
        let smooth_shift_default_drop = (viewport_hovered
            && self
                .editor
                .session
                .live
                .as_ref()
                .is_some_and(|l| l.tool.is_smooth_shift()))
        .then(|| {
            input::ACTIONS.iter().find(|&&(action, chord)| {
                action == "Drop Cube" && self.bindings.get(action).is_some_and(|b| b == chord)
            })
        })
        .flatten();
        KeyScope {
            mode,
            scene_focused,
            viewport_delete,
            pointer_over_view,
            over_panel: hovered_panel.is_some(),
            hovered_view,
            items_list: pointer_over_items_list(ctx)
                || (scene_focused
                    && !pointer_over_view
                    && self.scene_focus_tab == Some(crate::panel_registry::PanelKind::Items)),
            smooth_shift_default_drop,
            escape_drops_tool: self.escape_drops_tool(),
        }
    }

    /// Whether the tool counts as live for the shortcut filter.
    fn key_live(&self, action: &str) -> bool {
        (self.editor_tool_active()
            // UIC-306: Grow/Shrink re-target a live
            // transform tool between drags.
            && !(input::keeps_transform(action)
                && self.editor.selection_keeps_tool()
                && !self.pointer_held))
            || self.edge_click.is_some()
            || self.vertex_weld
    }

    /// Whether `action`, bound to `binding`, runs for this key press.
    fn key_action_applies(
        &self,
        scope: &KeyScope,
        action: &str,
        binding: &str,
        press: KeyPress,
    ) -> bool {
        (action != "Drop Cube"
            || self
                .editor
                .session
                .live
                .as_ref()
                .is_some_and(|live| live.tool == Tool::Box))
            && input::available(action, self.editor.scene.selection.mode, self.key_live(action))
            && !pie_menu::is_pie(action)
            && action != mini_properties::ACTION
            && !image_viewer_ui::is_viewer_action(action)
            && (action != "Tool Properties"
                || (!scope.scene_focused
                    && self
                        .editor
                        .session
                        .live
                        .as_ref()
                        .is_some_and(|l| l.tool.is_smooth_shift())))
            && (!action.starts_with("Delete Item") || scope.scene_focused || scope.viewport_delete)
            // SC-080 / UIC-70: Esc drops the selection of
            // the view under the pointer, not a panel's.
            && (action != "Drop Selection" || scope.pointer_over_view)
            && (!action.ends_with(" View") || scope.pointer_over_view)
            && (!viewport_buttons::pointer_view_action(action)
                || scope.pointer_over_view
                // MN-08: Maximise over any docked panel.
                || (viewport_buttons::is_maximize(action) && scope.over_panel))
            && (input::items_list_command(action).is_none() || scope.items_list)
            && (!press.digit || press.location == Some(binding.contains("Numpad")))
            && input::matches_chord(binding, press.key, press.modifiers)
    }

    /// The actions one key press runs (more than one is a conflict).
    pub(crate) fn key_event_commands(&self, scope: &KeyScope, press: KeyPress) -> Vec<String> {
        let KeyPress { key, modifiers, .. } = press;
        let mut event_commands = Vec::new();
        let mut panel_commands = Vec::new();
        for (action, binding) in &self.bindings {
            if !self.key_action_applies(scope, action, binding, press) {
                continue;
            }
            if let Some(command) = input::items_list_command(action) {
                panel_commands.push(command.to_owned());
            } else {
                event_commands.push(
                    if scope.viewport_delete && action.starts_with("Delete Item") {
                        input::viewport_delete_action(scope.mode).to_owned()
                    } else {
                        action.clone()
                    },
                );
            }
        }
        // IM-22: over its panel, a panel's key beats the same key's
        // app-wide job (L adds a locator over the Items list, Select Loop
        // in Edge mode elsewhere).
        if !panel_commands.is_empty() {
            return panel_commands;
        }
        if let Some(&(action, chord)) = scope.smooth_shift_default_drop
            && input::matches_chord(chord, key, modifiers)
            && !self.bindings.iter().any(|(other, binding)| {
                other != action && input::matches_chord(binding, key, modifiers)
            })
        {
            event_commands.push(action.to_owned());
        }
        // UIC-24 / UIC-66: Esc over a view drops any tool,
        // like Q, when nothing else in the map takes it.
        if event_commands.is_empty()
            && key == Key::Escape
            && modifiers.is_none()
            && scope.pointer_over_view
            && scope.escape_drops_tool
        {
            event_commands.push("Drop".to_owned());
        }
        event_commands
    }
}
