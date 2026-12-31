//! The Rename tab's edits (RENAME.md, REN-01..14): rename, search and
//! replace, numbers, prefixes and suffixes, removing characters, letter
//! case and spaces. They work on every selected item, never on the items
//! under them, and on the Shader Tree layers a line lists, all in one undo
//! step.
use crate::shader_tree::NodeId;
use crate::{Editor, Result, Scene};
use std::collections::BTreeSet;

/// Why the buttons are greyed (REN-03).
pub const NOTHING_SELECTED: &str = "Select the items to rename";
/// Longest number a suffix is padded to.
pub const MAX_NUMBER_LENGTH: u32 = 64;
const MAX_NAME_BYTES: usize = 1024;

/// What happens to each name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NameChange {
    To(String),
    Replace {
        search: String,
        with: String,
        ignore_case: bool,
    },
    /// `separator`, then a number counting up in the order of selection.
    Number {
        separator: String,
        start: i64,
        length: u32,
    },
    Prefix {
        text: String,
        separator: String,
    },
    Suffix {
        text: String,
        separator: String,
    },
    /// Take `count` characters off the start (`start`) or the end.
    Remove {
        start: bool,
        count: i64,
    },
    Lower,
    Upper,
    RemoveWhitespace,
}

/// One press: the change and the Shader Tree layers it includes. The items
/// are the selected ones.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenameEdit {
    pub change: NameChange,
    pub layers: Vec<NodeId>,
}

impl NameChange {
    /// The undo step's name.
    pub fn label(&self) -> &'static str {
        match self {
            Self::To(_) => "Rename",
            Self::Replace { .. } => "Search and Replace",
            Self::Number { .. } => "Add Numeric Suffix",
            Self::Prefix { .. } => "Add Prefix",
            Self::Suffix { .. } => "Add Suffix",
            Self::Remove { start: true, .. } => "Remove from Start",
            Self::Remove { start: false, .. } => "Remove from End",
            Self::Lower => "Convert to Lower Case",
            Self::Upper => "Convert to Upper Case",
            Self::RemoveWhitespace => "Remove Whitespace",
        }
    }

    /// REN-13: an empty name, prefix or suffix is refused.
    fn check(&self) -> Result<()> {
        match self {
            Self::To(name) if name.trim().is_empty() => Err("Type the new name first".into()),
            Self::Prefix { text, .. } | Self::Suffix { text, .. } if text.is_empty() => {
                Err("Type the text to add first".into())
            }
            _ => Ok(()),
        }
    }

    /// The new name of the `at`th picked thing, now called `old`; `None`
    /// leaves it alone.
    fn apply(&self, old: &str, at: usize) -> Option<String> {
        let new = match self {
            Self::To(name) => name.clone(),
            Self::Replace {
                search,
                with,
                ignore_case,
            } => replaced(old, search, with, *ignore_case)?,
            Self::Number {
                separator,
                start,
                length,
            } => {
                // REN-11: a negative start counts from 0.
                let n = (*start).max(0) as u64 + at as u64;
                let width = (*length).min(MAX_NUMBER_LENGTH) as usize;
                format!("{old}{separator}{n:0width$}")
            }
            Self::Prefix { text, separator } => format!("{text}{separator}{old}"),
            Self::Suffix { text, separator } => format!("{old}{separator}{text}"),
            Self::Remove { start, count } => shortened(old, *start, *count),
            Self::Lower => old.to_lowercase(),
            Self::Upper => old.to_uppercase(),
            Self::RemoveWhitespace => old.split_whitespace().collect(),
        };
        // Names are kept without spaces around them, like a typed one; a
        // change that leaves nothing leaves the name (REN-13).
        let new = new.trim();
        (!new.is_empty()).then(|| new.to_owned())
    }
}

/// REN-10: every place plain text `search` occurs; `None` when it doesn't.
fn replaced(old: &str, search: &str, with: &str, ignore_case: bool) -> Option<String> {
    if search.is_empty() {
        return None;
    }
    let same = |a: char, b: char| a == b || ignore_case && a.to_lowercase().eq(b.to_lowercase());
    let mut out = String::with_capacity(old.len());
    let mut rest = old;
    let mut found = false;
    while let Some(first) = rest.chars().next() {
        let mut left = rest.chars();
        let hit = search
            .chars()
            .all(|s| left.next().is_some_and(|c| same(c, s)));
        if hit {
            out.push_str(with);
            rest = left.as_str();
            found = true;
        } else {
            out.push(first);
            rest = &rest[first.len_utf8()..];
        }
    }
    found.then_some(out)
}

/// REN-13: at least one character goes and at least one stays.
fn shortened(old: &str, start: bool, count: i64) -> String {
    let len = old.chars().count();
    let gone = usize::try_from(count.max(1))
        .unwrap_or(usize::MAX)
        .min(len.saturating_sub(1));
    if start {
        old.chars().skip(gone).collect()
    } else {
        old.chars().take(len - gone).collect()
    }
}

/// The names to give, in the order of `wanted`: a name given earlier in the
/// list gets the next free " (2)", " (3)"..., as renaming several items
/// always did (REN-12). `others` are the names of things not in the list
/// and `kept` those of selected things this change leaves alone.
fn settle(wanted: Vec<String>, others: &BTreeSet<String>, kept: BTreeSet<String>) -> Vec<String> {
    let mut given = kept;
    wanted
        .into_iter()
        .map(|want| {
            let name = if given.contains(&want) {
                (2..)
                    .map(|n| format!("{want} ({n})"))
                    .find(|n| !given.contains(n) && !others.contains(n))
                    .unwrap_or(want)
            } else {
                want
            };
            given.insert(name.clone());
            name
        })
        .collect()
}

impl Scene {
    /// Gives each `(item, name)` its name, with the skin weights that are
    /// named after a joint following (SK-23).
    pub(crate) fn give_names(&mut self, names: Vec<(u64, String)>) {
        let old: BTreeSet<&str> = names
            .iter()
            .filter_map(|(id, _)| self.item(*id).map(|i| i.name.as_str()))
            .collect();
        // One item takes the name another still has ("xa" and "a" losing
        // their first letter): step aside first, or the second one's
        // weights would be overwritten.
        let trades = names.iter().any(|(id, new)| {
            old.contains(new.as_str()) && self.item(*id).is_some_and(|i| i.name != *new)
        });
        if trades {
            for (id, _) in &names {
                self.give_name(*id, format!("\u{1}renaming {id}"));
            }
        }
        for (id, name) in names {
            self.give_name(id, name);
        }
    }

    fn give_name(&mut self, id: u64, name: String) {
        if let Some(item) = self.item_mut(id) {
            let old = std::mem::replace(&mut item.name, name);
            crate::skin_weights::follow_rename(self, id, &old);
        }
    }

    /// The selected items' and the listed layers' new names.
    fn rename_tool_edit(&mut self, edit: &RenameEdit) -> Result<()> {
        let picked = self.picked_items();
        // REN-11: numbers run in the order of selection, the layers last.
        // REN-12: which of two equal names keeps it goes by scene order.
        let (mut wanted, mut kept) = (Vec::new(), BTreeSet::new());
        for (at, id) in picked.iter().enumerate() {
            let old = &self.item(*id).ok_or("Missing item")?.name;
            match edit.change.apply(old, at) {
                Some(new) => wanted.push((*id, new)),
                None => {
                    kept.insert(old.clone());
                }
            }
        }
        let chosen: BTreeSet<u64> = picked.iter().copied().collect();
        let place: std::collections::BTreeMap<u64, usize> = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, i)| chosen.contains(&i.id))
            .map(|(at, i)| (i.id, at))
            .collect();
        wanted.sort_by_key(|(id, _)| place.get(id).copied());
        let others: BTreeSet<String> = self
            .items
            .iter()
            .filter(|i| !chosen.contains(&i.id))
            .map(|i| i.name.clone())
            .collect();
        let (ids, names): (Vec<u64>, Vec<String>) = wanted.into_iter().unzip();
        let names = settle(names, &others, kept);
        check_lengths(&names)?;
        self.give_names(ids.into_iter().zip(names).collect());
        self.rename_layers(edit, picked.len())
    }

    /// The same for the picked Shader Tree layers: only their labels
    /// change, as when one is renamed in the tree.
    fn rename_layers(&mut self, edit: &RenameEdit, from: usize) -> Result<()> {
        if edit.layers.is_empty() {
            return Ok(());
        }
        self.adopt_render_tree();
        let before = self.shader_tree.clone();
        let (mut ids, mut wanted, mut kept) = (Vec::new(), Vec::new(), BTreeSet::new());
        for (at, id) in edit.layers.iter().enumerate() {
            let old = &before.get(*id).ok_or(format!("No layer {id}"))?.name;
            match edit.change.apply(old, from + at) {
                Some(new) => {
                    ids.push(*id);
                    wanted.push(new);
                }
                None => {
                    kept.insert(old.clone());
                }
            }
        }
        let others = before
            .nodes
            .iter()
            .filter(|n| !edit.layers.contains(&n.id))
            .map(|n| n.name.clone())
            .collect();
        let names = settle(wanted, &others, kept);
        check_lengths(&names)?;
        for (id, name) in ids.into_iter().zip(names) {
            let mut node = self
                .shader_tree
                .get(id)
                .cloned()
                .ok_or(format!("No layer {id}"))?;
            node.name = name;
            self.shader_tree.replace(node)?;
        }
        self.apply_name_effects(&before);
        self.shader_tree.sync_instances(Some(&before))?;
        self.shader_tree.check_locks(&before)?;
        self.shader_tree.validate()
    }
}

/// How many items and layers have another name in `after`.
fn renamed(before: &Scene, after: &Scene) -> usize {
    let items = before
        .items
        .iter()
        .zip(after.items.iter())
        .filter(|(a, b)| a.name != b.name);
    let tree = before.render_shader_tree();
    let layers = after
        .render_shader_tree()
        .nodes
        .iter()
        .filter(|n| tree.get(n.id).is_some_and(|old| old.name != n.name))
        .count();
    items.count() + layers
}

fn check_lengths(names: &[String]) -> Result<()> {
    if names.iter().any(|n| n.len() > MAX_NAME_BYTES) {
        return Err("Name must contain 1–1024 bytes".into());
    }
    Ok(())
}

impl Editor {
    /// One press of a Rename tab button, one undo step (REN-14). A press
    /// that changes no name records nothing.
    pub(crate) fn rename_tool(&mut self, edit: &RenameEdit) -> Result<()> {
        self.require_idle()?;
        if self.scene.picked_items().is_empty() && edit.layers.is_empty() {
            return Err(NOTHING_SELECTED.into());
        }
        edit.change.check()?;
        let mut after = self.scene.clone();
        after.rename_tool_edit(edit)?;
        let changed = renamed(&self.scene, &after);
        if changed == 0 {
            self.command_note = Some("No name changed".into());
            return Ok(());
        }
        self.command_note = Some(format!("Renamed {changed}"));
        let before = std::mem::replace(&mut self.scene, after);
        self.record(edit.change.label().into(), before);
        Ok(())
    }
}
