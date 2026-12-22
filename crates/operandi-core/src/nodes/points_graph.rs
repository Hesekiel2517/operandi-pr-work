//! The Points domain on the shared node graph model (Particles & Replicator
//! concept step 4, test build, provisional; docs/design/node-graph page 05
//! would gain a section 5a if it stays).
//!
//! One level per Instancer, `points:<instancer id>`: its point chain read
//! from the items (source, operators, Instancer) and the falloffs and
//! prototype they read, as a [`Graph`]. Like the material level it is a
//! second view of the same data, built each time (NG-01): the wires are the
//! items' `input`, `point_source`, `falloff` and `prototype` links, so a
//! wire changes when those settings change and nowhere else.
//!
//! Keys are `item:<id>` (NG-14). Ports: `points` (type `points`, a data
//! type that connects only to itself, NG-21a), `falloff` and `prototype`.
//! Read-only for scripts for now (`operandi.graph.query` with
//! `level:points:<id>`); the app's Points view edits through the same
//! commands as the Operators stack.

use serde_json::{Value, json};

use crate::nodes::graph_model::{
    Binding, Direction, Graph, Node, NodeKey, NodeRole, Port, PortRef, PortType, TargetRef, Wire,
};
use crate::{Editor, Scene};

/// The domain name of points levels (NG-02).
pub const DOMAIN: &str = "points";
/// The points stream's port type.
pub const POINTS: &str = "points";

type Args = serde_json::Map<String, Value>;

/// A points level's address.
pub fn level(instancer: u64) -> String {
    format!("{DOMAIN}:{instancer}")
}

/// The node key of an item.
pub fn key(item: u64) -> NodeKey {
    NodeKey::first(TargetRef::new("item", item.to_string()))
}

fn port(name: &str, label: &str, direction: Direction, ty: PortType) -> Port {
    Port {
        name: name.into(),
        label: label.into(),
        direction,
        ty,
        binding: Binding::Domain(name.into()),
        fixed: true,
    }
}

fn points_type() -> PortType {
    PortType::Kit(POINTS.into())
}

/// What an item is on a points level: (kind, inputs, outputs).
fn shape(item: &crate::Item) -> (&'static str, Vec<Port>) {
    use Direction::{Input, Output};
    let out = || port(POINTS, "Points", Output, points_type());
    let inp = || port(POINTS, "Points", Input, points_type());
    if item.replicator.is_some() {
        return (
            "instancer",
            vec![inp(), port("prototype", "Prototype", Input, PortType::Mesh)],
        );
    }
    if item.point_op.is_some() {
        return (
            "operator",
            vec![
                inp(),
                port("falloff", "Falloff", Input, PortType::Falloff),
                out(),
            ],
        );
    }
    if item.push_apart.is_some() {
        return ("operator", vec![inp(), out()]);
    }
    if item.is_falloff() {
        return (
            "falloff",
            vec![port("falloff", "Falloff", Output, PortType::Falloff)],
        );
    }
    if item.generator.is_some() {
        return ("generator", vec![out()]);
    }
    (
        "mesh",
        vec![out(), port("mesh", "Mesh", Output, PortType::Mesh)],
    )
}

fn node(scene: &Scene, id: u64) -> Node {
    let (kind, ports) = scene.item(id).map_or(("mesh", Vec::new()), shape);
    let item = scene.item(id);
    Node {
        key: key(id),
        kind: kind.into(),
        role: NodeRole::Reference,
        label: item.map_or_else(|| "(gone)".into(), |i| i.name.clone()),
        detail: item
            .and_then(|i| i.point_op.as_deref())
            .map(|o| o.kind.name().to_string()),
        ports,
        broken: item.is_none(),
    }
}

fn wire(from: u64, out: &str, to: u64, inp: &str) -> Wire {
    Wire {
        from: PortRef::new(key(from), out),
        to: PortRef::new(key(to), inp),
    }
}

/// The operators from `first` upstream (nearest the Instancer first) and
/// the source they start from, read from the items' own links (the same
/// walk as `point_op::operator_chain`, kept here so the nodes area doesn't
/// reach up into duplication). Stops at a loop.
fn chain(scene: &Scene, first: u64) -> (Vec<u64>, Option<u64>) {
    let mut ops = Vec::new();
    let mut at = first;
    while at != 0 && !ops.contains(&at) {
        let Some(item) = scene.item(at) else {
            return (ops, None);
        };
        let input = item
            .point_op
            .as_deref()
            .map(|o| o.input)
            .or_else(|| item.push_apart.as_deref().map(|p| p.input));
        match input {
            Some(next) => {
                ops.push(at);
                at = next;
            }
            None => return (ops, Some(at)),
        }
    }
    (ops, None)
}

/// The level's graph; `None` when `instancer` isn't an Instancer.
pub fn build(scene: &Scene, instancer: u64) -> Option<Graph> {
    let rep = scene.item(instancer)?.replicator.as_deref()?;
    let (chain, root) = chain(scene, rep.point_source);
    // Upstream first: source, then operators nearest the source.
    let mut items: Vec<u64> = root.into_iter().collect();
    items.extend(chain.iter().rev());
    items.push(instancer);
    let mut wires = Vec::new();
    for pair in items.windows(2) {
        wires.push(wire(pair[0], POINTS, pair[1], POINTS));
    }
    let mut extra = Vec::new();
    for &op in &chain {
        let falloff = scene
            .item(op)
            .and_then(|i| i.point_op.as_deref())
            .map_or(0, |o| o.falloff);
        if falloff != 0 && scene.item(falloff).is_some() {
            wires.push(wire(falloff, "falloff", op, "falloff"));
            extra.push(falloff);
        }
    }
    if rep.prototype != 0 && scene.item(rep.prototype).is_some() {
        wires.push(wire(rep.prototype, "mesh", instancer, "prototype"));
        extra.push(rep.prototype);
    }
    for id in extra {
        if !items.contains(&id) {
            items.push(id);
        }
    }
    Some(Graph {
        domain: DOMAIN.into(),
        level: level(instancer),
        nodes: items.iter().map(|&id| node(scene, id)).collect(),
        wires,
    })
}

/// Every points level, for `graph.levels`: one per Instancer.
pub fn levels(e: &Editor) -> Vec<Value> {
    e.scene
        .items
        .iter()
        .filter(|i| i.replicator.is_some())
        .map(|i| {
            let level = level(i.id);
            json!({
                "level": level,
                "domain": DOMAIN,
                "name": format!("{} Points", i.name),
                "pages": [format!("{level}/Workspace")],
            })
        })
        .collect()
}

/// The Instancer a `points:<id>` level names; `None` when the level isn't
/// a points level.
pub fn level_instancer(e: &Editor, a: &Args) -> Option<Result<u64, String>> {
    let text = a.get("level")?.as_str()?.trim();
    let id = text.strip_prefix("points:")?;
    Some(
        id.parse::<u64>()
            .ok()
            .filter(|id| e.scene.item(*id).is_some_and(|i| i.replicator.is_some()))
            .ok_or_else(|| format!("No Instancer {id}: give points:<instancer id>")),
    )
}

fn ports_json(n: &Node, d: Direction) -> Vec<Value> {
    n.ports
        .iter()
        .filter(|p| p.direction == d)
        .map(|p| json!({ "name": p.name, "label": p.label, "type": p.ty.name(), "bind": "domain" }))
        .collect()
}

/// `operandi.graph.query` on a points level.
pub fn query(e: &Editor, instancer: u64) -> Result<Value, String> {
    let graph = build(&e.scene, instancer).ok_or("Not an Instancer")?;
    let nodes: Vec<Value> = graph
        .nodes
        .iter()
        .map(|n| {
            json!({
                "key": n.key.to_string(),
                "kind": n.kind,
                "role": "reference",
                "name": n.label,
                "detail": n.detail,
                "target": n.key.to_string(),
                "state": [if n.broken { "broken" } else { "enabled" }],
                "onPage": true,
                "inputs": ports_json(n, Direction::Input),
                "outputs": ports_json(n, Direction::Output),
                "parent": "top",
            })
        })
        .collect();
    let wires: Vec<Value> = graph
        .wires
        .iter()
        .map(|w| json!({ "from": w.from.to_string(), "to": w.to.to_string(), "locked": false }))
        .collect();
    Ok(json!({
        "level": graph.level,
        "domain": DOMAIN,
        "readOnly": true,
        "nodes": nodes,
        "wires": wires,
        "groups": [],
        "nodegraphPorts": [],
        "refusals": [],
    }))
}

/// The answer to a reading graph command on a points level; `None` when
/// the level isn't one.
pub fn answer(e: &Editor, name: &str, a: &Args) -> Option<Result<Value, String>> {
    let instancer = match level_instancer(e, a)? {
        Ok(id) => id,
        Err(err) => return Some(Err(err)),
    };
    Some(match name {
        "operandi.graph.query" => query(e, instancer),
        _ => Err(format!(
            "{name} isn't available on a points level yet (test build)"
        )),
    })
}
