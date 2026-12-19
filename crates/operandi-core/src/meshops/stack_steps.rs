//! Adding and moving steps on a Mesh Stack graph level (node graph plan
//! 4.6; spec NG-170..173, NG-280). Like every edit on the level, these
//! become the Mesh Stack's own command lines, so undo and the Mesh Stack
//! list agree:
//!
//! - **add** a step of an op type, right after a node of the chain (the
//!   Base Mesh or a step), or at the top of the stack: the mesh becomes
//!   the active item, the row it goes after is picked, then
//!   `meshop.create` adds it there, as the list's Add Operator does;
//! - **move** a step to a place in the stack (`item.parent ...
//!   position:`), as dragging it in the list does.
//!
//! The level's `graph.kinds` lists the op types Add Operator lists.

use super::stack_level::{BASE, StackGraph};
use crate::meshblend::MESHBLEND_OP;
use crate::meshops::meshop_tool_pipe::FALLOFF_ID;
use crate::meshops::meshop_types::{op_def, op_defs};
use serde_json::{Value, json};

/// The label and lines of one undo step, or why it's refused.
pub type Edit = Result<(String, Vec<String>), String>;

/// Why MeshBlend can't be added on the level: it makes its own item.
const MESHBLEND_OWN_ITEM: &str = "MeshBlend makes a MeshBlend item from the selected meshes: add it from the Mesh Stack list or the MeshBlend menu";

/// Whether op type `id` can be added on the level. The stack-wide
/// Falloff step is retired (MSF-01), as in Add Operator.
fn addable(id: &str) -> bool {
    id != FALLOFF_ID && id != MESHBLEND_OP
}

/// The op types the level adds, in Add Operator order (NG-170).
pub fn kinds() -> Value {
    Value::Array(
        op_defs()
            .iter()
            .filter(|d| addable(d.id()))
            .map(|d| json!({ "kind": d.id(), "label": d.label(), "folder": d.folder() }))
            .collect(),
    )
}

/// The step id in `op:<id>`.
fn op_id(key: &str) -> Option<u64> {
    key.strip_prefix("op:")?.parse().ok()
}

/// The steps' ids, bottom first (the chain's order).
fn steps(g: &StackGraph) -> Vec<u64> {
    g.nodes.iter().filter_map(|n| op_id(&n.key)).collect()
}

/// Adding a step of op type `kind` right after `after` (`base` or
/// `op:<id>`); `None` puts it at the top of the stack.
pub fn add(g: &StackGraph, kind: &str, after: Option<&str>) -> Edit {
    if kind == MESHBLEND_OP {
        return Err(MESHBLEND_OWN_ITEM.into());
    }
    let def = op_def(kind).filter(|d| addable(d.id())).ok_or(format!(
        "{kind} isn't a mesh operation: graph.kinds level:stack:{} lists them",
        g.item
    ))?;
    let row = match after {
        Some(BASE) => format!("op:{}:base", g.item),
        Some(key) => {
            let op = op_id(key)
                .filter(|op| steps(g).contains(op))
                .ok_or(format!(
                    "A new step goes after the Base Mesh or a step, not {key}"
                ))?;
            format!("op:{}:{op}", g.item)
        }
        None => match steps(g).last() {
            Some(top) => format!("op:{}:{top}", g.item),
            None => format!("op:{}:base", g.item),
        },
    };
    Ok((
        format!("Add {}", def.label()),
        vec![
            format!("select.item item:{}", g.item),
            format!("select.item item:{row}"),
            format!("meshop.create type:{kind}"),
        ],
    ))
}

/// Moving step `key` to `position` in the stack (0 = right above the
/// Base Mesh); nothing when it's already there.
pub fn move_to(g: &StackGraph, key: &str, position: usize) -> Edit {
    let all = steps(g);
    let op = op_id(key)
        .filter(|op| all.contains(op))
        .ok_or(format!("Only a step moves along the chain, not {key}"))?;
    let position = position.min(all.len().saturating_sub(1));
    let lines = if all.iter().position(|&s| s == op) == Some(position) {
        Vec::new()
    } else {
        vec![format!(
            "item.parent item:op:{}:{op} position:{position}",
            g.item
        )]
    };
    Ok(("Move Mesh Operation".into(), lines))
}
