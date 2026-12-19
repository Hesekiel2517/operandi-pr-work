//! Select Through (Jason, 2026-12-19, from Greg's Discord ask): a global
//! switch. While it is on and Move, Rotate, Scale or Transform is live, a
//! plain left press on an item (Item mode) or a point, edge or polygon
//! (component modes) that isn't selected selects it, and the same drag
//! moves it with the tool. The tool never has to be dropped to pick
//! something else.
//!
//! What stays as it was: a handle under the pointer still wins; a press
//! on something already selected drags the whole selection; a press on
//! empty space drags the tool and keeps the selection (a live tool never
//! clears it there); presses with Shift, Ctrl or Alt keep their tool jobs.
//!
//! This deliberately differs from the reference, where a press on empty
//! space drops the tool in component modes (Jason, 2026-12-19: "lets
//! build it the way he wants").
use super::pointer_press::Press;
use super::*;

impl Operandi {
    /// The Select Through press, when it applies: selects the unselected
    /// thing under the pointer, brings the tool back on it and starts the
    /// tool's drag. None leaves the press to the tool as usual.
    pub(super) fn select_through_press(
        &mut self,
        l: &operandi_core::Live,
        press: Press,
        continues: bool,
        screen_rule: bool,
    ) -> Option<input::GestureKind> {
        if !self.selection_preferences.select_through
            || !press.modifiers.is_none()
            || continues
            || !l.tool.transforms_items()
            || self.handle_hit(press.pos, press.r).is_some()
        {
            return None;
        }
        let (item, hit) = self.pick_component(press.pos, press.r)?;
        if self.hit_is_selected(item, hit) {
            return None;
        }
        let tool = l.tool;
        // The step made so far is kept, as a Drop keeps it; the new
        // selection is its own undo step, then the tool starts again on it.
        self.run(Command::Drop);
        self.run(Command::BeginSelection);
        let picked = self.click_at(None, press.pos, press.r, egui::Modifiers::NONE);
        self.run(Command::EndSelection { cancel: false });
        self.activate(tool);
        let live = self.editor.session.live.clone()?;
        if !picked {
            // Only the active mesh picks here; the status line says why.
            return Some(input::GestureKind::Blocked);
        }
        Some(self.live_transform_press(&live, press, false, screen_rule))
    }

    /// Whether `hit` on `item` is already part of the selection.
    fn hit_is_selected(&self, item: u64, hit: Component) -> bool {
        let s = &self.editor.scene.selection;
        match hit {
            Component::Item => s.item == Some(item) || s.also.contains(&item),
            Component::Vertex(v) => s.vertices_of(item).contains(&v),
            Component::Edge(a, b) => s.edges_of(item).contains(&(a.min(b), a.max(b))),
            Component::Polygon(f) => s.faces_of(item).contains(&f),
        }
    }

    /// The `Select Through` command: turns the switch on or off and saves
    /// it with the selection preferences.
    pub(crate) fn toggle_select_through(&mut self) {
        let p = &mut self.selection_preferences;
        p.select_through = !p.select_through;
        let on = p.select_through;
        self.status = format!("Select Through {}", if on { "on" } else { "off" });
        if let Err(error) = self
            .selection_preferences
            .save(&self.environment.paths().selection_preferences())
        {
            self.status = format!("Select Through changed; could not save it: {error}");
        }
    }
}
