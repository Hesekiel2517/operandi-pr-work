//! Starting a kit's `[[tool]]`: `tool.set kit.<kit id>.<tool id> on`, and
//! its entry in the Kits menu. `tool.attr` then sets its values like any
//! tool's (`tools/kit_tool_form.rs` lists them).
use super::kit_ui::KitMenu;
use crate::*;
use operandi_core::kit_manifest::{KITS_MENU, MenuDecl};
use operandi_core::kit_tools;
use operandi_kit_host::RunningKit;

/// The menu entries of the kit's tools that none of the `written`
/// `[[menu]]` lines starts: Kits > the kit > the tool.
fn menu_entries(kit: &RunningKit<'_>, written: &[KitMenu]) -> Vec<KitMenu> {
    let tools = kit.tools.iter();
    tools
        .map(|tool| (tool, kit_tools::name(kit.id, &tool.id)))
        .filter(|(_, name)| !written.iter().any(|menu| starts(&menu.decl.command, name)))
        .map(|(tool, name)| KitMenu {
            kit: kit.id.to_owned(),
            decl: MenuDecl {
                path: format!("{KITS_MENU}/{}/{}", plain(kit.name), plain(&tool.label)),
                command: format!("tool.set {name} on"),
                key: None,
                separator_before: false,
            },
            python: false,
        })
        .collect()
}

/// Whether menu line `line` starts the tool `name`.
fn starts(line: &str, name: &str) -> bool {
    let mut words = line.split_whitespace();
    words.next() == Some("tool.set")
        && words.any(|word| {
            word.trim_start_matches("preset:")
                .eq_ignore_ascii_case(name)
        })
}

/// A slash would make one more submenu.
fn plain(text: &str) -> String {
    text.replace('/', " ")
}

impl Operandi {
    /// The Kits menu's entries: the kits' own, then a line for each tool
    /// they don't start.
    pub(crate) fn kit_menu_entries(&self) -> Vec<KitMenu> {
        let written = &self.kit_ui.menus;
        let running = self.kit_pythons.workers.running();
        let tools = running.flat_map(|kit| menu_entries(&kit, written));
        written.iter().cloned().chain(tools).collect()
    }

    /// `tool.set kit.<kit id>.<tool id> on|off|?`.
    pub(crate) fn kit_tool_set(&mut self, name: &str, mode: &str) {
        let Some(tool) = kit_tools::named(name) else {
            self.refuse_line(format!("No kit that is on has a tool {name}"));
            return;
        };
        let live = self.editor.session.live.as_ref().map(|l| l.tool);
        let is_live = live == Some(Tool::Kit(tool));
        match mode.to_ascii_lowercase().as_str() {
            "on" | "1" if is_live => {}
            "on" | "1" => self.activate(Tool::Kit(tool)),
            "off" | "0" if is_live => self.run(Command::Drop),
            "off" | "0" if live.is_none() => self.status = "Ready".into(),
            "off" | "0" => {
                self.refuse_line("Another tool is active; targeted off refused".into());
            }
            "?" => self.status = if is_live { "1" } else { "0" }.into(),
            _ => self.refuse_line("Unsupported tool.set mode; use on, off or ?".into()),
        }
    }

    /// `tool.attr <owner>` names the kit's tool that is on; `Ok` when no
    /// kit's tool is concerned.
    pub(crate) fn kit_tool_owns(&self, owner: &str) -> Result<()> {
        let live = self.editor.session.live.as_ref().map(|l| l.tool);
        match live {
            Some(Tool::Kit(tool)) if tool.info().name.eq_ignore_ascii_case(owner) => Ok(()),
            Some(Tool::Kit(tool)) => Err(format!(
                "{owner} isn't the active tool ({} is)",
                tool.info().name
            )),
            _ if kit_tools::is_name(owner) => Err(format!("Start {owner} first")),
            _ => Ok(()),
        }
    }

    fn refuse_line(&mut self, message: String) {
        self.status.clone_from(&message);
        self.last_failure = Some(message);
    }
}
