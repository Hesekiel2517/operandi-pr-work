//! A mesh item's Mesh Stack as a node graph level, `stack:<item id>`
//! (node graph plan 4.1, #1403; spec page 05 section 4, NG-279..281,
//! NG-286, NG-360).
//!
//! The graph is a second view of the stack, never data of its own:
//!
//! - **Base Mesh** (`base`) and **Result** (`result`) are locked nodes;
//! - each step is a node (`op:<op id>`) with a `mesh` input and output, in
//!   stack order: the main chain **is** the stack order (NG-280);
//! - a step that reads other mesh items (Boolean's driver, Merge Meshes'
//!   sources...) has one more `mesh` input per item field, wired from a
//!   **linked item** node (`item:<id>`, NG-281);
//! - a step turned off is a disabled node; a failed one is broken, with
//!   its reason (NG-286, page 05's Failure row).
//!
//! Edits become the Mesh Stack's own command lines, so undo, loop checks
//! and saving work as they do in the list: rewiring the chain moves a
//! step (`item.parent ... position:`), wiring a linked item sets the
//! step's item field (`item.channel`). A branch inside one stack, which
//! the list can't show, is refused for now (Sylvain, 2026-12-13, Q21;
//! NG-251).
//!
//! Nothing here depends on the rig's graph code: the `graph.*` commands
//! (`rigging/graph_query.rs`, `graph_edit.rs`) hand `stack:` levels here.

use crate::Editor;
use crate::meshops::mesh_stack::{MeshOp, OpStatus, op_labels};
use crate::meshops::meshop_types::FieldKind;
use serde_json::{Value, json};

type Args = serde_json::Map<String, Value>;

/// The domain word in a stack level's address (NG-360).
pub const STACK: &str = "stack";
/// The Base Mesh node's key.
pub const BASE: &str = "base";
/// The Result node's key.
pub const RESULT: &str = "result";
/// The main chain's port on every node (NG-280).
pub const MESH: &str = "mesh";

/// Why a branch inside one stack is refused (NG-281, NG-251).
const NO_BRANCH: &str = "A step can't read another step of the same Mesh Stack: the list can't show a branch (NG-281). Wire in another mesh item instead";
/// Why a chain wire can't just be taken away.
const CHAIN_STAYS: &str =
    "The chain is the stack order: wire the step somewhere else to move it, or delete the step";

/// The item a `stack:<id>` level shows; `None` for another level.
pub fn level_item(level: &str) -> Option<Result<u64, String>> {
    let id = level.trim().strip_prefix(STACK)?.strip_prefix(':')?;
    Some(
        id.parse::<u64>()
            .map_err(|_| format!("\"{level}\" has no item id after stack:")),
    )
}

/// The level argument when it names a stack level.
pub fn level_of(a: &Args) -> Option<Result<u64, String>> {
    level_item(a.get("level")?.as_str()?)
}

/// `stack:<id>` for item `id`.
pub fn address(item: u64) -> String {
    format!("{STACK}:{item}")
}

/// A step node's key.
pub fn op_key(op: u64) -> String {
    format!("op:{op}")
}

/// A linked item node's key.
pub fn item_key(item: u64) -> String {
    format!("item:{item}")
}

/// One node of a stack level.
#[derive(Clone, Debug, PartialEq)]
pub struct StackNode {
    pub key: String,
    pub label: String,
    /// `base`, `step`, `result` or `item`.
    pub role: &'static str,
    /// A step's op type (`boolean.meshop.item`).
    pub kind: Option<String>,
    /// Base Mesh and Result can't be deleted or moved off the chain.
    pub locked: bool,
    /// False for a step turned off (NG-286).
    pub enabled: bool,
    /// A failed step's reason (passed through).
    pub broken: Option<String>,
    /// Input port names (`mesh`, then one per item field).
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
}

/// One wire: `from` node's port into `to` node's port.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StackWire {
    pub from: String,
    pub from_port: String,
    pub to: String,
    pub to_port: String,
}

/// A stack level: nodes in chain order (Base Mesh, steps, Result), then
/// the linked items.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StackGraph {
    pub item: u64,
    pub nodes: Vec<StackNode>,
    pub wires: Vec<StackWire>,
}

/// The items mesh items with a Mesh Stack: the stack levels.
pub fn levels(e: &Editor) -> Vec<(u64, String)> {
    e.scene
        .items
        .iter()
        .filter(|i| i.mesh_stack.as_ref().is_some_and(|s| !s.ops.is_empty()))
        .map(|i| (i.id, i.name.clone()))
        .collect()
}

/// A step's item fields: the ones that read another mesh (Item, Items).
fn item_fields(op: &MeshOp) -> Vec<(String, Vec<u64>)> {
    let Some(def) = op.kind.def() else {
        return Vec::new();
    };
    let values = op.kind.values();
    def.fields()
        .iter()
        .filter_map(|f| {
            let v = &values[f.key.as_ref()];
            let ids: Vec<u64> = match f.kind {
                FieldKind::Item => v.as_u64().into_iter().collect(),
                FieldKind::Items => v.as_array()?.iter().filter_map(Value::as_u64).collect(),
                _ => return None,
            };
            Some((
                f.key.as_ref().to_owned(),
                ids.into_iter().filter(|&id| id != 0).collect(),
            ))
        })
        .collect()
}

fn chain_node(
    key: &str,
    label: &str,
    role: &'static str,
    inputs: &[&str],
    outputs: &[&str],
) -> StackNode {
    StackNode {
        key: key.into(),
        label: label.into(),
        role,
        kind: None,
        locked: true,
        enabled: true,
        broken: None,
        inputs: inputs.iter().map(|s| (*s).to_owned()).collect(),
        outputs: outputs.iter().map(|s| (*s).to_owned()).collect(),
    }
}

/// The stack level of mesh item `item`.
pub fn build(e: &Editor, item: u64) -> Result<StackGraph, String> {
    let it = e
        .scene
        .item(item)
        .ok_or(format!("There is no item {item}"))?;
    let stack = it
        .mesh_stack
        .as_ref()
        .filter(|s| !s.ops.is_empty())
        .ok_or(format!("{} has no Mesh Stack", it.name))?;
    let statuses = e.stack_result(item).map(|r| r.statuses).unwrap_or_default();
    let labels = op_labels(&stack.ops);
    let mut g = StackGraph {
        item,
        ..Default::default()
    };
    g.nodes
        .push(chain_node(BASE, "Base Mesh", "base", &[], &[MESH]));
    let mut linked: Vec<u64> = Vec::new();
    let mut previous = BASE.to_owned();
    for (i, op) in stack.ops.iter().enumerate() {
        let key = op_key(op.id);
        let fields = item_fields(op);
        let mut inputs = vec![MESH.to_owned()];
        for (field, ids) in &fields {
            inputs.push(field.clone());
            for id in ids {
                if !linked.contains(id) {
                    linked.push(*id);
                }
                g.wires.push(StackWire {
                    from: item_key(*id),
                    from_port: MESH.into(),
                    to: key.clone(),
                    to_port: field.clone(),
                });
            }
        }
        g.nodes.push(StackNode {
            key: key.clone(),
            label: labels[i].clone(),
            role: "step",
            kind: Some(op.kind.type_id().to_owned()),
            locked: false,
            enabled: op.enabled,
            broken: match statuses.get(i) {
                Some(OpStatus::Failed(reason)) => Some(reason.clone()),
                _ => None,
            },
            inputs,
            outputs: vec![MESH.into()],
        });
        g.wires.push(chain_wire(&previous, &key));
        previous = key;
    }
    g.nodes
        .push(chain_node(RESULT, "Result", "result", &[MESH], &[]));
    g.wires.push(chain_wire(&previous, RESULT));
    for id in linked {
        let label = e
            .scene
            .item(id)
            .map_or(format!("Item {id} (missing)"), |i| i.name.clone());
        g.nodes.push(StackNode {
            key: item_key(id),
            label,
            role: "item",
            kind: None,
            locked: false,
            enabled: true,
            broken: None,
            inputs: Vec::new(),
            outputs: vec![MESH.into()],
        });
    }
    Ok(g)
}

fn chain_wire(from: &str, to: &str) -> StackWire {
    StackWire {
        from: from.into(),
        from_port: MESH.into(),
        to: to.into(),
        to_port: MESH.into(),
    }
}

impl StackGraph {
    /// With a linked item node for each `item:<id>` port in `ends` that
    /// isn't linked yet, so a wire can bring that item in (NG-281).
    pub fn with_item_ends(mut self, e: &Editor, ends: &[&str]) -> Self {
        for end in ends {
            let node = end.rsplit_once('.').map_or(*end, |(n, _)| n);
            let Some(id) = node
                .strip_prefix("item:")
                .and_then(|i| i.parse::<u64>().ok())
            else {
                continue;
            };
            if self.node(node).is_some() {
                continue;
            }
            if let Some(it) = e.scene.item(id) {
                self.nodes.push(StackNode {
                    key: node.to_owned(),
                    label: it.name.clone(),
                    role: "item",
                    kind: None,
                    locked: false,
                    enabled: true,
                    broken: None,
                    inputs: Vec::new(),
                    outputs: vec![MESH.into()],
                });
            }
        }
        self
    }

    pub fn node(&self, key: &str) -> Option<&StackNode> {
        self.nodes.iter().find(|n| n.key == key)
    }

    /// The level as `operandi.graph.query` answers it.
    pub fn to_json(&self) -> Value {
        let nodes: Vec<Value> = self
            .nodes
            .iter()
            .map(|n| {
                let ports = |list: &[String]| -> Vec<Value> {
                    list.iter()
                        .map(|p| json!({ "name": p, "type": MESH }))
                        .collect()
                };
                json!({
                    "key": n.key,
                    "label": n.label,
                    "role": n.role,
                    "kind": n.kind,
                    "locked": n.locked,
                    "enabled": n.enabled,
                    "broken": n.broken,
                    "inputs": ports(&n.inputs),
                    "outputs": ports(&n.outputs),
                })
            })
            .collect();
        let wires: Vec<Value> = self
            .wires
            .iter()
            .map(|w| json!({ "from": format!("{}.{}", w.from, w.from_port), "to": format!("{}.{}", w.to, w.to_port) }))
            .collect();
        json!({ "level": address(self.item), "nodes": nodes, "wires": wires })
    }
}

/// `node.port` split at the last dot.
fn port(text: &str) -> Result<(String, String), String> {
    text.trim()
        .rsplit_once('.')
        .map(|(n, p)| (n.to_owned(), p.to_owned()))
        .ok_or(format!("Write a port as node.port, not {text}"))
}

/// The step id in `op:<id>`.
fn op_id(key: &str) -> Option<u64> {
    key.strip_prefix("op:")?.parse().ok()
}

/// A step's line target, `op:<item>:<op>`.
fn op_ref(item: u64, op: u64) -> String {
    format!("op:{item}:{op}")
}

/// What wiring `from` into `to` on the stack level does: the label and
/// command lines of one undo step, or why it's refused.
pub fn connect(g: &StackGraph, from: &str, to: &str) -> Result<(String, Vec<String>), String> {
    let (from_node, from_port) = port(from)?;
    let (to_node, to_port) = port(to)?;
    let source = g
        .node(&from_node)
        .ok_or(format!("No node {from_node} on {}", address(g.item)))?;
    let target = g
        .node(&to_node)
        .ok_or(format!("No node {to_node} on {}", address(g.item)))?;
    if !source.outputs.contains(&from_port) {
        return Err(format!("{from_node} has no output {from_port}"));
    }
    if !target.inputs.contains(&to_port) {
        return Err(format!("{to_node} has no input {to_port}"));
    }
    if from_node == to_node {
        return Err("A node can't feed itself".into());
    }
    if to_port == MESH {
        return reorder(g, source, target);
    }
    // An item field: only another mesh item may feed it (NG-281).
    let Some(linked) = from_node
        .strip_prefix("item:")
        .and_then(|i| i.parse::<u64>().ok())
    else {
        return Err(NO_BRANCH.into());
    };
    link(g, linked, target, &to_port, true)
}

/// Rewiring the main chain moves a step (NG-280).
fn reorder(
    g: &StackGraph,
    source: &StackNode,
    target: &StackNode,
) -> Result<(String, Vec<String>), String> {
    let steps: Vec<u64> = g.nodes.iter().filter_map(|n| op_id(&n.key)).collect();
    let line = |op: u64, position: usize| {
        format!(
            "item.parent item:{} position:{position}",
            op_ref(g.item, op)
        )
    };
    let label = "Move Mesh Operation".to_owned();
    match (source.role, target.role) {
        // The Base Mesh into a step: that step goes first.
        ("base", "step") => {
            let op = op_id(&target.key).expect("a step");
            Ok((label, vec![line(op, 0)]))
        }
        // A step into another step, or into Result: it goes right below.
        ("step", "step" | "result") => {
            let op = op_id(&source.key).expect("a step");
            let rest: Vec<u64> = steps.iter().copied().filter(|&s| s != op).collect();
            let position = match op_id(&target.key) {
                Some(t) => rest.iter().position(|&s| s == t).expect("on the chain"),
                None => rest.len(),
            };
            Ok((label, vec![line(op, position)]))
        }
        ("item", _) => Err(format!(
            "{} feeds a step's item input, not the chain: wire it into one of the step's other inputs",
            source.label
        )),
        ("base", "result") => Err(
            "Base Mesh reaches Result through the steps: delete the steps to show it as is".into(),
        ),
        _ => Err(CHAIN_STAYS.into()),
    }
}

/// The ids wired into step `target`'s item field `field`.
fn wired(g: &StackGraph, target: &StackNode, field: &str) -> Vec<u64> {
    g.wires
        .iter()
        .filter(|w| w.to == target.key && w.to_port == field)
        .filter_map(|w| w.from.strip_prefix("item:")?.parse().ok())
        .collect()
}

/// Whether step `target`'s item field `field` keeps a list (Items) rather
/// than one item (Item).
fn field_is_list(target: &StackNode, field: &str) -> bool {
    target
        .kind
        .as_deref()
        .and_then(crate::meshops::meshop_types::op_def)
        .is_some_and(|def| {
            def.fields()
                .iter()
                .any(|f| f.key.as_ref() == field && f.kind == FieldKind::Items)
        })
}

/// The line that sets step `target`'s item field to `ids`.
fn field_line(g: &StackGraph, target: &StackNode, field: &str, ids: &[u64]) -> String {
    let op = op_id(&target.key).expect("a step");
    let value = if field_is_list(target, field) {
        // Quoted, so the line keeps the list as one JSON value.
        format!("\"{}\"", serde_json::to_string(ids).expect("ids"))
    } else {
        ids.last().copied().unwrap_or(0).to_string()
    };
    format!(
        "item.channel name:{field} value:{value} item:{}",
        op_ref(g.item, op)
    )
}

/// Set (or clear) linked item `linked` on step `target`'s item field.
fn link(
    g: &StackGraph,
    linked: u64,
    target: &StackNode,
    field: &str,
    on: bool,
) -> Result<(String, Vec<String>), String> {
    if op_id(&target.key).is_none() {
        return Err(format!("{} has no item inputs", target.label));
    }
    if linked == g.item && on {
        return Err("A Mesh Stack can't read its own item".into());
    }
    let mut ids = wired(g, target, field);
    ids.retain(|&id| id != linked);
    if on {
        ids.push(linked);
    }
    let label = if on {
        "Link Mesh Item"
    } else {
        "Unlink Mesh Item"
    };
    Ok((label.into(), vec![field_line(g, target, field, &ids)]))
}

/// What taking the wire into `to` away does; `from` picks one when the
/// input takes several (Merge Meshes' sources).
pub fn disconnect(
    g: &StackGraph,
    from: Option<&str>,
    to: &str,
) -> Result<(String, Vec<String>), String> {
    let (to_node, to_port) = port(to)?;
    let target = g
        .node(&to_node)
        .ok_or(format!("No node {to_node} on {}", address(g.item)))?;
    if to_port == MESH {
        return Err(CHAIN_STAYS.into());
    }
    let into: Vec<&StackWire> = g
        .wires
        .iter()
        .filter(|w| w.to == to_node && w.to_port == to_port)
        .collect();
    let from_node = match from {
        Some(f) => port(f)?.0,
        None if into.len() == 1 => into[0].from.clone(),
        None if into.is_empty() => return Err(format!("Nothing is wired into {to}")),
        None => return Err(format!("{to} takes several wires: give from to pick one")),
    };
    let from = format!("{from_node}.{MESH}");
    let linked = from_node
        .strip_prefix("item:")
        .and_then(|i| i.parse::<u64>().ok())
        .filter(|_| {
            g.wires
                .iter()
                .any(|w| w.from == from_node && w.to == to_node && w.to_port == to_port)
        })
        .ok_or(format!("No wire from {from} to {to}"))?;
    link(g, linked, target, &to_port, false)
}

/// What deleting nodes `keys` does: steps are deleted from the stack;
/// Base Mesh and Result are locked; a linked item is unlinked from every
/// step that reads it (deleting a reference node never deletes the item,
/// NG-12).
pub fn delete(g: &StackGraph, keys: &[String]) -> Result<(String, Vec<String>), String> {
    let mut steps = Vec::new();
    let mut items = Vec::new();
    for key in keys {
        let node = g
            .node(key)
            .ok_or(format!("No node {key} on {}", address(g.item)))?;
        match node.role {
            "base" | "result" => {
                return Err(format!("{} is locked: it's the stack's own", node.label));
            }
            "step" => steps.push(op_id(key).expect("a step")),
            _ => items.push(key.as_str()),
        }
    }
    let mut lines = Vec::new();
    // Unlinked first, from the steps that stay, one line per field.
    for target in g.nodes.iter().filter(|n| n.role == "step") {
        if steps.contains(&op_id(&target.key).expect("a step")) {
            continue;
        }
        for field in target.inputs.iter().filter(|p| *p != MESH) {
            let before = wired(g, target, field);
            let after: Vec<u64> = before
                .iter()
                .copied()
                .filter(|id| !items.contains(&item_key(*id).as_str()))
                .collect();
            if after != before {
                lines.push(field_line(g, target, field, &after));
            }
        }
    }
    lines.extend(
        steps
            .iter()
            .map(|op| format!("item.delete item:{}", op_ref(g.item, *op))),
    );
    Ok(("Delete Mesh Operations".into(), lines))
}
