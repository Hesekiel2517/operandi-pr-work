//! Choosing parts before a kit import (docs/KITS.md, "Choosing parts"). An
//! importer with `structure = true` in its `kit.toml` answers
//!
//! ```text
//! <helper> structure <input> <output.json>
//! ```
//!
//! with the file's tree, quickly and without reading geometry: one node
//! per assembly and per placed part, depth first, each naming its parent.
//! Operandi shows the tree with a check box per row; the parts left on go
//! to the import as the option `include` (a list of node ids). The kit
//! supplies the data and Operandi draws it (KIT-4).
//!
//! [`Picks`] is the check-box logic, kept here so it's testable without a
//! window: a part is on or off; an assembly shows on, off or mixed from
//! the parts under it, and clicking it turns all of them on (or, when all
//! are on, off). Each placed part is its own row, so the copies of a
//! repeated part are picked one by one.
use crate::Result;
use serde::Deserialize;
use std::collections::HashMap;

/// The structure file's format version this build reads.
pub const STRUCTURE_VERSION: u32 = 1;

/// The import option that carries the chosen parts' ids.
pub const INCLUDE_OPTION: &str = "include";

/// More nodes than this is refused (a broken helper, not an assembly).
const MAX_NODES: usize = 1_000_000;

/// What a node in the tree is.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum NodeKind {
    Assembly,
    Part,
}

/// One row of the tree, as the helper wrote it.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct StructureNode {
    /// The kit's own id, given back in `include`. Unique in the file.
    pub id: String,
    /// The id of the assembly it sits in; `None` at the top.
    #[serde(default)]
    pub parent: Option<String>,
    pub name: String,
    pub kind: NodeKind,
    /// Placements of the same part in the whole file (1 if unique).
    #[serde(default = "one")]
    pub copies: u32,
    /// Faces of the part, as a rough size (0 when unknown).
    #[serde(default)]
    pub faces: u64,
}

fn one() -> u32 {
    1
}

/// The tree of one file.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct KitStructure {
    pub version: u32,
    /// The file's name, shown as the root.
    #[serde(default)]
    pub name: String,
    pub nodes: Vec<StructureNode>,
}

impl KitStructure {
    /// Reads and checks a structure file's text: known version, unique
    /// ids, every parent an assembly that comes before its children.
    pub fn parse(text: &str) -> Result<Self> {
        let tree: KitStructure = serde_json::from_str(text)
            .map_err(|e| format!("The kit's structure file can't be read: {e}"))?;
        if tree.version != STRUCTURE_VERSION {
            return Err(format!(
                "The kit's structure file is version {}; this Operandi reads {STRUCTURE_VERSION}",
                tree.version
            ));
        }
        if tree.nodes.len() > MAX_NODES {
            return Err(format!(
                "The kit's structure has {} rows, more than {MAX_NODES}",
                tree.nodes.len()
            ));
        }
        let mut seen: HashMap<&str, NodeKind> = HashMap::new();
        for node in &tree.nodes {
            if let Some(parent) = &node.parent {
                match seen.get(parent.as_str()) {
                    Some(NodeKind::Assembly) => {}
                    Some(NodeKind::Part) => {
                        return Err(format!("Structure: \"{}\" sits in a part", node.id));
                    }
                    None => {
                        return Err(format!(
                            "Structure: \"{}\" names parent \"{parent}\", which isn't before it",
                            node.id
                        ));
                    }
                }
            }
            if seen.insert(&node.id, node.kind).is_some() {
                return Err(format!("Structure: the id \"{}\" is used twice", node.id));
            }
        }
        if !tree.nodes.iter().any(|n| n.kind == NodeKind::Part) {
            return Err("The kit's structure lists no parts".into());
        }
        Ok(tree)
    }

    /// How many placed parts it lists.
    pub fn parts(&self) -> usize {
        self.nodes
            .iter()
            .filter(|n| n.kind == NodeKind::Part)
            .count()
    }
}

/// A row's check box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    On,
    Off,
    /// An assembly with some parts on and some off.
    Mixed,
}

/// Which parts of a [`KitStructure`] are on. Rows are the structure's
/// nodes, by index.
#[derive(Clone, Debug)]
pub struct Picks {
    kinds: Vec<NodeKind>,
    /// Each row's children, by index, in file order.
    children: Vec<Vec<usize>>,
    /// Each row's parent, by index.
    parents: Vec<Option<usize>>,
    /// Parts: on or off. Assemblies: unused.
    on: Vec<bool>,
}

impl Picks {
    /// Every part on.
    pub fn all(tree: &KitStructure) -> Self {
        let index: HashMap<&str, usize> = tree
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.id.as_str(), i))
            .collect();
        let mut children = vec![Vec::new(); tree.nodes.len()];
        let mut parents = vec![None; tree.nodes.len()];
        for (i, node) in tree.nodes.iter().enumerate() {
            if let Some(&p) = node.parent.as_deref().and_then(|p| index.get(p)) {
                children[p].push(i);
                parents[i] = Some(p);
            }
        }
        Self {
            kinds: tree.nodes.iter().map(|n| n.kind).collect(),
            children,
            parents,
            on: vec![true; tree.nodes.len()],
        }
    }

    /// Only the parts whose ids are in `ids` on (a remembered choice).
    pub fn only(tree: &KitStructure, ids: &[String]) -> Self {
        let wanted: std::collections::HashSet<&str> = ids.iter().map(String::as_str).collect();
        let mut picks = Self::all(tree);
        for (i, node) in tree.nodes.iter().enumerate() {
            picks.on[i] = wanted.contains(node.id.as_str());
        }
        picks
    }

    /// The rows under `row` (not `row` itself), depth first.
    fn below(&self, row: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut stack: Vec<usize> = self.children[row].iter().rev().copied().collect();
        while let Some(r) = stack.pop() {
            out.push(r);
            stack.extend(self.children[r].iter().rev());
        }
        out
    }

    /// `row`'s check box: a part's own state; an assembly's from the parts
    /// under it (an empty assembly shows off).
    pub fn check(&self, row: usize) -> Check {
        if self.kinds[row] == NodeKind::Part {
            return if self.on[row] { Check::On } else { Check::Off };
        }
        let (mut on, mut off) = (false, false);
        for r in self.below(row) {
            if self.kinds[r] == NodeKind::Part {
                if self.on[r] {
                    on = true;
                } else {
                    off = true;
                }
                if on && off {
                    return Check::Mixed;
                }
            }
        }
        if on { Check::On } else { Check::Off }
    }

    /// A click on `row`'s box: a part flips; an assembly turns every part
    /// under it on, or off when they all were on.
    pub fn toggle(&mut self, row: usize) {
        let turn_on = self.check(row) != Check::On;
        self.set(row, turn_on);
    }

    /// Sets `row` (and, for an assembly, every part under it) to `on`.
    pub fn set(&mut self, row: usize, on: bool) {
        self.on[row] = on;
        for r in self.below(row) {
            self.on[r] = on;
        }
    }

    /// Every part on, or every part off.
    pub fn set_all(&mut self, on: bool) {
        self.on.iter_mut().for_each(|v| *v = on);
    }

    /// (parts on, parts in all).
    pub fn counts(&self) -> (usize, usize) {
        let parts = self.kinds.iter().filter(|k| **k == NodeKind::Part);
        let on = self
            .kinds
            .iter()
            .zip(&self.on)
            .filter(|(k, on)| **k == NodeKind::Part && **on)
            .count();
        (on, parts.count())
    }

    /// The `include` option: the ids of the parts that are on, in file
    /// order; `None` when every part is on (the kit then needs no list).
    pub fn include(&self, tree: &KitStructure) -> Option<Vec<String>> {
        let (on, all) = self.counts();
        (on < all).then(|| {
            tree.nodes
                .iter()
                .zip(&self.on)
                .filter(|(n, on)| n.kind == NodeKind::Part && **on)
                .map(|(n, _)| n.id.clone())
                .collect()
        })
    }

    /// The row's parent, by index.
    pub fn parent(&self, row: usize) -> Option<usize> {
        self.parents[row]
    }

    /// The row's children, by index.
    pub fn children(&self, row: usize) -> &[usize] {
        &self.children[row]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rig: Bracket, Leg (Foot, Bolt), Leg 2 (Foot).
    fn rig() -> KitStructure {
        KitStructure::parse(
            r#"{"version":1,"name":"rig","nodes":[
            {"id":"b","parent":null,"name":"Bracket","kind":"part","copies":1},
            {"id":"l1","parent":null,"name":"Leg","kind":"assembly"},
            {"id":"f1","parent":"l1","name":"Foot","kind":"part","copies":2},
            {"id":"t1","parent":"l1","name":"Bolt","kind":"part"},
            {"id":"l2","parent":null,"name":"Leg 2","kind":"assembly"},
            {"id":"f2","parent":"l2","name":"Foot","kind":"part","copies":2}]}"#,
        )
        .unwrap()
    }

    #[test]
    fn structure_files_are_checked() {
        let ok = rig();
        assert_eq!(ok.parts(), 4);
        assert_eq!(ok.nodes[2].copies, 2);
        assert_eq!(ok.nodes[3].copies, 1, "copies default to 1");
        for (text, word) in [
            (r#"{"version":2,"nodes":[]}"#, "version 2"),
            (
                r#"{"version":1,"nodes":[{"id":"a","name":"A","kind":"part"},
                {"id":"a","name":"B","kind":"part"}]}"#,
                "used twice",
            ),
            (
                r#"{"version":1,"nodes":[{"id":"a","parent":"x","name":"A","kind":"part"}]}"#,
                "isn't before it",
            ),
            (
                r#"{"version":1,"nodes":[{"id":"a","name":"A","kind":"part"},
                {"id":"b","parent":"a","name":"B","kind":"part"}]}"#,
                "sits in a part",
            ),
            (
                r#"{"version":1,"nodes":[{"id":"a","name":"A","kind":"assembly"}]}"#,
                "no parts",
            ),
            ("{", "can't be read"),
        ] {
            let e = KitStructure::parse(text).unwrap_err();
            assert!(e.contains(word), "{text}: {e}");
        }
    }

    #[test]
    fn an_assembly_shows_its_parts_and_switches_them_all() {
        let tree = rig();
        let mut p = Picks::all(&tree);
        assert_eq!(p.counts(), (4, 4));
        assert_eq!(p.include(&tree), None, "all on needs no list");
        // A part off makes its assembly mixed.
        p.toggle(3);
        assert_eq!(p.check(3), Check::Off);
        assert_eq!(p.check(1), Check::Mixed);
        // Clicking a mixed assembly turns all its parts on ...
        p.toggle(1);
        assert_eq!(p.check(1), Check::On);
        assert_eq!(p.check(3), Check::On);
        // ... and clicking it again turns them off.
        p.toggle(1);
        assert_eq!(p.check(1), Check::Off);
        assert_eq!((p.check(2), p.check(3)), (Check::Off, Check::Off));
        assert_eq!(p.check(4), Check::On, "the other leg is untouched");
        assert_eq!(p.counts(), (2, 4));
        assert_eq!(p.include(&tree), Some(vec!["b".into(), "f2".into()]));
    }

    #[test]
    fn copies_of_a_part_are_picked_one_by_one() {
        let tree = rig();
        let mut p = Picks::all(&tree);
        p.toggle(2);
        assert_eq!(p.check(5), Check::On, "the other Foot stays on");
    }

    #[test]
    fn a_remembered_choice_comes_back() {
        let tree = rig();
        let p = Picks::only(&tree, &["f1".into(), "gone".into()]);
        assert_eq!(p.counts(), (1, 4));
        assert_eq!(p.check(1), Check::Mixed);
        assert_eq!(p.check(4), Check::Off);
        let mut p = p;
        p.set_all(true);
        assert_eq!(p.include(&tree), None);
        p.set_all(false);
        assert_eq!(p.include(&tree), Some(Vec::new()));
        assert_eq!(p.parent(2), Some(1));
        assert_eq!(p.children(1), &[2, 3]);
    }
}
