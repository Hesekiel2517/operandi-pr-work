//! The Setup set's Rename tab (RENAME.md, REN-01..14): the fields and their
//! buttons. It is the `rename.fields` escape-hatch widget (forms have no
//! text or number field yet); the Utilities under it are plain form
//! buttons. Every button runs a `rename.*` line (UIC-164/165).
use crate::command_handlers::{Commands, on_words};
use crate::form::{Unit, rows};
use crate::unavailable::Gate;
use crate::*;
use operandi_core::command_runtime::CommandState;
use operandi_core::rename_tools::{MAX_NUMBER_LENGTH, NOTHING_SELECTED};
use operandi_core::shader_tree::NodeId;

/// The Utilities section's fold key: closed at the start.
pub(crate) const UTILITIES: &str = "rename-utilities";

const COMMANDS: &[&str] = &[
    "rename.rename",
    "rename.searchAndReplace",
    "rename.addNumericSuffix",
    "rename.addPrefixSuffix",
    "rename.stripCharacters",
    "rename.toLower",
    "rename.toUpper",
    "rename.removeWhitespace",
];

/// The fields, kept while the app runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RenameFields {
    to: String,
    search: String,
    replace: String,
    ignore_case: bool,
    number_separator: String,
    start: i64,
    length: u32,
    text: String,
    text_separator: String,
    count: i64,
}

impl Default for RenameFields {
    fn default() -> Self {
        Self {
            to: String::new(),
            search: String::new(),
            replace: String::new(),
            ignore_case: false,
            number_separator: "_".into(),
            start: 0,
            length: 1,
            text: String::new(),
            text_separator: String::new(),
            count: 1,
        }
    }
}

/// `text` as one word of a command line, whatever is in it: quotes round
/// it, and a quote mark inside goes in braces.
pub(crate) fn word(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "\"{\"}\""))
}

/// The buttons above Utilities.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Press {
    Rename,
    Replace,
    Number,
    Prefix,
    Suffix,
    FromStart,
    FromEnd,
}

impl Press {
    fn label(self) -> &'static str {
        match self {
            Self::Rename => "Rename",
            Self::Replace => "Replace",
            Self::Number => "Add Numeric Suffix",
            Self::Prefix => "Add Prefix",
            Self::Suffix => "Add Suffix",
            Self::FromStart => "Remove from Start",
            Self::FromEnd => "Remove from End",
        }
    }

    fn tip(self) -> &'static str {
        match self {
            Self::Rename => {
                "Give every selected item this name; the later ones get (2), (3) and so on"
            }
            Self::Replace => "Replace the text everywhere it occurs in the selected names",
            Self::Number => "Add a number to each name, counting up in the order you selected them",
            Self::Prefix => "Add the text in front of the selected names",
            Self::Suffix => "Add the text after the selected names",
            Self::FromStart => "Take characters off the start; one always stays",
            Self::FromEnd => "Take characters off the end; one always stays",
        }
    }

    fn line(self, f: &RenameFields) -> String {
        let affix = |side| {
            format!(
                "rename.addPrefixSuffix string:{} separator:{} prefixOrSuffix:{side}",
                word(&f.text),
                word(&f.text_separator)
            )
        };
        match self {
            Self::Rename => format!("rename.rename name:{}", word(&f.to)),
            Self::Replace => format!(
                "rename.searchAndReplace search:{} replace:{} ignoreCase:{}",
                word(&f.search),
                word(&f.replace),
                f.ignore_case
            ),
            Self::Number => format!(
                "rename.addNumericSuffix separator:{} startIndex:{} minimumLength:{}",
                word(&f.number_separator),
                f.start,
                f.length
            ),
            Self::Prefix => affix("prefix"),
            Self::Suffix => affix("suffix"),
            Self::FromStart => format!("rename.stripCharacters startOrEnd:start count:{}", f.count),
            Self::FromEnd => format!("rename.stripCharacters startOrEnd:end count:{}", f.count),
        }
    }
}

/// "3 items", "1 layer".
fn counted(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

impl Operandi {
    /// The picked Shader Tree layers that are still there.
    fn rename_layers(&self) -> Vec<NodeId> {
        let tree = self.editor.scene.render_shader_tree();
        self.shading
            .selected
            .iter()
            .copied()
            .filter(|&id| tree.get(id).is_some())
            .collect()
    }

    /// Why the tab is greyed (REN-03).
    fn rename_unavailable(&self) -> Option<&'static str> {
        if !self.editor.scene.picked_items().is_empty() || !self.rename_layers().is_empty() {
            return None;
        }
        Some(NOTHING_SELECTED)
    }

    /// Runs a `rename.*` line on the selected items and, unless it names
    /// its layers itself, the picked Shader Tree layers (REN-01, REN-02).
    fn run_rename(&mut self, line: &str) {
        let layers = self.rename_layers();
        let names_layers = operandi_core::command_line::tokens(line)
            .is_ok_and(|words| words.iter().any(|w| w.starts_with("layers:")));
        if layers.is_empty() || names_layers {
            self.headless_command(line);
            return;
        }
        let ids: Vec<String> = layers.iter().map(ToString::to_string).collect();
        self.headless_command(&format!("{line} layers:{}", ids.join(",")));
    }

    /// The `rename.fields` widget.
    pub(crate) fn rename_fields(&mut self, ui: &mut Ui) {
        let why = self.rename_unavailable();
        let items = self.editor.scene.picked_items().len();
        let layers = self.rename_layers().len();
        let mut f = std::mem::take(&mut self.rename_tab);
        let mut pressed = None;
        // What a press will change, layers picked in another panel included.
        let parts: Vec<String> = [(items, "item"), (layers, "shader layer")]
            .into_iter()
            .filter(|(n, _)| *n > 0)
            .map(|(n, what)| counted(n, what))
            .collect();
        rows::note(
            ui,
            &match why {
                Some(why) => why.to_owned(),
                None => format!("Renames {}", parts.join(" and ")),
            },
        );
        let mut buttons = |ui: &mut Ui, rects: &mut Vec<(&'static str, Rect)>, list: &[Press]| {
            for &press in list {
                ui.gated_ui(why, |ui| {
                    let r = rows::button(ui, press.label()).on_hover_text(press.tip());
                    rects.push((press.label(), r.rect));
                    if r.clicked() {
                        pressed = Some(press);
                    }
                });
            }
        };
        let mut rects = Vec::new();
        rows::text_d(
            ui,
            "Rename To",
            &mut f.to,
            "",
            "The new name of the selected items",
        );
        buttons(ui, &mut rects, &[Press::Rename]);
        ui.separator();
        let tip = "The text to look for, as typed; empty changes nothing";
        rows::text_d(ui, "Search For", &mut f.search, "", tip);
        let tip = "What to put there; empty takes the text out";
        rows::text_d(ui, "Replace With", &mut f.replace, "", tip);
        let tip = "Capital and small letters count as the same";
        rows::check_d(ui, "Ignore Case", &mut f.ignore_case, false, tip);
        buttons(ui, &mut rects, &[Press::Replace]);
        ui.separator();
        let d = RenameFields::default();
        rows::scope(ui, "rename-number", |ui| {
            let tip = "Goes between the name and the number";
            rows::text_d(
                ui,
                "Separator",
                &mut f.number_separator,
                &d.number_separator,
                tip,
            );
            let tip = "The first number; below 0 counts from 0";
            let range = i32::MIN as i64..=i32::MAX as i64;
            rows::number_d(
                ui,
                "Start Number",
                &mut f.start,
                0,
                Unit::Count,
                range.clone(),
                tip,
            );
            let tip = "Shorter numbers get zeros in front: 3 gives 001";
            let digits = 0..=MAX_NUMBER_LENGTH;
            rows::number_d(
                ui,
                "Number Length",
                &mut f.length,
                1,
                Unit::Count,
                digits,
                tip,
            );
            buttons(ui, &mut rects, &[Press::Number]);
        });
        ui.separator();
        rows::scope(ui, "rename-text", |ui| {
            rows::text_d(ui, "String", &mut f.text, "", "The text to add");
            let tip = "Goes between the text and the name";
            rows::text_d(ui, "Separator", &mut f.text_separator, "", tip);
            buttons(ui, &mut rects, &[Press::Prefix, Press::Suffix]);
        });
        ui.separator();
        let tip = "How many characters to take off";
        let range = i32::MIN as i64..=i32::MAX as i64;
        rows::number_d(ui, "Count", &mut f.count, 1, Unit::Count, range, tip);
        buttons(ui, &mut rects, &[Press::FromStart, Press::FromEnd]);
        for (label, rect) in rects {
            self.toolbox_rects.insert(label.into(), rect);
        }
        let line = pressed.map(|p| p.line(&f));
        self.rename_tab = f;
        if let Some(line) = line {
            self.execute(&line);
        }
    }
}

pub(crate) fn register(r: &mut Commands) {
    on_words(r, COMMANDS, |a, c| a.run_rename(c.line));
    for name in COMMANDS {
        r.answer(name, |a, _| CommandState::unless(a.rename_unavailable()))
            .unwrap_or_else(|e| panic!("{e}"));
    }
}

#[cfg(test)]
#[path = "rename_tab_tests.rs"]
mod tests;
