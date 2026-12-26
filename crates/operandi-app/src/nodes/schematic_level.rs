//! What every level of the Schematic panel shares (node graph plan 3.6,
//! #2548; spec page 04, NG-140 onwards): its canvas state and view, its
//! selection, the pointer, Fit All / Fit Selected and the zoom, and the
//! Fit group of the toolbar.
//!
//! A level (a tool preset, and in later steps a Mesh Stack and a
//! material) keeps one [`LevelShell`] and supplies the rest: its model,
//! its menus, and how the canvas's events become its commands. The rig's
//! page keeps its own state for now; it moves onto this as the shared
//! layer grows (selection tools, notes, minimap, value cells).

use crate::node_canvas::canvas::{CanvasInput, CanvasOutput, show_fitting};
use crate::node_canvas::gesture::CanvasState;
use crate::node_canvas::model::CanvasModel;
use crate::node_canvas::style::CanvasStyle;
use crate::node_canvas::view::CanvasView;
use crate::nodes::schematic_bar_widgets::{BarGlyph, bar_icon, bar_label};
use eframe::egui::{Pos2, Rect, Ui};
use std::collections::BTreeSet;

/// One level's shared state, parked with its Schematic panel.
#[derive(Default)]
pub(crate) struct LevelShell {
    pub(crate) canvas: CanvasState,
    pub(crate) view: CanvasView,
    /// Selected nodes, by key.
    pub(crate) selected: BTreeSet<String>,
    /// Selected wires, by the level's wire id (NG-456).
    pub(crate) selected_wires: BTreeSet<String>,
    /// The pointer on screen this frame: where a menu opens.
    pub(crate) pointer: Pos2,
    /// The pointer on the page this frame: where Tab adds (NG-457).
    pub(crate) pointer_page: Pos2,
    /// The next fit frames only the selected nodes (Fit Selected).
    fit_selected: bool,
}

/// What the toolbar's Fit group says on a level: the disabled Fit
/// Selected's reason and its tooltip.
pub(crate) struct FitWords {
    pub(crate) select_first: &'static str,
    pub(crate) fit_selected: &'static str,
}

impl LevelShell {
    /// Fit All or Fit Selected on the next frame (NG-151, NG-152).
    pub(crate) fn fit(&mut self, selected: bool) {
        self.view.fitted = false;
        self.fit_selected = selected && !self.selected.is_empty();
    }

    /// The view's zoom, 1 at 100%.
    pub(crate) fn zoom(&self) -> f32 {
        self.view.zoom
    }

    /// Back to 100%, keeping the pan.
    pub(crate) fn zoom_reset(&mut self) {
        self.view.zoom = 1.;
    }

    /// The one selected node, when exactly one is.
    pub(crate) fn single(&self) -> Option<&str> {
        let mut it = self.selected.iter();
        match (it.next(), it.next()) {
            (Some(k), None) => Some(k),
            _ => None,
        }
    }

    /// Selects `node` alone (or nothing), and `wire` alone (or nothing).
    pub(crate) fn select_only(&mut self, node: Option<String>, wire: Option<String>) {
        self.selected = node.into_iter().collect();
        self.selected_wires = wire.into_iter().collect();
    }

    /// Draws `input` on the canvas, fitting first when a fit is due, and
    /// notes where the pointer is.
    pub(crate) fn show(&mut self, ui: &mut Ui, input: &CanvasInput) -> CanvasOutput {
        let only = std::mem::take(&mut self.fit_selected).then_some(&self.selected);
        let fit = (!self.view.fitted).then(|| fit_bounds(input.model, only));
        let out = show_fitting(ui, &mut self.canvas, &mut self.view, input, fit);
        self.view.fitted = true;
        if let Some(p) = ui.ctx().pointer_latest_pos() {
            self.pointer = p;
            self.pointer_page = out.transform.to_page(p);
        }
        out
    }

    /// The toolbar's Fit group: Fit All, Fit Selected and the zoom.
    pub(crate) fn bar_frame(&mut self, ui: &mut Ui, words: &FitWords) {
        bar_label(ui, "Fit");
        let all = "Fit All: frame every node (Frame All)";
        if bar_icon(ui, BarGlyph::FitAll, false, None, all).clicked() {
            self.fit(false);
        }
        let why = self.selected.is_empty().then_some(words.select_first);
        if bar_icon(ui, BarGlyph::FitSelected, false, why, words.fit_selected).clicked() {
            self.fit(true);
        }
        if crate::nodes::schematic_toolbar::toolbar_zoom(ui, self.zoom()) {
            self.zoom_reset();
        }
    }
}

/// A level's look on the canvas: `base` (the rig's), with the panel's
/// wire spread; only the box under the pointer moves, since its place is
/// what a level saves.
pub(crate) fn level_style(base: CanvasStyle, wire_spread: f32) -> CanvasStyle {
    let mut style = base;
    style.wire_spread = wire_spread;
    style.group_moves = false;
    style
}

/// The page area Fit frames: every node, or only those in `only`.
pub(crate) fn fit_bounds(model: &CanvasModel, only: Option<&BTreeSet<String>>) -> Rect {
    let bounds = model.page_bounds(|b| only.is_none_or(|keys| keys.contains(&b.id.0)));
    if bounds.is_negative() {
        Rect::from_min_max(Pos2::ZERO, Pos2::ZERO)
    } else {
        bounds
    }
}
