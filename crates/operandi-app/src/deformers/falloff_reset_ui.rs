//! Reset Falloff in the Falloff menu, and its command (FRS). Ctrl+D (Reset
//! Tool Attributes) resets the tool only and leaves the falloff alone
//! (FRS-01, the maintainer, 2026-12-29).
use super::falloff_panel::{FalloffFields, FalloffP, section_name};
use crate::unavailable::Gate;
use crate::*;

const COMMAND: &str = "Reset Falloff";
const TIP: &str =
    "Back to the starting settings, fitted to the selection again; the tool stays as it is";
const INVERT: &str = "Invert has no settings to reset";

/// The layer a command line names, counted from 1 there and from 0 here.
fn layer_word(rest: &str) -> Option<usize> {
    let rest = rest.trim();
    if rest.is_empty() {
        return Some(0);
    }
    let number = rest.strip_prefix("layer:").unwrap_or(rest);
    number.parse::<usize>().ok()?.checked_sub(1)
}

impl Operandi {
    /// The command `Reset Falloff [layer]`, with `rest` its words.
    pub(crate) fn reset_falloff_line(&mut self, rest: &str) {
        match layer_word(rest) {
            Some(layer) => self.reset_falloff_layer(layer),
            None => self.status = "Use Reset Falloff [number], 1 for the first falloff".into(),
        }
    }

    /// Why that line can't run now, if it can't.
    pub(crate) fn reset_falloff_line_why(&self, rest: &str) -> Option<&'static str> {
        self.reset_falloff_why(layer_word(rest).unwrap_or(0))
    }

    /// Why falloff `layer` can't be reset now, if it can't.
    fn reset_falloff_why(&self, layer: usize) -> Option<&'static str> {
        let live = self.editor.session.live.as_ref();
        if live.is_some_and(|l| !self.editor.takes_falloff(l.tool)) {
            return Some("The active tool has no falloff; drop it first");
        }
        let Some(stack) = FalloffP::of(&self.editor) else {
            return Some("No falloff is active");
        };
        match stack.layers.get(layer) {
            None => Some("There is no falloff with that number"),
            Some((Falloff::Invert, _)) => Some(INVERT),
            Some(_) => None,
        }
    }

    /// The Falloff menu's Reset Falloff: a button, or with several falloffs
    /// a list of them, since it resets only the chosen one (FRS-13).
    pub(super) fn reset_falloff_entry(&mut self, ui: &mut Ui) {
        let layers = FalloffP::of(&self.editor).map_or(vec![], |stack| stack.layers);
        let mut picked = None;
        if layers.len() < 2 {
            let entry = ui
                .gated(self.reset_falloff_why(0), egui::Button::new(COMMAND))
                .on_hover_text(TIP);
            picked = entry.clicked().then_some(0);
            #[cfg(test)]
            {
                let rects = &mut self.layouts.mode_bar_rects;
                rects.insert(COMMAND.into(), entry.rect);
            }
        } else {
            let list = ui.menu_button(COMMAND, |ui| {
                for (layer, &(falloff, _)) in layers.iter().enumerate() {
                    let name = format!("{}. {}", layer + 1, section_name(falloff));
                    if ui
                        .gated(self.reset_falloff_why(layer), egui::Button::new(name))
                        .on_hover_text(TIP)
                        .clicked()
                    {
                        picked = Some(layer);
                    }
                }
            });
            list.response.on_hover_text("Choose the falloff to reset");
        }
        if let Some(layer) = picked {
            self.reset_falloff_layer(layer);
            ui.close();
        }
    }

    /// Resets falloff `layer` as one falloff edit: one undo step, with the
    /// tool's result following (FRS-14, FRS-15).
    pub(crate) fn reset_falloff_layer(&mut self, layer: usize) {
        if let Some(why) = self.reset_falloff_why(layer) {
            self.status = why.into();
            return;
        }
        let (Some(mut stack), Some(reset)) =
            (FalloffP::of(&self.editor), self.editor.reset_falloff(layer))
        else {
            return;
        };
        stack.layers[layer] = reset;
        if !self.publish_form::<FalloffFields>(stack, vec![]) {
            return;
        }
        if layer == 0 && reset.0.has_handles() {
            // It is placed, so the next press in the view is the tool's.
            self.falloff_draw_armed = false;
        }
        self.status = "Falloff reset".into();
    }
}
