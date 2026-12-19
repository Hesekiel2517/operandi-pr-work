//! User tool presets (node graph plan 5.1, #1409; spec NG-294, NG-83):
//! the user's own recipe rows, in the factory table's format
//! (`presets/factory-tool-presets.toml`). Factory rows are read only;
//! **Duplicate** copies one into an editable user row, and the Tool
//! Presets panel's form edits it (Sylvain, 2026-12-19: a panel, saved in
//! the user's data folder).
//!
//! The rows are kept as TOML tables, as written, and each is checked by
//! reading it as a [`PresetRow`] with the factory's rules (`check_row`).
//! So a row round-trips exactly, and the recipe types need no writer.
//!
//! The table is the user's, not the scene's: it is held here for the
//! whole app (as kit registrations are), changes are not undo steps, and
//! the app writes it to the data folder whenever [`generation`] moves.
//! [`super::tool_preset::row`] finds user rows after factory ones, so
//! `tool.set <id> on` and every button path start them alike.
use super::tool_preset::{FACTORY_TOML, PresetRow, check_row, factory};
use std::sync::{OnceLock, RwLock};
/// The TOML types a row is written in, for the app's form (it has no
/// TOML reader of its own).
pub use toml::{Table, Value};

/// One user row: as written, and as read.
#[derive(Clone, Debug)]
struct UserRow {
    table: toml::Table,
    row: PresetRow,
}

#[derive(Default)]
struct UserTable {
    rows: Vec<UserRow>,
    /// Moves on every change, so the app knows when to save.
    generation: u64,
}

fn table() -> &'static RwLock<UserTable> {
    static TABLE: OnceLock<RwLock<UserTable>> = OnceLock::new();
    TABLE.get_or_init(Default::default)
}

fn read() -> std::sync::RwLockReadGuard<'static, UserTable> {
    table().read().unwrap_or_else(|e| e.into_inner())
}

fn write() -> std::sync::RwLockWriteGuard<'static, UserTable> {
    table().write().unwrap_or_else(|e| e.into_inner())
}

/// The user rows, in the user's order.
pub fn rows() -> Vec<PresetRow> {
    read().rows.iter().map(|r| r.row.clone()).collect()
}

/// The user row with this id or phrase (ignoring case).
pub(crate) fn find(name: &str) -> Option<PresetRow> {
    let t = read();
    t.rows
        .iter()
        .find(|r| r.row.id.eq_ignore_ascii_case(name))
        .or_else(|| {
            t.rows
                .iter()
                .find(|r| r.row.phrases().any(|p| p.eq_ignore_ascii_case(name)))
        })
        .map(|r| r.row.clone())
}

/// Whether `id` is a user row (editable).
pub fn is_user(id: &str) -> bool {
    read()
        .rows
        .iter()
        .any(|r| r.row.id.eq_ignore_ascii_case(id))
}

/// Moves on every change of the user rows.
pub fn generation() -> u64 {
    read().generation
}

/// Row `id` as written: a user row, or a factory row's own table.
pub fn source(id: &str) -> Option<toml::Table> {
    if let Some(r) = read()
        .rows
        .iter()
        .find(|r| r.row.id.eq_ignore_ascii_case(id))
    {
        return Some(r.table.clone());
    }
    factory_tables()
        .iter()
        .find(|t| t.get("id").and_then(|v| v.as_str()) == Some(id))
        .cloned()
}

/// The factory file's rows as written.
fn factory_tables() -> &'static [toml::Table] {
    static TABLES: OnceLock<Vec<toml::Table>> = OnceLock::new();
    TABLES.get_or_init(|| {
        let file: toml::Table = toml::from_str(FACTORY_TOML).expect("the factory table");
        file.get("preset")
            .and_then(|p| p.as_array())
            .map(|rows| rows.iter().filter_map(|r| r.as_table().cloned()).collect())
            .unwrap_or_default()
    })
}

/// Reads `table` as a row and checks it: the factory's rules, and an id,
/// label and names that no other row (factory, or user row other than
/// `replacing`) uses, so a phrase always starts one row.
fn checked(table: &toml::Table, replacing: Option<&str>) -> Result<PresetRow, String> {
    let row: PresetRow = toml::Value::Table(table.clone())
        .try_into()
        .map_err(|e: toml::de::Error| format!("This preset doesn't read: {}", e.message()))?;
    if row.id.trim().is_empty() || row.id.contains(char::is_whitespace) {
        return Err("A preset's id is one word, with no spaces".into());
    }
    if row.label.trim().is_empty() {
        return Err("A preset needs a label".into());
    }
    check_row(&row)?;
    let others = read();
    let taken = |phrase: &str| {
        factory()
            .iter()
            .any(|f| f.phrases().any(|p| p.eq_ignore_ascii_case(phrase)))
            || others
                .rows
                .iter()
                .filter(|o| replacing.is_none_or(|id| !o.row.id.eq_ignore_ascii_case(id)))
                .any(|o| o.row.phrases().any(|p| p.eq_ignore_ascii_case(phrase)))
    };
    if let Some(clash) = row.phrases().find(|p| taken(p)) {
        return Err(format!("{clash} already names another preset"));
    }
    Ok(row)
}

/// Adds a user row copied from row `id` (factory or user): a free id and
/// label with " Copy", no older names (they stay the original's), in the
/// user group. Returns the new id.
pub fn duplicate(id: &str) -> Result<String, String> {
    let mut table = source(id).ok_or_else(|| format!("No tool preset called {id}"))?;
    let label = table
        .get("label")
        .and_then(|v| v.as_str())
        .unwrap_or(id)
        .to_owned();
    let base = id.rsplit('.').next().unwrap_or(id);
    let free = |n: usize| {
        let suffix = if n == 1 { String::new() } else { n.to_string() };
        (
            format!("user.{base}{suffix}"),
            format!("{label} Copy{}", if n == 1 { "" } else { " " }) + &suffix,
        )
    };
    let (new_id, new_label) = (1..)
        .map(free)
        .find(|(i, l)| {
            let t = read();
            !t.rows.iter().any(|r| {
                r.row
                    .phrases()
                    .any(|p| p.eq_ignore_ascii_case(i) || p.eq_ignore_ascii_case(l))
            }) && !factory().iter().any(|f| {
                f.phrases()
                    .any(|p| p.eq_ignore_ascii_case(i) || p.eq_ignore_ascii_case(l))
            })
        })
        .expect("a free name");
    table.insert("id".into(), new_id.clone().into());
    table.insert("label".into(), new_label.into());
    table.remove("names");
    table.insert("group".into(), USER_GROUP.into());
    let row = checked(&table, None)?;
    let mut t = write();
    t.rows.push(UserRow { table, row });
    t.generation += 1;
    Ok(new_id)
}

/// Where user rows sit unless their form says otherwise.
pub const USER_GROUP: &str = "user";

/// Replaces user row `id` with `table` (which may change its id). One
/// check, then the swap: a row that doesn't read leaves the table as it
/// was.
pub fn save(id: &str, table: toml::Table) -> Result<(), String> {
    if !is_user(id) {
        return Err(read_only(id));
    }
    let row = checked(&table, Some(id))?;
    let mut t = write();
    let at = t
        .rows
        .iter()
        .position(|r| r.row.id.eq_ignore_ascii_case(id))
        .expect("checked");
    t.rows[at] = UserRow { table, row };
    t.generation += 1;
    Ok(())
}

/// Removes user row `id`.
pub fn delete(id: &str) -> Result<(), String> {
    let mut t = write();
    let at = t
        .rows
        .iter()
        .position(|r| r.row.id.eq_ignore_ascii_case(id))
        .ok_or_else(|| read_only(id))?;
    t.rows.remove(at);
    t.generation += 1;
    Ok(())
}

fn read_only(id: &str) -> String {
    if super::tool_preset::factory_row(id).is_some() {
        format!("{id} is a factory preset: they're read only. Duplicate it to make your own")
    } else {
        format!("No user preset called {id}")
    }
}

/// `text` kept for the app's life, once per distinct text: the labels of
/// user rows that have been live (a handful of short strings).
pub fn intern(text: &str) -> &'static str {
    static KEPT: OnceLock<std::sync::Mutex<std::collections::BTreeSet<&'static str>>> =
        OnceLock::new();
    let mut kept = KEPT
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(&k) = kept.get(text) {
        return k;
    }
    let k: &'static str = Box::leak(text.to_owned().into_boxed_str());
    kept.insert(k);
    k
}

/// The user rows as a file, in the factory table's format.
pub fn file_text() -> String {
    let rows: Vec<toml::Value> = read()
        .rows
        .iter()
        .map(|r| toml::Value::Table(r.table.clone()))
        .collect();
    let mut file = toml::Table::new();
    file.insert("preset".into(), toml::Value::Array(rows));
    toml::to_string(&file).unwrap_or_default()
}

/// Reads the user's file (at start). Rows that don't read are left out,
/// and each one's reason is returned; the others load.
pub fn load_file(text: &str) -> Vec<String> {
    let file: toml::Table = match toml::from_str(text) {
        Ok(f) => f,
        Err(e) => return vec![format!("The user tool presets don't read: {}", e.message())],
    };
    let tables: Vec<toml::Table> = file
        .get("preset")
        .and_then(|p| p.as_array())
        .map(|rows| rows.iter().filter_map(|r| r.as_table().cloned()).collect())
        .unwrap_or_default();
    {
        let mut t = write();
        t.rows.clear();
        t.generation += 1;
    }
    let mut problems = Vec::new();
    for table in tables {
        match checked(&table, None) {
            Ok(row) => {
                let mut t = write();
                t.rows.push(UserRow { table, row });
            }
            Err(e) => problems.push(e),
        }
    }
    problems
}
