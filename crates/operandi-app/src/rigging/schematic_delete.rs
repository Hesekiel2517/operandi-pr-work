//! What Delete does to selected nodes (Sylvain, 2026-12-17; NG-200): a
//! node that references an item is deleted from every page and the item
//! stays in the scene; any other node
//! is deleted for good with all it holds: a rig piece is removed from the
//! rig, a group goes with everything inside it (its pieces deleted, its
//! groups ungrouped, its items off the page).

use std::collections::BTreeSet;

use operandi_core::Scene;
use operandi_core::rigging::graph_groups;
use operandi_core::schematic_pages::PageId;

/// The lines Delete runs for `nodes`, and what it did.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct NodeDelete {
    /// Item nodes to take off the current page (the items stay).
    pub off_page: Vec<String>,
    /// The same item nodes on other saved pages: (page id, keys).
    pub other_pages: Vec<(u64, Vec<String>)>,
    /// Groups to dissolve, innermost first.
    pub groups: Vec<u64>,
    /// Rig pieces to delete.
    pub pieces: Vec<u64>,
}

/// The groups `id` holds at any depth, and itself, innermost first.
fn nested(scene: &Scene, id: u64) -> Vec<u64> {
    let mut all: Vec<u64> = graph_groups::groups(scene)
        .iter()
        .filter(|g| {
            g.id == id
                || graph_groups::ancestors(scene, &graph_groups::group_key(g.id)).contains(&id)
        })
        .map(|g| g.id)
        .collect();
    let depth = |g: &u64| graph_groups::ancestors(scene, &graph_groups::group_key(*g)).len();
    all.sort_by_key(|g| std::cmp::Reverse(depth(g)));
    all
}

/// Sorts `nodes` into what Delete takes off the page and what it deletes.
pub(crate) fn plan(scene: &Scene, page: PageId, nodes: &[String]) -> NodeDelete {
    let mut out = NodeDelete::default();
    let mut keys: Vec<String> = vec![];
    for k in nodes {
        match graph_groups::parse_key(k) {
            Some(id) => {
                for g in nested(scene, id) {
                    if !out.groups.contains(&g) {
                        out.groups.push(g);
                        if let Some(group) = graph_groups::group(scene, g) {
                            keys.extend(group.members.iter().cloned());
                        }
                    }
                }
            }
            None => keys.push(k.clone()),
        }
    }
    let mut seen = BTreeSet::new();
    let mut items_elsewhere: Vec<String> = vec![];
    for k in keys.into_iter().filter(|k| seen.insert(k.clone())) {
        if let Some(id) = k.strip_prefix("piece:").and_then(|id| id.parse().ok()) {
            out.pieces.push(id);
        } else if page != PageId::Unplaced {
            // The Unplaced page shows pieces with their items; taking an
            // item off it would only save it as a new page.
            out.off_page.push(k);
        } else {
            items_elsewhere.push(k);
        }
    }
    items_elsewhere.extend(out.off_page.iter().cloned());
    for ws in &scene.animation.rig.workspaces {
        if page == PageId::Saved(ws.id) {
            continue;
        }
        let here: Vec<String> = items_elsewhere
            .iter()
            .filter(|k| ws.nodes.iter().any(|n| &n.key == *k))
            .cloned()
            .collect();
        if !here.is_empty() {
            out.other_pages.push((ws.id, here));
        }
    }
    out
}

impl NodeDelete {
    /// How many item nodes go, counted once however many pages held them.
    pub(crate) fn item_nodes(&self) -> usize {
        let mut keys: BTreeSet<&String> = self.off_page.iter().collect();
        keys.extend(self.other_pages.iter().flat_map(|(_, k)| k));
        keys.len()
    }

    /// The command lines, groups first so no group names a deleted piece;
    /// the page removal comes back separately (it needs the page saved).
    pub(crate) fn lines(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .other_pages
            .iter()
            .map(|(ws, keys)| {
                format!(
                    "operandi.rig.schematicRemove workspace:{ws} nodes:{{{}}}",
                    keys.join(",")
                )
            })
            .collect();
        out.extend(
            self.groups
                .iter()
                .map(|g| format!("operandi.graph.ungroup group:{g}")),
        );
        out.extend(
            self.pieces
                .iter()
                .map(|p| format!("operandi.rig.remove piece:{p}")),
        );
        out
    }
}
