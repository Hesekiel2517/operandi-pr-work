//! Live variant sets (USD roadmap step 6, #230): which variant sets a prim
//! and its ancestors have, and the file composed with selections made in
//! Operandi. Both use the Rust reader, which every build has; the
//! selections go in a session layer, the strongest layer of the stage, so
//! the file itself is never touched.
use crate::stage::StageData;
use openusd::{sdf, usd};
use operandi_core::usd_origin::VariantSelections;
use std::fmt::Write as _;
use std::path::Path;

type R<T> = std::result::Result<T, String>;

/// One variant set as a picker shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VariantSet {
    /// The prim that has the set.
    pub prim: String,
    pub set: String,
    /// Its variants, in the file's order.
    pub choices: Vec<String>,
    /// The file's own selection ("" for none).
    pub selection: String,
}

/// The variant sets of `prim` and its ancestors, outermost first, as the
/// file composes them by itself.
pub fn variant_sets(file: &Path, prim: &str) -> R<Vec<VariantSet>> {
    let stage = usd::Stage::builder()
        .schema_registry(openusd_schemas::schema_registry())
        .open(&file.to_string_lossy())
        .map_err(|e| format!("Couldn't open the USD file: {e}"))?;
    let mut out = Vec::new();
    let mut paths = Vec::new();
    let mut at = prim.trim_end_matches('/').to_string();
    while !at.is_empty() {
        paths.push(at.clone());
        at = match at.rsplit_once('/') {
            Some((head, _)) => head.to_string(),
            None => String::new(),
        };
    }
    for path in paths.into_iter().rev() {
        let Ok(p) = sdf::Path::new(&path) else {
            continue;
        };
        let Ok(found) = stage.prim(p) else {
            continue;
        };
        let sets = found.variant_sets();
        let Ok(names) = sets.names() else {
            continue;
        };
        for name in names {
            let set = sets.get(&name);
            out.push(VariantSet {
                prim: path.clone(),
                set: name.clone(),
                choices: set.names().unwrap_or_default(),
                selection: set.selection().ok().flatten().unwrap_or_default(),
            });
        }
    }
    Ok(out)
}

/// A session layer that selects `selections`.
pub fn session_layer(selections: &VariantSelections) -> String {
    #[derive(Default)]
    struct Node {
        children: Vec<(String, Node)>,
        sets: Vec<(String, String)>,
    }
    let mut root = Node::default();
    for (path, sets) in selections {
        let mut node = &mut root;
        for part in path.split('/').filter(|p| !p.is_empty()) {
            let k = match node.children.iter().position(|(n, _)| n == part) {
                Some(k) => k,
                None => {
                    node.children.push((part.to_string(), Node::default()));
                    node.children.len() - 1
                }
            };
            node = &mut node.children[k].1;
        }
        node.sets
            .extend(sets.iter().map(|(s, v)| (s.clone(), v.clone())));
    }
    fn write(name: &str, node: &Node, depth: usize, out: &mut String) {
        let pad = "    ".repeat(depth);
        let _ = write!(out, "{pad}over \"{name}\"");
        if node.sets.is_empty() {
            out.push('\n');
        } else {
            let _ = writeln!(out, " (\n{pad}    variants = {{");
            for (set, choice) in &node.sets {
                let _ = writeln!(out, "{pad}        string {set} = \"{}\"", escape(choice));
            }
            let _ = writeln!(out, "{pad}    }}\n{pad})");
        }
        let _ = writeln!(out, "{pad}{{");
        for (n, c) in &node.children {
            write(n, c, depth + 1, out);
        }
        let _ = writeln!(out, "{pad}}}");
    }
    let mut out = String::from("#usda 1.0\n");
    for (name, node) in &root.children {
        out.push('\n');
        write(name, node, 0, &mut out);
    }
    out
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// How the file is composed in Operandi: variant selections made here and
/// payload prims left unloaded.
#[derive(Clone, Copy, Debug, Default)]
pub struct Composed<'a> {
    pub selections: Option<&'a VariantSelections>,
    pub unload: &'a [String],
    pub load_none: bool,
}

/// `file` composed as `how` says.
pub fn read_with(file: &Path, how: &Composed) -> R<StageData> {
    let selections = how.selections.filter(|s| !s.is_empty());
    let session = match selections {
        None => None,
        Some(selections) => {
            static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let session = std::env::temp_dir().join(format!(
                "operandi-variants-{}-{}.usda",
                std::process::id(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            std::fs::write(&session, session_layer(selections))
                .map_err(|e| format!("Can't write the variant selections: {e}"))?;
            Some(session)
        }
    };
    let read = crate::read_rs::read_composed(
        file,
        &crate::read_rs::Compose {
            session: session.as_deref(),
            unload: how.unload,
            load_none: how.load_none,
        },
    );
    if let Some(session) = session {
        let _ = std::fs::remove_file(session);
    }
    read
}

/// `file` composed with `selections` (the file as it is when there are
/// none).
pub fn read_with_selections(file: &Path, selections: &VariantSelections) -> R<StageData> {
    read_with(
        file,
        &Composed {
            selections: Some(selections),
            ..Default::default()
        },
    )
}

/// Imports `file` composed as `how` says, as File > Import would with
/// `options`. Items keep `file` as their origin.
pub fn import_with(
    file: &Path,
    how: &Composed,
    options: &operandi_core::interchange::UsdImportOptions,
) -> R<operandi_core::interchange::Imported> {
    let stage = read_with(file, how)?;
    crate::import::build(&stage, file, options, &crate::FileAssets)
}

/// Imports `file` composed with `selections`.
pub fn import_with_selections(
    file: &Path,
    selections: &VariantSelections,
    options: &operandi_core::interchange::UsdImportOptions,
) -> R<operandi_core::interchange::Imported> {
    import_with(
        file,
        &Composed {
            selections: Some(selections),
            ..Default::default()
        },
        options,
    )
}
