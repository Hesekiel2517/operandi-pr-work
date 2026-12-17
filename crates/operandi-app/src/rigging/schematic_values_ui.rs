//! Live values on the rig Schematic (node graph 1.8, NG-137): the hover
//! tooltip on a port or a wire, the Values toggle in the toolbar, and the
//! labels it writes beside compact nodes' connected ports.

use eframe::egui::Ui;
use operandi_core::rigging::schematic_pages::{PageId, PageView};
use operandi_core::rigging::schematic_values::{format_value, port_value, shows_values};

use crate::node_canvas::geometry::Hits;
use crate::node_canvas::model::{CanvasModel, PortRef, Side};
use crate::*;

/// A port's live value as a label, read from `posed`.
fn value_text(posed: &operandi_core::Scene, view: &PageView, port: &PortRef) -> Option<String> {
    let output = port.side == Side::Output;
    port_value(
        posed,
        &view.schematic.wires,
        &port.node.0,
        &port.port,
        output,
    )
    .map(format_value)
}

impl Operandi {
    /// Marks the built boxes: pinned nodes (NG-212e), and on a page that
    /// shows values, each port's live value (NG-137).
    pub(super) fn schematic_box_marks(
        &self,
        page: PageId,
        view: &PageView,
        model: &mut CanvasModel,
    ) {
        let pins = super::schematic_pin_ui::pinned_keys(&self.editor.scene, page);
        for b in &mut model.boxes {
            b.look.pinned = pins.contains(&b.id.0);
        }
        let PageId::Saved(ws) = page else {
            return;
        };
        if !shows_values(&self.editor.scene, ws) {
            return;
        }
        let posed = self.editor.posed();
        for b in &mut model.boxes {
            let node = b.id.clone();
            for p in &mut b.ports {
                let port = PortRef {
                    node: node.clone(),
                    port: p.name.clone(),
                    side: p.side,
                };
                p.value = value_text(&posed, view, &port);
            }
        }
    }

    /// The tooltip over a port's dot or a wire: its live value at the
    /// current frame (NG-137). `None` when the pointer is on neither, or
    /// there's no number to show.
    pub(super) fn schematic_value_tip(
        &self,
        hits: &Hits,
        view: &PageView,
        model: &CanvasModel,
    ) -> Option<String> {
        let port = match (&hits.port, &hits.wire) {
            (Some(p), _) => p.clone(),
            (None, Some(id)) => model.wires.iter().find(|w| &w.id == id)?.from.clone(),
            (None, None) => return None,
        };
        let value = value_text(&self.editor.posed(), view, &port)?;
        Some(format!("{} = {value}", port.port))
    }

    /// The toolbar's Values toggle for this page (NG-137).
    pub(super) fn schematic_values_button(
        &mut self,
        ui: &mut Ui,
        page: PageId,
        view: &PageView,
        lines: &mut Vec<String>,
    ) {
        let on = matches!(page, PageId::Saved(ws) if shows_values(&self.editor.scene, ws));
        let tip = "Write each connected port's live value beside it on this page's compact nodes (NG-137)\noperandi.graph.showValues on:toggle";
        if ui
            .selectable_label(on, "Values")
            .on_hover_text(tip)
            .clicked()
        {
            let line = "operandi.graph.showValues workspace:{ws} on:toggle".to_owned();
            self.schematic_on_page(page, view, line, lines);
        }
    }
}
