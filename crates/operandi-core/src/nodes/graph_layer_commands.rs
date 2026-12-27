//! The `operandi.graph.*` edits on a Node Material layer's MaterialX graph:
//! `level:mtlx:<graph id>`, or `level:mtlxgroup:<graph id>-n<k>` inside its
//! `k`th node graph (NG-360, NG-311a). Each runs one [`GraphEdit`], which
//! is what the Schematic sends too, so a script and the mouse get the same
//! result, the same undo step and the same refusals.
use super::graph_layer_edit::{Gesture, GraphEdit};
use super::graph_layer_wires::ADD_LABEL;
use crate::materialx::source::NodeAt;
use crate::shader_tree::{ShaderTree, ShaderTreeEdit};
use crate::{Command, Editor};
use serde_json::{Value, json};

type Args = serde_json::Map<String, Value>;

/// One MaterialX position unit in canvas units, across and down: a node
/// with the gap after it. The commands and the Schematic speak canvas units.
const UNIT: [f64; 2] = [220., 120.];

/// The graph a level shows, and the node graph inside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphLevel {
    pub graph: u64,
    pub nodegraph: Option<String>,
    /// The material the graph ends in: the level's `level:output`.
    pub material: String,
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
    let stored = tree.node_graphs.get(graph);
    let material = stored
        .and_then(|g| g.materialx.as_ref())
        .map(|m| m.material.clone())
        .unwrap_or_default();
    Some(GraphLevel {
        graph,
        nodegraph,
        material,
    })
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
    /// The node a key names on this level: `free:<name>`, `group:<name>` for
    /// a node graph, or `level:output` for the material.
    pub fn node(&self, key: &str) -> Result<NodeAt, String> {
        if key == "level:output" && self.nodegraph.is_none() {
            return Ok(NodeAt::top(&self.material));
        }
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

/// A list argument, `{a,b}` or `a,b`.
fn list<'a>(a: &'a Args, k: &str, what: &str) -> Result<Vec<&'a str>, String> {
    let text = need(a, k, what)?;
    let text = text
        .strip_prefix('{')
        .and_then(|t| t.strip_suffix('}'))
        .unwrap_or(text);
    Ok(text
        .split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .collect())
}

/// A list of numbers, one per node: a number, or `{1,2}`.
fn numbers(a: &Args, k: &str) -> Result<Vec<f64>, String> {
    if let Some(n) = a.get(k).and_then(Value::as_f64) {
        return Ok(vec![n]);
    }
    list(a, k, "one number per node")?
        .iter()
        .map(|t| t.parse().map_err(|_| format!("{k} is a number, not {t}")))
        .collect()
}

/// A canvas place in MaterialX units.
fn to_units(along: f64, across: f64) -> [f64; 2] {
    [along / UNIT[0], across / UNIT[1]]
}

/// `graph.add kind:<category>:<type>`, as `graph.kinds` lists them.
fn add(a: &Args, at: &GraphLevel) -> Result<GraphEdit, String> {
    let kind = need(a, "kind", "a node kind, graph.kinds lists them")?;
    let kind = kind.strip_prefix("free:").unwrap_or(kind);
    let (category, ty) = kind
        .split_once(':')
        .ok_or_else(|| format!("A kind is <node>:<type>, such as noise3d:color3, not {kind}"))?;
    let place = match (a.get("along"), a.get("across")) {
        (None, None) => [0., 0.],
        (Some(_), Some(_)) => match (&numbers(a, "along")?[..], &numbers(a, "across")?[..]) {
            ([x], [y]) => to_units(*x, *y),
            _ => return Err("Give one along and one across".into()),
        },
        _ => return Err("Give both along and across, or neither".into()),
    };
    Ok(GraphEdit::Add {
        nodegraph: at.nodegraph.clone(),
        category: category.into(),
        ty: ty.into(),
        name: a.get("name").and_then(Value::as_str).map(String::from),
        at: place,
    })
}

fn place(a: &Args, at: &GraphLevel) -> Result<GraphEdit, String> {
    let nodes = list(a, "nodes", "{free:Noise,free:Mix}")?;
    let (along, across) = (numbers(a, "along")?, numbers(a, "across")?);
    if along.len() != nodes.len() || across.len() != nodes.len() {
        return Err("Give one along and one across per node".into());
    }
    let places = nodes.iter().zip(along.iter().zip(&across));
    Ok(GraphEdit::Move(
        places
            .map(|(n, (x, y))| Ok((at.node(n)?, to_units(*x, *y))))
            .collect::<Result<_, String>>()?,
    ))
}

fn connect(a: &Args, at: &GraphLevel) -> Result<GraphEdit, String> {
    let (from, output) = at.port(need(a, "from", "an output, <node>.<port>")?)?;
    let (to, input) = at.port(need(a, "to", "an input, <node>.<port>")?)?;
    Ok(GraphEdit::Connect {
        from,
        output,
        to,
        input,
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
        "operandi.graph.connect" => connect(a, at),
        "operandi.graph.disconnect" => {
            let ends = list(a, "to", "an input, <node>.<port>")?;
            let ends = ends.iter().map(|t| at.port(t)).collect::<Result<_, _>>()?;
            Ok(GraphEdit::Disconnect(ends))
        }
        "operandi.graph.add" => add(a, at),
        "operandi.graph.delete" => {
            let nodes = list(a, "nodes", "{free:Noise,free:Mix}")?;
            let nodes = nodes.iter().map(|n| at.node(n)).collect::<Result<_, _>>()?;
            Ok(GraphEdit::Delete(nodes))
        }
        "operandi.graph.place" => place(a, at),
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
        let adds = matches!(edit, GraphEdit::Add { .. });
        e.dispatch(Command::ShaderTree(ShaderTreeEdit::Graph {
            graph: at.graph,
            edit,
            gesture: Gesture::Once,
        }))?;
        if adds && let Some(step) = e.history.undo.last() {
            // The step is named after the node; its key goes to the caller.
            let name = step.label.trim_start_matches(ADD_LABEL);
            e.command_note = Some(format!("Added free:{name}"));
        }
        Ok(())
    }))
}

/// `graph.canConnect` on a MaterialX graph's level: the wire is tried on a
/// copy of the graph, so the answer is the edit's own.
pub fn can_connect(e: &Editor, a: &Args) -> Option<Result<Value, String>> {
    let tree = &e.scene.shader_tree;
    let at = match level(tree, a)? {
        Ok(at) => at,
        Err(reason) => return Some(Err(reason)),
    };
    Some(connect(a, &at).map(|edit| {
        let text = |k: &str| a.get(k).and_then(Value::as_str).unwrap_or_default().trim();
        match tree.clone().edit_graph(at.graph, &edit) {
            Ok(_) => json!({
                "ok": true,
                "line": format!(
                    "operandi.graph.connect level:{} from:{} to:{}",
                    text("level"),
                    text("from"),
                    text("to")
                ),
            }),
            Err(reason) => json!({ "ok": false, "reason": reason }),
        }
    }))
}

#[cfg(test)]
#[path = "graph_layer_commands_tests.rs"]
mod tests;
