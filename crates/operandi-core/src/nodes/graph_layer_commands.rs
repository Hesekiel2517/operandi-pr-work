//! The `operandi.graph.*` edits on a Node Material layer's MaterialX graph:
//! `level:mtlx:<graph id>`, or `level:mtlxgroup:<graph id>-n<k>` inside its
//! `k`th node graph (NG-360, NG-311a). Each runs one [`GraphEdit`], which
//! is what the Schematic sends too, so a script and the mouse get the same
//! result, the same undo step and the same refusals.
use super::graph_layer_edit::{Gesture, GraphEdit};
use crate::materialx::source::NodeAt;
use crate::shader_tree::{ShaderTree, ShaderTreeEdit};
use crate::{Command, Editor};
use serde_json::Value;

type Args = serde_json::Map<String, Value>;

/// The graph a level shows, and the node graph inside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphLevel {
    pub graph: u64,
    pub nodegraph: Option<String>,
}

/// The level argument as a MaterialX graph's; `None` when it names another
/// kind of level.
pub fn level(tree: &ShaderTree, a: &Args) -> Option<Result<GraphLevel, String>> {
    let text = a.get("level")?.as_str()?.trim();
    let (domain, id) = text.split_once(':')?;
    if !matches!(domain, "mtlx" | "mtlxgroup") {
        return None;
    }
    let (id, step) = match id.split_once('-') {
        Some((id, step)) => (id, Some(step)),
        None => (id, None),
    };
    Some(find(tree, domain, id, step).ok_or_else(|| format!("There is no level {text}")))
}

fn find(tree: &ShaderTree, domain: &str, id: &str, step: Option<&str>) -> Option<GraphLevel> {
    let graph = id.parse().ok()?;
    if (domain == "mtlxgroup") != step.is_some() {
        return None;
    }
    let nodegraph = match step {
        None => None,
        Some(s) => {
            let at: usize = s.strip_prefix('n')?.parse().ok()?;
            Some(nodegraphs(tree, graph)?.get(at)?.clone())
        }
    };
    Some(GraphLevel { graph, nodegraph })
}

/// The node graphs of graph `graph`, in the order its view shows them: the
/// `k` of a level's address.
fn nodegraphs(tree: &ShaderTree, graph: u64) -> Option<Vec<String>> {
    let stored = tree.node_graphs.get(graph)?.materialx.as_ref()?;
    let doc = stored.document().ok()?;
    let view = crate::materialx::view::graph(&doc, Some(&stored.material)).ok()?;
    let mut out: Vec<String> = Vec::new();
    for (g, _) in view.nodes.iter().filter_map(|n| n.name.split_once('/')) {
        if !out.iter().any(|x| x == g) {
            out.push(g.to_string());
        }
    }
    Some(out)
}

impl GraphLevel {
    /// The node a key names on this level: `free:<name>`, or
    /// `group:<name>` for a node graph.
    pub fn node(&self, key: &str) -> Result<NodeAt, String> {
        let name = key
            .strip_prefix("free:")
            .or_else(|| key.strip_prefix("group:"))
            .filter(|n| !n.is_empty())
            .ok_or_else(|| {
                format!(
                    "There's no node {key} on this level: nodes are free:<name> or group:<name>"
                )
            })?;
        Ok(NodeAt {
            nodegraph: self.nodegraph.clone(),
            name: name.to_string(),
        })
    }

    /// `<key>.<port>` as a node and its port. MaterialX names have no dots.
    pub fn port(&self, text: &str) -> Result<(NodeAt, String), String> {
        let (key, port) = text
            .trim()
            .split_once('.')
            .filter(|(n, p)| !n.is_empty() && !p.is_empty())
            .ok_or_else(|| {
                format!("A port is <node>.<port>, such as free:Noise.amplitude, not {text}")
            })?;
        Ok((self.node(key)?, port.to_string()))
    }
}

/// A required text argument.
fn need<'a>(a: &'a Args, k: &str, what: &str) -> Result<&'a str, String> {
    a.get(k)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("Give {k} ({what})"))
}

/// A value argument as MaterialX text: a number, `{0.5,0.5,0.5}`, a list of
/// numbers, true or false, or text.
fn value_text(v: &Value) -> Result<String, String> {
    Ok(match v {
        Value::String(s) => {
            let s = s.trim();
            s.strip_prefix('{')
                .and_then(|s| s.strip_suffix('}'))
                .unwrap_or(s)
                .to_string()
        }
        Value::Number(_) | Value::Bool(_) => v.to_string(),
        Value::Array(list) => list
            .iter()
            .map(value_text)
            .collect::<Result<Vec<_>, _>>()?
            .join(", "),
        _ => return Err("Give value (a number, {0.5,0.5,0.5}, true, false or text)".into()),
    })
}

/// The edit a line asks for on `at`.
fn edit(name: &str, a: &Args, at: &GraphLevel) -> Result<GraphEdit, String> {
    match name {
        "operandi.graph.set" => {
            let (node, input) = at.port(need(a, "port", "an input, <node>.<port>")?)?;
            let reset = a.get("reset").and_then(Value::as_bool).unwrap_or(false);
            let value = match a.get("value") {
                Some(_) if reset => return Err("Give value or reset:true, not both".into()),
                None if reset => None,
                None => return Err("Give value, or reset:true for the default".into()),
                Some(v) => Some(value_text(v)?),
            };
            Ok(GraphEdit::SetValue { node, input, value })
        }
        _ => Err(format!(
            "{} isn't available on a material graph yet",
            name.trim_start_matches("operandi.graph.")
        )),
    }
}

/// Runs a `graph.*` edit on a MaterialX graph's level; `None` when the
/// level is another domain's.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Option<Result<(), String>> {
    let at = match level(&e.scene.shader_tree, a)? {
        Ok(at) => at,
        Err(reason) => return Some(Err(reason)),
    };
    Some(edit(name, a, &at).and_then(|edit| {
        e.dispatch(Command::ShaderTree(ShaderTreeEdit::Graph {
            graph: at.graph,
            edit,
            gesture: Gesture::Once,
        }))
    }))
}
