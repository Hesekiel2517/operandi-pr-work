//! Which command lines a command region may run (`command_regions.rs`).
use crate::Result;
use crate::command_registry::{self, Area, ArgType, Entry};

/// Whether `entry` can be given a file to read or write.
fn takes_a_file(entry: &Entry) -> bool {
    let named = |name: &str| {
        let name = name.to_ascii_lowercase();
        ["path", "file", "filename", "folder", "url", "image"].contains(&name.as_str())
    };
    let typed = (entry.args.iter())
        .any(|a| a.ty == ArgType::Path || a.ty == ArgType::Text && named(a.name));
    let spec = crate::command_exec::spec(entry.name);
    typed || (spec.iter().flat_map(|s| s.args)).any(|a| a.kind == "string" && named(a.name))
}

/// Whether a region may run `line`: only what an undo step takes back, a
/// selection, a tool or a view change. A scene can come from anyone, and a
/// click on it must not save, load, run scripts or change preferences.
pub fn may_run(line: &str) -> Result<()> {
    let (entry, _) = command_registry::find_line(line)
        .ok_or_else(|| format!("There is no command called {}", line.trim()))?;
    let harmless = matches!(
        entry.area,
        Area::Modeling
            | Area::Selection
            | Area::Tools
            | Area::Sculpt
            | Area::View
            | Area::Items
            | Area::Shading
    );
    let name = entry.name.to_ascii_lowercase();
    let scripted = ["python", "script", "kit", "file", "mdd"]
        .iter()
        .any(|w| name.contains(w));
    let chained = line.contains(['\n', ';']);
    if !harmless || entry.flags.side_effect || scripted || chained || takes_a_file(entry) {
        return Err(format!(
            "A command region can't run {}: only commands that Undo can take back, tools and \
             view changes",
            entry.name
        ));
    }
    Ok(())
}
