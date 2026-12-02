//! Reordering the tool tabs by dragging them along the strip (TMB-41,
//! GitHub #208). The order is kept per tool set, app-wide, in the layouts'
//! state file; a tab the saved order doesn't name (a new one, or one a
//! switch brings in) takes its built-in place at the end. A plain click
//! still opens a tab; Reset Tab Order in a tab's menu brings back the
//! built-in order.
use crate::toolbox::{Category, ToolSet};
use crate::*;

/// How far a press must move along the strip before it is a drag rather
/// than a click (egui's own threshold is smaller, and a click that wanders
/// a little shouldn't move a tab).
const DRAG_START: f32 = 6.;
/// The insertion line's thickness while a tab is dragged.
const MARK_WIDTH: f32 = 2.;

/// The set's tabs in `order`'s order, then any `order` leaves out in their
/// built-in order. Names `order` has that the set lacks are skipped.
pub(crate) fn arranged(built_in: &[Category], order: &[String]) -> Vec<Category> {
    let mut out: Vec<Category> = order
        .iter()
        .filter_map(|name| Category::named(name))
        .filter(|tab| built_in.contains(tab))
        .collect();
    out.dedup();
    for &tab in built_in {
        if !out.contains(&tab) {
            out.push(tab);
        }
    }
    out
}

impl Operandi {
    /// The current set's tabs in the order the strip shows them.
    pub(crate) fn ordered_tabs(&self) -> Vec<Category> {
        let set = self.layouts.tool_set;
        let order = self.layouts.tab_order.get(set.label());
        arranged(&set.tabs(), order.map_or(&[][..], Vec::as_slice))
    }

    /// Move `tab` to `index` in the current set's order and keep it.
    pub(crate) fn move_tool_tab(&mut self, tab: Category, index: usize) {
        let mut order = self.ordered_tabs();
        let Some(from) = order.iter().position(|&t| t == tab) else {
            return;
        };
        order.remove(from);
        order.insert(index.min(order.len()), tab);
        self.save_tab_order(self.layouts.tool_set, &order);
    }

    /// Reset Tab Order: the current set's built-in order again.
    pub(crate) fn reset_tool_tab_order(&mut self) {
        let set = self.layouts.tool_set;
        self.layouts.tab_order.remove(set.label());
        self.write_layouts_state();
        self.status = format!("{} tabs back in their built-in order", set.label());
    }

    fn save_tab_order(&mut self, set: ToolSet, order: &[Category]) {
        if order == set.tabs().as_slice() {
            self.layouts.tab_order.remove(set.label());
        } else {
            let names = order.iter().map(|t| t.label().to_owned()).collect();
            self.layouts.tab_order.insert(set.label().to_owned(), names);
        }
        self.write_layouts_state();
    }

    /// A tab's drag along the strip (TMB-41) and its menu. While dragging,
    /// a line marks where it will land; letting go moves it there.
    pub(crate) fn tool_tab_drag(&mut self, ui: &Ui, category: Category, response: &Response) {
        response.context_menu(|ui| {
            self.menu_owned_input = true;
            if ui.button("Reset Tab Order").clicked() {
                self.reset_tool_tab_order();
                ui.close();
            }
        });
        let moved = response.drag_delta().length().max(
            ui.input(|i| i.pointer.press_origin().zip(i.pointer.interact_pos()))
                .map_or(0., |(a, b)| a.distance(b)),
        );
        if response.dragged() && moved >= DRAG_START {
            self.toolbar.tab_drag = Some(category);
        }
        if self.toolbar.tab_drag == Some(category) && response.drag_stopped() {
            self.toolbar.tab_drop = true;
        }
    }

    /// After every tab of the strip is drawn (so the tabs below the dragged
    /// one have their places too): the insertion line, and on release the
    /// move. `x` is the strip's width.
    pub(crate) fn finish_tool_tab_drag(&mut self, ui: &Ui, x: egui::Rangef) {
        let Some(category) = self.toolbar.tab_drag else {
            return;
        };
        let Some(at) = ui.input(|i| i.pointer.interact_pos()) else {
            return;
        };
        let index = self.tab_drop_index(category, at.y);
        if std::mem::take(&mut self.toolbar.tab_drop) {
            self.toolbar.tab_drag = None;
            self.move_tool_tab(category, index);
            return;
        }
        // Over its own place the drop changes nothing, so no line
        // (Sylvain, 2026-12-03): it shows only where the tab would move.
        let stays = self.ordered_tabs().iter().position(|&t| t == category) == Some(index);
        if !stays && let Some(y) = self.tab_drop_line(category, index) {
            let line = Stroke::new(MARK_WIDTH, theme::workspace::drop_indicator());
            ui.painter().hline(x, y, line);
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }

    /// Where a dragged tab lands for the pointer at `y`: among the other
    /// tabs, before the first whose middle is below the pointer.
    fn tab_drop_index(&self, dragged: Category, y: f32) -> usize {
        self.ordered_tabs()
            .into_iter()
            .filter(|&t| t != dragged)
            .filter_map(|t| self.tab_hit_rect(t))
            .take_while(|r| r.center().y < y)
            .count()
    }

    /// The insertion line's height for `index` (between two tabs, or at
    /// either end of the strip).
    fn tab_drop_line(&self, dragged: Category, index: usize) -> Option<f32> {
        let others: Vec<Rect> = self
            .ordered_tabs()
            .into_iter()
            .filter(|&t| t != dragged)
            .filter_map(|t| self.tab_hit_rect(t))
            .collect();
        match (
            index.checked_sub(1).and_then(|i| others.get(i)),
            others.get(index),
        ) {
            (Some(above), Some(below)) => Some((above.bottom() + below.top()) / 2.),
            (Some(above), None) => Some(above.bottom()),
            (None, Some(below)) => Some(below.top()),
            (None, None) => None,
        }
    }

    fn tab_hit_rect(&self, tab: Category) -> Option<Rect> {
        let label = self.category_tab_label(tab);
        self.toolbox_rects
            .get(&format!("Category {label}"))
            .copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_order_leads_and_missing_tabs_follow_in_built_in_order() {
        let built_in = [Category::Create, Category::Select, Category::Deform];
        let order = ["Deform".to_owned(), "Nope".to_owned(), "Create".to_owned()];
        assert_eq!(
            arranged(&built_in, &order),
            [Category::Deform, Category::Create, Category::Select]
        );
        assert_eq!(arranged(&built_in, &[]), built_in);
    }
}
