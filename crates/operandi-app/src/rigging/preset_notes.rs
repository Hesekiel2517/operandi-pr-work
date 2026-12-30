//! The Preset node's lines, "From the user: …" and "Exposed: …" (NG-290,
//! NG-292), wrapped to fit the node.
use super::preset_canvas::{HEADER_H, ROW_H};
use super::preset_values::box_width;
use crate::node_canvas::canvas::BoxFrame;
use crate::node_canvas::schematic_look::PORT_TEXT;
use eframe::egui::{Align2, FontId, vec2};
use operandi_core::rigging::node_rows::name_width;
use operandi_core::tool_preset_graph::PresetNode;

/// The text's size, and its room from the node's sides, in page units.
pub(super) const TEXT: f32 = 11.;
pub(super) const INSET: f32 = 12.;

/// The node's notes as the lines it shows, each as wide as the node takes.
/// A single word wider than that keeps its line.
pub(super) fn lines(n: &PresetNode) -> Vec<String> {
    let room = box_width(n) - 2. * INSET;
    let mut out: Vec<String> = Vec::new();
    for note in &n.notes {
        let mut line = String::new();
        for word in note.split(' ') {
            let longer = format!("{line} {word}");
            if line.is_empty() {
                line = word.to_owned();
            } else if name_width(&longer) <= room {
                line = longer;
            } else {
                out.push(std::mem::replace(&mut line, word.to_owned()));
            }
        }
        out.push(line);
    }
    out
}

/// Draws the notes of `n` in its box, under its ports.
pub(super) fn paint(f: &BoxFrame, n: &PresetNode) {
    let zoom = f.transform.zoom;
    let first = usize::from(n.chain.0 || n.chain.1);
    for (i, line) in lines(n).into_iter().enumerate() {
        let y = HEADER_H + ROW_H * ((first + i) as f32 + 0.5);
        f.painter.text(
            f.rect.min + vec2(INSET, y) * zoom,
            Align2::LEFT_CENTER,
            line,
            FontId::proportional(TEXT * zoom),
            PORT_TEXT,
        );
    }
}
