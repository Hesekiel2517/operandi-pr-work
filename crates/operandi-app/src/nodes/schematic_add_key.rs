//! Adding on every graph level: Tab, the Add key (NG-170, NG-456), and the
//! reason shown by the pointer when nothing can be added there.
use crate::Operandi;
use crate::nodes::schematic_level::LevelShell;
use eframe::egui::{Event, Id, Key, Modifiers, PopupAnchor, Pos2, Tooltip, Ui};

/// How far the pointer goes, in points, before that reason disappears.
const REASON_REACH: f32 = 24.;

impl LevelShell {
    /// Shows why nothing could be added, if it was just asked for.
    pub(crate) fn show_no_add(&mut self, ui: &Ui) {
        self.no_add.take_if(|(at, _)| {
            ui.input(|i| {
                let near = |p: Pos2| p.distance(*at) <= REASON_REACH;
                i.pointer.any_pressed() || !i.pointer.latest_pos().is_some_and(near)
            })
        });
        if let Some((_, why)) = &self.no_add {
            Tooltip::always_open(
                ui.ctx().clone(),
                ui.layer_id(),
                Id::new("schematic-no-add"),
                PopupAnchor::Pointer,
            )
            .show(|ui| ui.label(why.as_str()));
        }
    }
}

impl Operandi {
    /// Whether Tab was pressed, taking it so nothing else acts on it. A
    /// level asks only while the pointer is over its canvas. Tab is also a
    /// shortcut (the subdivision toggle by default), and those are held back
    /// from the panels until the frame ends (`hold_bound_tab`): over a
    /// graph, the graph has it first.
    pub(crate) fn take_add_key(&mut self, ui: &Ui) -> bool {
        let plain = |e: &Event| {
            matches!(e, Event::Key { key: Key::Tab, pressed: true, modifiers, .. }
                if modifiers.is_none())
        };
        let held = self.held_tab.len();
        self.held_tab.retain(|e| !plain(e));
        // Before egui's focus moves with it, when it is no shortcut.
        let free = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Tab));
        free || self.held_tab.len() < held
    }
}
