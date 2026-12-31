//! Any panel in the view area (UIC-193, LAY-73): the content arrow of a
//! view, or its strip, can put a panel such as Properties or the Schematic
//! in the view's place.
//!
//! The panel is a dock tab whose slot says it stands in the view area
//! ([`VIEW_AREA_KEY`]), so layouts save it where it is. It counts as a view
//! for the viewport zones, and its strip (window_pie.rs) is always there:
//! it takes the place of the panel's header, and ends in the content arrow.
//!
//! A panel shows in one place at a time. Picked here it leaves the zone,
//! view or dock it was in; a side column's tab goes back to its column once
//! the view shows something else. Closing it brings back a 3D view.
//!
//! Provisional: only in the main window, and a panel's own place doesn't
//! split (split first, then pick).
use crate::floating::Panel;
use crate::panel_registry::{self, PanelKind};
use crate::window_pie::{Content, ZONE, Zone};
use crate::*;
use operandi_layout::{Layout, Pane, Slot, VIEW_3D};
use serde::{Deserialize, Serialize};

/// The key in a dock tab's slot settings saying it stands in the view area.
const VIEW_AREA_KEY: &str = "viewArea";
/// The key beside it for the side column's tab the panel came from.
const HOME_KEY: &str = "home";

/// A side column's tab as a layout file has it: the upper or lower group,
/// the group's tabs by name before any left, and whether it was in front.
#[derive(Serialize, Deserialize)]
struct Home {
    upper: bool,
    order: Vec<String>,
    front: bool,
}

/// Whether `pane` is a panel standing in the view area of `layout`.
pub(crate) fn in_view_area(layout: &Layout, pane: Pane) -> bool {
    view_area_key(layout, pane).is_some()
}

/// The key of a panel standing in the view area.
pub(crate) fn view_area_key(layout: &Layout, pane: Pane) -> Option<u32> {
    let Pane::DockTab(key) = pane else {
        return None;
    };
    let slot = layout.dock_tabs.get(&key)?;
    slot.settings.get(VIEW_AREA_KEY)?.as_bool()?.then_some(key)
}

/// The view-area slot with this key: a view, an empty panel or a panel.
pub(crate) fn pane_of_slot(layout: &Layout, key: u32) -> Option<Pane> {
    layout.pane_with_key(key).or_else(|| {
        let pane = Pane::DockTab(key);
        (in_view_area(layout, pane) && layout.panes().contains(&pane)).then_some(pane)
    })
}

impl Operandi {
    /// The panels standing in the view area.
    pub(crate) fn view_area_panels(&self) -> Vec<Content> {
        self.views
            .dock_tabs
            .keys()
            .map(|&key| Pane::DockTab(key))
            .filter(|&pane| in_view_area(&self.views, pane))
            .filter_map(|pane| Self::pane_content(&self.views, pane))
            .collect()
    }

    /// Put panel `kind` in the place of the view-area slot `pane`.
    pub(crate) fn show_panel_in_view(&mut self, pane: Pane, kind: PanelKind) -> Result<()> {
        let content = Content::Panel(kind);
        if !content.offered_in(None) {
            return Err(format!(
                "{} opens in the Lower Viewport, not in a view",
                content.label()
            ));
        }
        if self.views.window_of(pane).is_some() {
            return Err("A panel takes a view's place in the main window only".into());
        }
        if Self::pane_content(&self.views, pane) == Some(content) {
            return Ok(());
        }
        self.leave_present_place(kind)?;
        self.take_from_side_column(kind)?;
        // What the slot showed until now goes home first, so a side
        // column's tab isn't lost with it.
        let old = if in_view_area(&self.views, pane) {
            self.show_slot_in(pane, &Slot::new(operandi_layout::EMPTY), None)?
        } else {
            pane
        };
        let mut next = self.views.clone();
        self.attach_dock_columns(&mut next)?;
        let key = next.new_viewport_key();
        let mut slot = Slot::new(panel_registry::panel_type(kind).name);
        slot.settings = serde_json::json!({ VIEW_AREA_KEY: true });
        next.replace(old, Pane::DockTab(key))?;
        next.dock_tabs.insert(key, slot);
        if let Some(gone) = old.key() {
            next.missing.remove(&gone);
            self.uv_views.remove(&gone);
            self.layouts.piece_of.remove(&gone);
        }
        self.install_dock_tree(next);
        self.forget_unlisted_views();
        if self.views.views().is_empty() {
            // No view is left to be the active one: lines without panel:
            // act on this slot, as on an empty panel.
            self.active_view = key;
        }
        if kind == PanelKind::Schematic {
            self.schematic.open = false;
        }
        self.status = format!("The panel shows {}", content.label());
        Ok(())
    }

    /// `kind` leaves the zone, view or dock it is in now.
    fn leave_present_place(&mut self, kind: PanelKind) -> Result<()> {
        for zone in Zone::BUILD {
            let shown = self
                .zone_pane(zone)
                .and_then(|p| Self::pane_content(&self.views, p));
            if shown == Some(Content::Panel(kind)) {
                self.zone_command(&format!("zone:{} on:false", zone.word()))?;
                debug_assert!(self.zone_pane(zone).is_none(), "{ZONE} closed it");
            }
        }
        if self.registry_dock_pane(kind).is_some() {
            self.close_registry_panel(kind)?;
        }
        Ok(())
    }

    /// `layout`'s panels in the view area with the side column's tab each
    /// one came from, for the layout's file. The file can't have the panel
    /// in its column as well: a panel is in it once.
    pub(crate) fn write_view_panel_homes(&self, layout: &mut Layout) {
        for slot in layout.dock_tabs.values_mut() {
            if slot.settings.get(VIEW_AREA_KEY).is_none() {
                continue;
            }
            let Some((row, order, front)) = crate::layouts::kind_named(&slot.kind)
                .and_then(|kind| self.window_pie.homes.from.get(&kind))
            else {
                continue;
            };
            let home = Home {
                upper: *row == Panel::Items,
                order: order
                    .iter()
                    .map(|&k| panel_registry::panel_type(k).name.to_owned())
                    .collect(),
                front: *front,
            };
            slot.settings[HOME_KEY] = serde_json::json!(home);
        }
    }

    /// A layout just opened: its view-area panels' ways back to their
    /// columns, as its file has them.
    pub(crate) fn read_view_panel_homes(&mut self) {
        for slot in self.views.dock_tabs.values() {
            let home = slot.settings.get(HOME_KEY).cloned();
            let (Some(kind), Some(Ok(home))) = (
                crate::layouts::kind_named(&slot.kind),
                home.map(serde_json::from_value::<Home>),
            ) else {
                continue;
            };
            let row = if home.upper {
                Panel::Items
            } else {
                Panel::Properties
            };
            let order = home.order.iter();
            let order = order.filter_map(|name| crate::layouts::kind_named(name));
            self.window_pie
                .homes
                .from
                .entry(kind)
                .or_insert_with(|| (row, order.collect(), home.front));
        }
    }

    /// Close the panel in the view-area slot `pane`: a 3D view comes back.
    pub(crate) fn close_panel_in_view(&mut self, pane: Pane) -> Result<()> {
        self.show_slot_in(pane, &Slot::new(VIEW_3D), None)
            .map(|_| ())
    }

    /// The dock tab of a panel that stood in the view area is gone from the
    /// tree: forget it, and send a side column's tab back.
    pub(crate) fn forget_panel_in_view(&mut self, key: u32) {
        let Some(slot) = self.views.dock_tabs.remove(&key) else {
            return;
        };
        let Some(kind) = crate::layouts::kind_named(&slot.kind) else {
            return;
        };
        self.give_back_to_side_column(kind);
        if kind == PanelKind::Preview && self.preview.open {
            self.close_preview();
        }
    }
}
