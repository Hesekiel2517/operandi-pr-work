//! Reading the reference app's key map files (input-map spec 2026-12-04,
//! G9; format spec KEYMAP-IMPORT-FORMAT KF-01..44, behaviour only).
//!
//! The file is XML; only its `InputRemapping` sections count (KF-02).
//! Each entry names a panel map, a context and tool state, a region and a
//! key combo, and either the command line the combo runs (a "Region"
//! entry) or a mouse action (an "Event" entry). Entries become Operandi
//! [`Binding`]s where Operandi has the same thing; everything else is
//! skipped and listed in the report with its reason, never bound broken
//! (KF-30, KF-42).
//!
//! The user's own file holds only their changes, so the import is a diff
//! laid over the keys being edited (KF-40): an entry adds its key, and an
//! entry mapped to "(none)" takes away the key with that chord where the
//! scopes meet. An added key wins a clash with an equally specific one,
//! which is taken away and named in the report (KF-41).
use crate::input_devices::input;
use crate::input_devices::keymap::{Binding, MODES, Panel, Scope, When};
use crate::input_devices::keymap_file::Keys;
use crate::settings::input_map_editor::chord_text;
use eframe::egui::{Key, Modifiers};
use operandi_core::Mode;
use operandi_core::command_registry::{self as registry, tool_phrase};

/// The section of the file that holds key and mouse bindings (KF-02).
const SECTION: &str = "InputRemapping";

/// Why an entry wasn't imported (KF-42's groups).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Skip {
    /// A panel Operandi doesn't have a key map for yet (named).
    NoPanel(String),
    /// A mouse button binding or mouse action: not remappable yet.
    Mouse,
    /// A key Operandi has no name for yet (KF-Q2).
    UnmappedKey,
    /// A spot inside a panel Operandi doesn't tell apart yet.
    Region,
    /// A key that belongs to one layout (KF-12): not imported yet.
    Layout,
    /// A tool Operandi doesn't have.
    UnknownTool,
    /// A command Operandi doesn't have, or arguments it can't take.
    UnknownCommand,
    /// A script, form, pie, window or conditional command (KF-32).
    ScriptOrForm,
    /// An entry that doesn't follow the format.
    Unreadable,
}

impl Skip {
    /// The report's heading for the group.
    pub fn heading(&self) -> String {
        match self {
            Self::NoPanel(map) => format!("No such panel in Operandi yet ({map})"),
            Self::Mouse => "Mouse buttons and actions (not remappable yet)".into(),
            Self::UnmappedKey => "Keys Operandi can't name yet".into(),
            Self::Region => "Keys for one spot in a panel (not yet)".into(),
            Self::Layout => "Keys for one layout (not yet)".into(),
            Self::UnknownTool => "Tools Operandi doesn't have".into(),
            Self::UnknownCommand => "Commands Operandi doesn't have".into(),
            Self::ScriptOrForm => "Scripts, forms, pies and windows".into(),
            Self::Unreadable => "Entries that couldn't be read".into(),
        }
    }
}

/// What one entry of the file asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// Add this key.
    Bind(Binding),
    /// Take away the key with this chord where `scope` meets it.
    Remove { chord: String, scope: Scope },
    /// Nothing, and say why (None: an internal entry, left out quietly).
    Skip(Option<Skip>),
}

/// One `<hash>` element of the section: its kind, key attribute and text.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub kind: String,
    pub key: String,
    pub text: String,
}

impl Entry {
    /// The entry as one line for the report.
    pub fn line(&self) -> String {
        format!("{} {} = {}", self.kind, self.key, self.text)
    }
}

/// Every binding entry in the file's key map sections, or why the file
/// can't be read.
pub fn entries(text: &str) -> Result<Vec<Entry>, String> {
    let doc = roxmltree::Document::parse(text).map_err(|_| "it isn't a key map file")?;
    let sections: Vec<_> = doc
        .descendants()
        .filter(|n| n.has_tag_name("atom") && n.attribute("type") == Some(SECTION))
        .collect();
    if sections.is_empty() {
        return Err("it has no key map section".into());
    }
    Ok(sections
        .into_iter()
        .flat_map(|s| s.children().filter(|n| n.has_tag_name("hash")))
        .map(|n| Entry {
            kind: n.attribute("type").unwrap_or_default().to_owned(),
            key: n.attribute("key").unwrap_or_default().to_owned(),
            text: n.text().unwrap_or_default().trim().to_owned(),
        })
        .collect())
}

/// Whether `text` looks like the reference's XML rather than Operandi's
/// JSON.
pub fn looks_like(text: &[u8]) -> bool {
    text.iter().find(|b| !b.is_ascii_whitespace()) == Some(&b'<')
}

/// The key attribute's parts (KF-10): map, context, state and tail.
struct KeyParts<'a> {
    map: &'a str,
    context: Option<&'a str>,
    state: &'a str,
    tail: &'a str,
}

fn key_parts(key: &str) -> Option<KeyParts<'_>> {
    let mut parts = key.splitn(3, '+');
    let (map, middle, tail) = (parts.next()?, parts.next()?, parts.next()?);
    let (context, state) = match middle.split_once('/') {
        Some((context, state)) => (Some(context), state),
        None => (None, middle),
    };
    Some(KeyParts {
        map,
        context,
        state,
        tail,
    })
}

/// The Operandi panel of a panel map (KF-11), or how to skip it.
fn panel_of(map: &str) -> Result<Panel, Option<Skip>> {
    match map {
        ".global" => Ok(Panel::Any),
        "view3DSelect" | "view3DTools" | "view3DCamera" | "view3DNavigate" | "view3DOverlay"
        | "view3DOverlay3D" => Ok(Panel::View),
        // Over the UV view only: Operandi doesn't tell the UV view's
        // spot apart from a 3D view's yet.
        "view3DOverlayUV" => Err(Some(Skip::Region)),
        "meshList" | "meshList_slot" | "meshList_inline" => Ok(Panel::ItemsList),
        "renderWindowImage" => Ok(Panel::RenderWindow),
        "commonComps" | "treeBasic" => Err(None),
        other => Err(Some(Skip::NoPanel(other.to_owned()))),
    }
}

/// The selection modes a context means (KF-12), and the panel
/// `treeActive` moves the key to.
fn modes_of(context: Option<&str>) -> Result<([bool; 4], Option<Panel>), Skip> {
    let component = MODES.map(|m| m != Mode::Item);
    match context.unwrap_or("(contextless)") {
        "(contextless)" => Ok(([true; 4], None)),
        ".itemMode" => Ok((MODES.map(|m| m == Mode::Item), None)),
        ".componentMode" => Ok((component, None)),
        "treeActive" => Ok(([true; 4], Some(Panel::ItemsList))),
        c if c.starts_with("layout_") => Err(Skip::Layout),
        _ => Err(Skip::Unreadable),
    }
}

/// Finds the Operandi label of the reference tool id it is given, if
/// Operandi has that tool (`Operandi::tool_label_for_id`; passed in, since
/// the tool table lives with the commands).
pub type ToolLabels<'a> = &'a dyn Fn(&str) -> Option<&'static str>;

/// The scope's tool part from a state (KF-13): idle and live for
/// `(stateless)`, live with that tool for a tool or tool preset.
fn state_of(state: &str, tool_label: ToolLabels<'_>) -> Result<(bool, Vec<String>), Skip> {
    if state == "(stateless)" {
        return Ok((true, vec![]));
    }
    let id = state
        .strip_prefix("tool.")
        .or_else(|| state.strip_prefix("toolPreset."))
        .ok_or(Skip::Unreadable)?;
    let label = tool_label(id).ok_or(Skip::UnknownTool)?;
    Ok((false, vec![label.to_owned()]))
}

/// The Operandi name of a reference key (KF-14), keypad keys flagged.
fn key_of(word: &str) -> Option<(Key, bool)> {
    let named = |name: &str| Key::from_name(name).map(|k| (k, false));
    if let Some(digit) = word.strip_prefix("top") {
        return named(digit);
    }
    if let Some(rest) = word.strip_prefix("numeric") {
        let key = match rest {
            "period" => Key::Period,
            "forwardslash" => Key::Slash,
            digit => Key::from_name(digit)?,
        };
        return Some((key, true));
    }
    if word.len() == 1 && word.as_bytes()[0].is_ascii_alphabetic() {
        return named(&word.to_ascii_uppercase());
    }
    if let Some(number) = word.strip_prefix('f')
        && number.parse::<u8>().is_ok()
    {
        return named(&format!("F{number}"));
    }
    let name = match word {
        "left" => "ArrowLeft",
        "right" => "ArrowRight",
        "up" => "ArrowUp",
        "down" => "ArrowDown",
        "home" => "Home",
        "end" => "End",
        "pageup" => "PageUp",
        "pagedown" => "PageDown",
        "space" => "Space",
        "tab" => "Tab",
        "enter" => "Enter",
        "escape" => "Escape",
        "delete" => "Delete",
        "backspace" => "Backspace",
        "backquote" => "Backtick",
        "minus" => "Minus",
        "equals" => "Equals",
        "openbracket" => "OpenBracket",
        "closebracket" => "CloseBracket",
        "semicolon" => "Semicolon",
        "apostrophe" => "Quote",
        "comma" => "Comma",
        "period" => "Period",
        "forwardslash" => "Slash",
        "backslash" => "Backslash",
        _ => return None,
    };
    named(name)
}

/// A combo (KF-14) as an Operandi chord. `Ok(None)` is "(none)".
fn chord_of(combo: &str) -> Result<Option<String>, Option<Skip>> {
    match combo {
        "(none)" => return Ok(None),
        "anykey-anybutton" => return Err(None),
        _ => {}
    }
    let words: Vec<&str> = combo.split('-').collect();
    if words.iter().any(|w| matches!(*w, "lmb" | "mmb" | "rmb")) {
        return Err(Some(Skip::Mouse));
    }
    let (last, mods) = words.split_last().ok_or(Some(Skip::Unreadable))?;
    let mut modifiers = Modifiers::NONE;
    for word in mods {
        match *word {
            "shift" => modifiers.shift = true,
            "alt" => modifiers.alt = true,
            // The reference's ctrl is Command on a Mac: Operandi's Cmd,
            // which is Ctrl elsewhere.
            "ctrl" => {
                modifiers.mac_cmd = true;
                modifiers.command = true;
            }
            _ => return Err(Some(Skip::Unreadable)),
        }
    }
    let (key, keypad) = key_of(last).ok_or(Some(Skip::UnmappedKey))?;
    let chord = chord_text(modifiers, key, keypad);
    input::chord(&chord)
        .map(|_| Some(chord))
        .ok_or(Some(Skip::UnmappedKey))
}

/// The entry's scope (KF-11..15), or why it has none in Operandi.
fn scope_of(
    parts: &KeyParts<'_>,
    region: &str,
    tool_label: ToolLabels<'_>,
) -> Result<Scope, Option<Skip>> {
    let mut panel = panel_of(parts.map)?;
    let (modes, tree) = modes_of(parts.context)?;
    if let Some(tree) = tree {
        panel = tree;
    }
    let (idle, tools) = state_of(parts.state, tool_label)?;
    if region != ".anywhere" {
        return Err(Some(Skip::Region));
    }
    Ok(Scope {
        panel,
        when: When::from_parts(modes, idle, true),
        tools,
        region: None,
    })
}

/// Whether Operandi can run `line` (KF-30..33): a known command whose
/// arguments it reads; `tool.set` with a tool it has.
fn command_ok(line: &str, tool_label: ToolLabels<'_>) -> Result<(), Skip> {
    let line = line.trim();
    let first = line.split_whitespace().next().unwrap_or_default();
    if line.starts_with('@')
        || line.starts_with("+@")
        || matches!(
            first,
            "attr.formPopover" | "layout.window" | "layout.createOrClose" | "conditionalCommand"
        )
    {
        return Err(Skip::ScriptOrForm);
    }
    if first == "tool.set" {
        let id = line
            .split_whitespace()
            .nth(1)
            .unwrap_or_default()
            .trim_matches('"');
        return tool_label(id)
            .map(|_| ())
            .or_else(|| tool_phrase(id).map(|_| ()))
            .ok_or(Skip::UnknownTool);
    }
    match (registry::find_line(line), registry::parser_spelling(line)) {
        (None, _) | (_, Some(Err(_))) => Err(Skip::UnknownCommand),
        _ => Ok(()),
    }
}

/// What `entry` asks for (KF-10..44).
pub fn change(entry: &Entry, tool_label: ToolLabels<'_>) -> Change {
    let skip = |s: Option<Skip>| Change::Skip(s);
    if entry.kind == "Event" {
        return skip(Some(Skip::Mouse));
    }
    if entry.kind != "Region" {
        return skip(Some(Skip::Unreadable));
    }
    let Some(parts) = key_parts(&entry.key) else {
        return skip(Some(Skip::Unreadable));
    };
    let Some((region, combo)) = parts.tail.rsplit_once('@') else {
        return skip(Some(Skip::Unreadable));
    };
    let scope = match scope_of(&parts, region, tool_label) {
        Ok(scope) => scope,
        Err(s) => return skip(s),
    };
    let chord = match chord_of(combo) {
        Ok(Some(chord)) => chord,
        // The reference's own default taken away: nothing of ours to
        // take (KF-40).
        Ok(None) => return skip(None),
        Err(s) => return skip(s),
    };
    let command = entry.text.trim();
    if command.is_empty() || command == "(none)" {
        return Change::Remove { chord, scope };
    }
    if let Err(s) = command_ok(command, tool_label) {
        return skip(Some(s));
    }
    Change::Bind(Binding {
        chord,
        command: command.to_owned(),
        scope,
    })
}

/// What an import did (KF-42).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub bound: usize,
    pub removed: usize,
    /// Keys taken away because an imported key clashed with them.
    pub replaced: Vec<String>,
    /// Skipped entries by reason, each with its line.
    pub skipped: std::collections::BTreeMap<Skip, Vec<String>>,
}

impl Report {
    /// The one-line summary.
    pub fn summary(&self) -> String {
        let skipped: usize = self.skipped.values().map(Vec::len).sum();
        format!(
            "{} bound, {} removed, {} replaced, {skipped} skipped",
            self.bound,
            self.removed,
            self.replaced.len()
        )
    }

    /// The whole report as text.
    pub fn text(&self) -> String {
        let mut out = self.summary();
        if !self.replaced.is_empty() {
            out.push_str("\n\nReplaced (an imported key clashed with them):");
            for line in &self.replaced {
                out.push_str(&format!("\n  {line}"));
            }
        }
        for (reason, lines) in &self.skipped {
            out.push_str(&format!("\n\n{}:", reason.heading()));
            for line in lines {
                out.push_str(&format!("\n  {line}"));
            }
        }
        out
    }
}

/// Takes away every key of `keys` with `chord` that `keeps` refuses: the
/// Input Map rows' and the extra keys'. Returns what it took, in words.
fn take_away(keys: &mut Keys, chord: &str, keeps: impl Fn(&Binding) -> bool) -> Vec<String> {
    let mut gone = vec![];
    for (action, bound) in keys.actions.iter_mut() {
        if input::same_chord(bound, chord) && !keeps(&Binding::row(action, bound)) {
            gone.push(format!("{} on {action}", input::display_chord(bound)));
            bound.clear();
        }
    }
    keys.extras.retain(|b| {
        let keep = !input::same_chord(&b.chord, chord) || keeps(b);
        if !keep {
            gone.push(format!(
                "{} on {}",
                input::display_chord(&b.chord),
                b.command
            ));
        }
        keep
    });
    gone
}

/// `keys` with the file's entries laid over them, and the report.
pub fn import(mut keys: Keys, entries: &[Entry], tool_label: ToolLabels<'_>) -> (Keys, Report) {
    let mut report = Report::default();
    for entry in entries {
        match change(entry, tool_label) {
            Change::Bind(key) => {
                if keys.extras.contains(&key) {
                    continue;
                }
                let gone = take_away(&mut keys, &key.chord, |b| !b.scope.clashes(&key.scope));
                report.replaced.extend(gone);
                keys.extras.push(key);
                report.bound += 1;
            }
            Change::Remove { chord, scope } => {
                let gone = take_away(&mut keys, &chord, |b| !b.scope.overlaps(&scope));
                report.removed += gone.len();
            }
            Change::Skip(Some(reason)) => {
                report.skipped.entry(reason).or_default().push(entry.line());
            }
            Change::Skip(None) => {}
        }
    }
    (keys, report)
}
