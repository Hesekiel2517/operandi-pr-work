//! Tab, the Add key of every graph level (NG-170, NG-456).
use crate::Operandi;
use eframe::egui::{Event, Key, Modifiers, Ui};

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
