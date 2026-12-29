//! Kit views in the viewport zones: a kit's `[[view]]` (kit_view.rs) as a
//! zone's content, picked from the zone's strip or its panel menu.
//!
//! While a kit is on, each of its views has a button with its label after
//! the strip's icons (window_pie.rs), and a row in the zone's panel menu
//! (zone_menu.rs). On a view of the view area the button changes that view
//! in place, as the content arrow does.
//!
//! In a zone the view is the same pane as in the view area: a slot of the
//! kind `Kit View <kit>.<view>`. A zone kept with a kit that is off says so
//! until the kit is back.
//!
//! Provisional: the strip shows labels, since a `[[view]]` names no icon.
use crate::window_layout::kit_panel_tab::KitPanelId;
use crate::window_pie::{CONTENTS, Content, Zone};
use crate::*;
use operandi_core::kit_panel;

/// An icon button's side on the strip, and the step to the next one.
const ICON: f32 = 18.;
const STEP: f32 = 20.;
/// Room on each side of a label on its button.
const LABEL_INSET: f32 = 5.;

/// One button of a strip, laid out.
pub(crate) struct StripButton {
    pub content: Content,
    pub rect: Rect,
    pub label: String,
    pub tooltip: String,
    /// The icon's slug; `None` draws the label.
    pub icon: Option<&'static str>,
}

/// The content a slot kind names, when it names a kit view. The kit may be
/// off.
pub(crate) fn content_named(kind: &str) -> Option<Content> {
    kit_panel::view_of_kind(kind.trim())
        .map(|id| Content::KitView(KitPanelId::new(&kit_panel::view_kind(id))))
}

/// The view's id (`<kit>.<view>`) of the kind a content holds.
fn view_id(kind: KitPanelId) -> &'static str {
    kit_panel::view_of_kind(kind.id()).unwrap_or_else(|| kind.id())
}

/// The name people see: the view's label, or its id while its kit is off.
pub(crate) fn label(kind: KitPanelId) -> String {
    let id = view_id(kind);
    kit_panel::kit_view(id).map_or_else(|| id.to_owned(), |v| v.decl.label)
}

/// An error when `content` is a kit view whose kit isn't on.
pub(crate) fn check_on(content: Content) -> Result<()> {
    match content {
        Content::KitView(kind) if kit_panel::kit_view(view_id(kind)).is_none() => {
            Err(format!("No kit view {} (is its kit on?)", view_id(kind)))
        }
        _ => Ok(()),
    }
}

/// The views of the kits that are on: content, label and the kit's name.
fn offered() -> Vec<(Content, String, String)> {
    kit_panel::kit_views()
        .into_iter()
        .filter_map(|v| {
            let content = content_named(&kit_panel::view_kind(&v.id()))?;
            Some((content, v.decl.label, v.kit_name))
        })
        .collect()
}

/// The views of the kits that are on.
pub(crate) fn contents() -> Vec<Content> {
    offered()
        .into_iter()
        .map(|(content, _, _)| content)
        .collect()
}

/// The buttons of `strip` that fit left of `end`: the quick contents'
/// icons, then the kit views' labels. `zone`: `None` on a view.
pub(crate) fn buttons(ui: &Ui, zone: Option<Zone>, strip: Rect, end: f32) -> Vec<StripButton> {
    let icons = CONTENTS
        .into_iter()
        .filter(|(content, _, _)| content.offered_in(zone))
        .map(|(content, name, slug)| (content, name.to_owned(), name.to_owned(), ICON, Some(slug)));
    let kits = offered().into_iter().map(|(content, label, kit)| {
        let text = ui.painter().layout_no_wrap(
            label.clone(),
            crate::typography::standard_font(),
            theme::text(),
        );
        let width = text.size().x + 2. * LABEL_INSET;
        let tooltip = format!("{label}: from the {kit} kit");
        (content, label, tooltip, width, None)
    });
    let mut x = strip.left() + 4.;
    let mut out = Vec::new();
    for (content, label, tooltip, width, icon) in icons.chain(kits) {
        let rect = Rect::from_min_size(pos2(x, strip.top() + 2.), vec2(width, ICON));
        if rect.right() > end {
            break;
        }
        x += width + STEP - ICON;
        out.push(StripButton {
            content,
            rect,
            label,
            tooltip,
            icon,
        });
    }
    out
}

/// The kit views' rows of a zone's panel menu, `lit` marked; returns the
/// one picked this frame.
pub(crate) fn menu_rows(ui: &mut Ui, lit: Option<Content>) -> Option<Content> {
    let views = offered();
    if views.is_empty() {
        return None;
    }
    ui.separator();
    let mut chosen = None;
    for (content, label, kit) in views {
        let row = Button::selectable(lit == Some(content), label);
        let (row, slid) = crate::controls::press_hold::slide_row(ui, |ui| ui.add(row));
        let row = row.on_hover_text(format!("From the {kit} kit"));
        if row.clicked() || slid {
            chosen = Some(content);
        }
    }
    chosen
}
