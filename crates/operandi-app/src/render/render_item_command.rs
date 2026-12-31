//! `operandi.render.showItem`: selects the Render item and shows it in
//! Properties, on the tab asked for. A kit's button opens its renderer's
//! own tab with it (docs/guide/src/kits/renderers.md).
use crate::command_handlers::Commands;
use crate::panel_popover::PopPanel;
use crate::panel_registry::PanelKind;
use crate::*;
use operandi_core::command_registry::{self as table, Area, ArgType, Unit};
use operandi_core::command_runtime::CommandState;

pub(crate) const COMMAND: &str = "operandi.render.showItem";

const ARGS: &[table::Arg] = &[table::opt("tab", ArgType::Text, Unit::None, None)];

/// The `tab:` of a line, if it names one.
fn asked_tab(rest: &str) -> Result<Option<String>> {
    let words = operandi_core::command_line::tokens(rest).map_err(str::to_owned)?;
    let bound = operandi_core::command_args::bind(COMMAND, &words, &["tab"])?;
    Ok(bound[0].map(str::to_owned))
}

pub(crate) fn register(r: &mut Commands) {
    r.add_host_command(
        table::script(
            COMMAND,
            Area::Render,
            "Selects the Render item and shows it in Properties, opening the Shader Tree and Properties if they are closed or behind another panel. tab: names the tab to show, as Properties writes it: Frame, Settings ... or one the picked kit renderer adds. Changes nothing in the scene.",
        )
        .args(ARGS)
        .example("operandi.render.showItem tab:Settings")
        .operandi()
        .ui(),
        |a, c| {
            if let Err(e) = a.show_render_item(c.rest) {
                a.refuse(&e);
            }
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));
    // Greyed, with the reason, while the picked renderer has no such tab
    // (UIC-92).
    r.answer(COMMAND, |a, c| {
        let tab = asked_tab(c.rest).and_then(|tab| a.render_item_tab_named(tab.as_deref()));
        CommandState::unless(tab.err().as_deref())
    })
    .unwrap_or_else(|e| panic!("{e}"));
}

impl Operandi {
    /// The Render item's tab called `name`, whatever its capitals.
    fn render_item_tab_named(&self, name: Option<&str>) -> Result<Option<&'static str>> {
        let Some(name) = name else {
            return Ok(None);
        };
        let tabs = self.render_item_tabs();
        let found = tabs.iter().find(|t| t.eq_ignore_ascii_case(name.trim()));
        found.copied().map(Some).ok_or_else(|| {
            let item =
                operandi_core::kit_render::render_item_name(&self.editor.scene.render.renderer);
            format!("{item} has no tab {name}; it has {}", tabs.join(", "))
        })
    }

    fn show_render_item(&mut self, rest: &str) -> Result<()> {
        let tab = asked_tab(rest)?;
        // A half-typed field goes in first, as for a click on the row; when
        // it can't, `confirm_fields` has said why.
        if !self.confirm_fields() {
            return Err(self.status.clone());
        }
        let tab = self.render_item_tab_named(tab.as_deref())?;
        self.select_render_item();
        if let Some(tab) = tab {
            tab.clone_into(&mut self.properties_tab);
        }
        // The Shader Tree last: Properties shows the Render item only while
        // the tree is in front.
        self.bring_to_front(PanelKind::Properties);
        self.bring_to_front(PanelKind::ShaderTree);
        if !self.front_panel(PanelKind::Properties) {
            // They are tabs of one group, so Properties opens beside it.
            self.open_panel_popover(PopPanel::Kind(PanelKind::Properties));
        }
        Ok(())
    }
}
