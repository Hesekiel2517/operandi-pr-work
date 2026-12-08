//! Where a prim came from in the composed stage, for an imported item's USD
//! origin (docs/USD_DIRECTION.md, step 3; #227).
//!
//! The arcs recorded are the ones between the opened file and the spec that
//! defines the prim: the weakest `def` in its prim stack that isn't reached
//! through an inherit or a specialize (the weakest spec of any kind when no
//! `def` qualifies). `over`s on top, such as a sublayer's, don't move it. Walking that spec's
//! composition node up to the root gives the references, payloads and
//! variant selections in between, outermost first; a spec in a sublayer of
//! its layer stack adds a sublayer arc last.
use openusd::{pcp, sdf, usd};
use serde_json::{Value as J, json};
use std::path::Path;

/// The arcs that brought `prim` in, as the description's `arcs` list.
/// Empty for a prim defined in the opened file itself.
pub(crate) fn arcs(stage: &usd::Stage, prim: &usd::Prim, root_dir: &Path) -> Vec<J> {
    let Ok(sites) = prim.prim_stack() else {
        return Vec::new();
    };
    let index = prim.prim_index();
    let Ok(graph) = index.graph() else {
        return Vec::new();
    };
    let root_layer = stage.root_layer().identifier().to_string();
    // The defining specs first, each weakest first.
    let is_def = |site: &usd::SpecSite| {
        site.layer.try_borrow().ok().and_then(|l| {
            l.prim(&site.path)
                .ok()
                .flatten()
                .and_then(|p| p.specifier())
        }) == Some(sdf::Specifier::Def)
    };
    let defs = sites.iter().rev().filter(|s| is_def(s));
    let others = sites.iter().rev().filter(|s| !is_def(s));
    for site in defs.chain(others) {
        let Ok(Some(id)) = index.with(|view| {
            view.node_providing_spec(&site.layer, &site.path)
                .map(|n| n.id())
        }) else {
            continue;
        };
        let mut chain = Vec::new();
        let mut at = Some(id);
        let mut through_class = false;
        while let Some(n) = at {
            let node = graph.node(n);
            if matches!(node.arc(), pcp::ArcType::Inherit | pcp::ArcType::Specialize) {
                through_class = true;
                break;
            }
            chain.push(n);
            at = node.parent();
        }
        if through_class {
            continue;
        }
        chain.reverse();
        let mut out = Vec::new();
        for &n in &chain {
            let node = graph.node(n);
            let parent_depth = node
                .parent()
                .map_or(0, |p| prim_depth(graph.node(p).path().as_str()));
            match node.arc() {
                pcp::ArcType::Reference | pcp::ArcType::Payload => {
                    let stack_root = stage
                        .node_layer_stack(node)
                        .and_then(|members| members.first().map(|m| m.0))
                        .and_then(|l| stage.layer_identifier(l))
                        .unwrap_or_default();
                    let asset = if stack_root == root_layer {
                        String::new()
                    } else {
                        portable(&stack_root, root_dir)
                    };
                    let below = parent_depth.saturating_sub(usize::from(node.namespace_depth()));
                    let target = strip_elements(&plain(node.path().as_str()), below);
                    let kind = if node.arc() == pcp::ArcType::Payload {
                        "payload"
                    } else {
                        "reference"
                    };
                    out.push(json!({"kind": kind, "asset": asset, "prim": target}));
                }
                pcp::ArcType::Variant => {
                    if let Some((set, selection)) = last_selection(node.path().as_str()) {
                        out.push(json!({"kind": "variant", "set": set, "selection": selection}));
                    }
                }
                _ => {}
            }
        }
        // A spec in a sublayer of the node's layer stack.
        let layer = site.layer.identifier().to_string();
        let stack_root = chain
            .last()
            .and_then(|&n| stage.node_layer_stack(graph.node(n)))
            .and_then(|members| members.first().map(|m| m.0))
            .and_then(|l| stage.layer_identifier(l))
            .unwrap_or_default();
        if !stack_root.is_empty() && layer != stack_root {
            out.push(json!({"kind": "sublayer", "layer": portable(&layer, root_dir)}));
        }
        return out;
    }
    Vec::new()
}

/// `path` without its variant selections (`/A{v=x}B` -> `/A/B`).
fn plain(path: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for c in path.chars() {
        match c {
            '{' => {
                depth += 1;
                if !out.ends_with('/') {
                    out.push('/');
                }
            }
            '}' => depth -= 1,
            _ if depth > 0 => {}
            _ => out.push(c),
        }
    }
    out.trim_end_matches('/').to_string()
}

/// How many prim names `path` has (variant selections aren't names).
fn prim_depth(path: &str) -> usize {
    plain(path).split('/').filter(|s| !s.is_empty()).count()
}

/// `path` less its last `n` prim names.
fn strip_elements(path: &str, n: usize) -> String {
    let names: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let keep = names.len().saturating_sub(n);
    if keep == 0 {
        return "/".into();
    }
    format!("/{}", names[..keep].join("/"))
}

/// The last variant selection in `path`, as (set, selection).
fn last_selection(path: &str) -> Option<(String, String)> {
    let open = path.rfind('{')?;
    let close = path[open..].find('}')? + open;
    let (set, selection) = path[open + 1..close].split_once('=')?;
    Some((set.to_string(), selection.to_string()))
}

/// A layer identifier as an asset path: relative to the opened file's
/// folder when it lies below it (so a project folder can move), otherwise
/// as it is.
fn portable(identifier: &str, root_dir: &Path) -> String {
    match Path::new(identifier).strip_prefix(root_dir) {
        Ok(rel) if !root_dir.as_os_str().is_empty() => {
            format!("./{}", rel.to_string_lossy().replace('\\', "/"))
        }
        _ => identifier.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_lose_their_variant_selections() {
        assert_eq!(plain("/World/Table{size=round}Top"), "/World/Table/Top");
        assert_eq!(plain("/World/Table{size=round}"), "/World/Table");
        assert_eq!(prim_depth("/World/Table{size=round}Top"), 3);
        assert_eq!(strip_elements("/Chair/Seat", 1), "/Chair");
        assert_eq!(
            last_selection("/World/Table{size=round}Top"),
            Some(("size".into(), "round".into()))
        );
    }
}
