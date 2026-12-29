//! What a viewport zone can show (#1454): any panel, as a normal viewport,
//! picked from one list that two places open.
//!
//! - **The zone's own panel menu**: the ⏷ button at the right end of the
//!   zone's content strip (window_pie.rs). While the zone shows a panel
//!   that isn't one of the strip's quick icons, its name sits beside the
//!   button.
//! - **The zone's toggle**: the top bar's zone buttons (zone_toggles.rs)
//!   sit outside the zone, so they also work while it is shut. They are
//!   pop-up buttons (UIC-25): a click still opens and closes the zone;
//!   the corner triangle, a right-click or press-and-hold opens the list.
//!
//! The list: the strip's quick contents first (the zone's presets, with
//! their icons, to get back to a usual content fast), then the views of the
//! kits that are on (zone_kit_views.rs), then All Panels with
//! every registered panel by the "+" menu's categories (UIC-156). The
//! content on show (or, for a shut zone, the one it opens with) is lit. A
//! pick runs the zone's line, `operandi.layout.zone zone:<word>
//! show:{<name>}`, so it opens the zone with that content.
//!
//! Provisional: Modo-style Custom presets (a user's own saved zone
//! contents) are not offered yet.
use crate::panel_registry::{Category, PanelKind, REGISTRY, panel_type};
use crate::window_pie::{CONTENTS, Content, STRIP, ZONE, Zone};
use crate::*;
use operandi_layout::Pane;

/// The strip's panel menu button's width.
const MENU_BUTTON: f32 = 18.;
/// Room kept between a shown panel's name and the menu button.
const NAME_GAP: f32 = 4.;

/// The left edge of the panel menu button on `strip`, less a gap: where
/// the strip's buttons end when no name sits beside it.
pub(crate) fn menu_left(strip: Rect) -> f32 {
    strip.right() - MENU_BUTTON - 4. - NAME_GAP
}

/// The zone line that shows `content` in `zone` (and opens it).
pub(crate) fn show_line(zone: Zone, content: Content) -> String {
    format!("{ZONE} {}", show_args(zone, content))
}

/// [`show_line`]'s arguments.
pub(crate) fn show_args(zone: Zone, content: Content) -> String {
    format!("zone:{} show:{{{}}}", zone.word(), content.name())
}

/// Every panel the list offers under All Panels, by category: (category,
/// contents). The 3D and UV View sit under 3D Views, as in the "+" menu;
/// `kits` are the panels of the kits that are on and `views` their views,
/// both in Utilities (UIC-156 fixes the categories).
pub(crate) fn all_panels(kits: &[PanelKind], views: &[Content]) -> Vec<(Category, Vec<Content>)> {
    Category::ALL
        .iter()
        .map(|&c| {
            let mut contents: Vec<Content> = if c == Category::Views3d {
                vec![Content::View3d, Content::Uv]
            } else {
                Vec::new()
            };
            contents.extend(
                REGISTRY
                    .iter()
                    .chain(kits.iter().map(|&k| panel_type(k)))
                    .filter(|t| t.category == c)
                    .map(|t| Content::Panel(t.kind)),
            );
            if c == Category::Utilities {
                contents.extend(views);
            }
            (c, contents)
        })
        .filter(|(_, contents)| !contents.is_empty())
        .collect()
}

impl Operandi {
    /// The list of contents for `zone`, `lit` marked; returns the one
    /// picked this frame.
    pub(crate) fn zone_content_list(
        &mut self,
        ui: &mut Ui,
        zone: Zone,
        lit: Option<Content>,
    ) -> Option<Content> {
        self.menu_owned_input = true;
        let mut chosen = None;
        ui.label(RichText::new(zone.title()).strong());
        for (content, name, slug) in CONTENTS {
            if !content.offered_in(Some(zone)) {
                continue;
            }
            let on = lit == Some(content);
            let button = match crate::icons::Icon::from_slug(slug) {
                Some(icon) => crate::icons::button(ui, icon, name).selected(on),
                None => Button::selectable(on, name),
            };
            let (row, slid) = crate::controls::press_hold::slide_row(ui, |ui| ui.add(button));
            if row.clicked() || slid {
                chosen = Some(content);
            }
        }
        if let Some(view) = crate::window_layout::zone_kit_views::menu_rows(ui, lit) {
            chosen = Some(view);
        }
        ui.separator();
        let kits = self.kit_panel_kinds();
        let views = crate::window_layout::zone_kit_views::contents();
        ui.menu_button("All Panels", |ui| {
            for (category, contents) in all_panels(&kits, &views) {
                ui.menu_button(category.label(), |ui| {
                    for content in contents {
                        let on = lit == Some(content);
                        if ui.add(Button::selectable(on, content.label())).clicked() {
                            chosen = Some(content);
                        }
                    }
                });
            }
        });
        if chosen.is_some() {
            ui.close();
        }
        chosen
    }

    /// The right end of the strip of a panel in a view's place
    /// (view_panels.rs): the content arrow and, when no icon has it, the
    /// panel's name; returns where the quick icons must end.
    pub(crate) fn view_strip_menu(
        &mut self,
        ui: &mut Ui,
        key: u32,
        strip: Rect,
        current: Option<Content>,
    ) -> f32 {
        let arrow = Rect::from_min_size(
            pos2(strip.right() - MENU_BUTTON - 4., strip.top() + 2.),
            vec2(MENU_BUTTON, STRIP - 4.),
        );
        self.content_arrow(ui, key, arrow);
        let unnamed = current.filter(|c| !c.quick());
        strip_name(ui, strip, arrow.left() - NAME_GAP, unnamed)
    }

    /// The panel menu at the right end of `zone`'s strip (and the name of
    /// what it shows when `name_it`: no button of the strip has it); returns where the quick icons
    /// must end.
    pub(crate) fn zone_strip_menu(
        &mut self,
        ui: &mut Ui,
        pane: Pane,
        zone: Zone,
        strip: Rect,
        current: Option<Content>,
        name_it: bool,
    ) -> f32 {
        let button = Rect::from_min_size(
            pos2(strip.right() - MENU_BUTTON - 4., strip.top() + 2.),
            vec2(MENU_BUTTON, STRIP - 4.),
        );
        let id = Id::new(("zone-strip-menu", pane));
        let response = ui
            .interact(button, id, Sense::click())
            .on_hover_text(format!("{}: show any panel", zone.title()));
        if response.hovered() {
            ui.painter().rect_filled(button, 3., theme::hover());
        }
        paint_down_triangle(ui, button.center());
        #[cfg(test)]
        self.window_pie.menus.insert(zone, button);
        let end = strip_name(
            ui,
            strip,
            button.left() - NAME_GAP,
            current.filter(|c| name_it && !c.quick()),
        );
        let chosen = egui::Popup::menu(&response)
            .id(id.with("popup"))
            .show(|ui| self.zone_content_list(ui, zone, current))
            .and_then(|r| r.inner);
        if let Some(content) = chosen.filter(|c| Some(*c) != current) {
            self.window_pie.queue(show_line(zone, content));
        }
        end
    }
}

/// Write the name of `content` on `strip`, ending at `end`; returns where
/// the strip's buttons must end.
fn strip_name(ui: &Ui, strip: Rect, end: f32, content: Option<Content>) -> f32 {
    let Some(content) = content else {
        return end;
    };
    let galley = ui.painter().layout_no_wrap(
        content.label(),
        crate::typography::standard_font(),
        crate::theme::on_orange(),
    );
    let at = pos2(
        end - galley.size().x,
        strip.center().y - galley.size().y / 2.,
    );
    ui.painter().galley(at, galley, crate::theme::on_orange());
    at.x - NAME_GAP
}

/// A small ▾ centred on `at`.
pub(crate) fn paint_down_triangle(ui: &Ui, at: Pos2) {
    ui.painter().add(Shape::convex_polygon(
        vec![
            at + vec2(-3.5, -2.),
            at + vec2(3.5, -2.),
            at + vec2(0., 2.5),
        ],
        theme::text(),
        Stroke::NONE,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_panels_holds_every_registered_panel_and_the_views_once() {
        let all: Vec<Content> = all_panels(&[], &[])
            .into_iter()
            .flat_map(|(_, c)| c)
            .collect();
        for t in REGISTRY {
            let n = all.iter().filter(|&&c| c == Content::Panel(t.kind)).count();
            assert_eq!(n, 1, "{}", t.name);
        }
        assert!(all.contains(&Content::View3d) && all.contains(&Content::Uv));
        assert_eq!(all.len(), REGISTRY.len() + 2);
    }

    #[test]
    fn every_panel_is_named_back_to_itself() {
        for (_, contents) in all_panels(&[], &[]) {
            for content in contents {
                assert_eq!(Content::named(content.name()), Some(content));
                let line = show_line(Zone::Lower, content);
                assert!(
                    line.ends_with(&format!("show:{{{}}}", content.name())),
                    "{line}"
                );
            }
        }
    }
}
