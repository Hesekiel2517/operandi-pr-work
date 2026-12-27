//! Groups on the Node Material graph (NG-311a, plan 3.2 first part): what
//! one level of a read-only graph shows. At the top, each MaterialX
//! nodegraph the view flattened (its nodes named `<graph>/<node>`) folds
//! into one group card; a Blender group node is already one node. Going
//! into a group shows only its nodes, with Group Input and Group Output
//! nodes for the wires that cross its edge.
//!
//! A level is built as a `StoredGraph` of its own, so the canvas, the
//! layout and the values panel read it like any graph. Nothing here
//! changes the stored graph.
use operandi_core::materialx::view::PREFIX;
use operandi_core::node_graph::{GraphLink, GraphNode, SocketRef, StoredGraph};
use std::collections::BTreeMap;

/// The idname of a folded MaterialX nodegraph's card.
pub(crate) const NODEGRAPH: &str = "mtlx:nodegraph";
/// Blender's group node, and the interface nodes inside a group.
const GROUP_NODE: &str = "ShaderNodeGroup";
const GROUP_INPUT: &str = "NodeGroupInput";
const GROUP_OUTPUT: &str = "NodeGroupOutput";
/// The names of the interface nodes made for a nodegraph's inside.
const INPUT_NAME: &str = "Group Input";
const OUTPUT_NAME: &str = "Group Output";
/// A MaterialX output's usual name, left out of a card's port names.
const OUT: &str = "out";

/// One step into a group: the graph's n-th Blender group, or the n-th
/// MaterialX nodegraph of its view (in the order its nodes first show).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Group(usize),
    NodeGraph(usize),
}

impl Step {
    /// The step as its level address writes it (NG-360): `g<n>` or `n<n>`.
    pub(crate) fn word(self) -> String {
        match self {
            Step::Group(k) => format!("g{k}"),
            Step::NodeGraph(k) => format!("n{k}"),
        }
    }

    /// The step `word` names, when it is one.
    pub(crate) fn parse(word: &str) -> Option<Self> {
        let (kind, n) = word.split_at_checked(1)?;
        let n = n.parse().ok()?;
        match kind {
            "g" => Some(Step::Group(n)),
            "n" => Some(Step::NodeGraph(n)),
            _ => None,
        }
    }

    /// The group's name in `g` (the whole graph's view).
    pub(crate) fn name(self, g: &StoredGraph) -> Option<String> {
        match self {
            Step::Group(k) => g.groups.get(k).map(|x| x.name.clone()),
            Step::NodeGraph(k) => nodegraphs(g).get(k).cloned(),
        }
    }
}

/// The nodegraph a MaterialX view node belongs to, and its own name.
fn member(n: &GraphNode) -> Option<(&str, &str)> {
    if !n.idname.starts_with(PREFIX) {
        return None;
    }
    n.name.split_once('/')
}

/// The nodegraphs `g`'s view flattened, in the order their nodes first
/// show.
pub(crate) fn nodegraphs(g: &StoredGraph) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (graph, _) in g.material.nodes.iter().filter_map(member) {
        if !out.iter().any(|x| x == graph) {
            out.push(graph.to_string());
        }
    }
    out
}

/// What `g` shows inside `path` (the top level when it is empty), or
/// `None` when a step names no group.
pub(crate) fn level(g: &StoredGraph, path: &[Step]) -> Option<StoredGraph> {
    let mut out = top(g);
    for (i, step) in path.iter().enumerate() {
        out = match *step {
            Step::Group(k) => {
                let group = g.groups.get(k)?;
                with(g, &group.name, group.nodes.clone(), group.links.clone())
            }
            // The view only flattens nodegraphs at its top level.
            Step::NodeGraph(k) if i == 0 => inside(g, nodegraphs(g).get(k)?),
            Step::NodeGraph(_) => return None,
        };
    }
    Some(out)
}

/// The step that box `node` of `shown` (a level of `g`) opens, if any.
pub(crate) fn opens(g: &StoredGraph, shown: &StoredGraph, node: usize) -> Option<Step> {
    let n = shown.material.nodes.get(node)?;
    match n.idname.as_str() {
        GROUP_NODE => {
            let name = n.group_name()?;
            g.groups
                .iter()
                .position(|x| x.name == name)
                .map(Step::Group)
        }
        NODEGRAPH => nodegraphs(g)
            .iter()
            .position(|x| *x == n.name)
            .map(Step::NodeGraph),
        _ => None,
    }
}

/// Whether box `n` opens a group (its go-in mark and group look).
pub(crate) fn is_group(g: &StoredGraph, n: &GraphNode) -> bool {
    match n.idname.as_str() {
        GROUP_NODE => n
            .group_name()
            .is_some_and(|name| g.groups.iter().any(|x| x.name == name)),
        NODEGRAPH => true,
        _ => false,
    }
}

/// `g` with `nodes` and `links` as its material's, named `name`.
fn with(g: &StoredGraph, name: &str, nodes: Vec<GraphNode>, links: Vec<GraphLink>) -> StoredGraph {
    let mut out = g.clone();
    out.material.name = name.to_string();
    out.material.nodes = nodes;
    out.material.links = links;
    out
}

/// A node with no values: a nodegraph card or an interface node.
fn bare(name: &str, idname: &str) -> GraphNode {
    GraphNode {
        name: name.to_string(),
        idname: idname.to_string(),
        props: BTreeMap::new(),
        image: None,
        inputs: BTreeMap::new(),
        extra: BTreeMap::new(),
    }
}

/// An output's port name on a card: the inside node, and the output when
/// it isn't `out`.
fn out_port(node: &str, key: &str) -> String {
    if key == OUT {
        node.to_string()
    } else {
        format!("{node}.{key}")
    }
}

/// An input's port name on a card: the inside node and its input.
fn in_port(node: &str, key: &str) -> String {
    format!("{node}.{key}")
}

/// The top level: every nodegraph folded into one card, where its first
/// node was.
fn top(g: &StoredGraph) -> StoredGraph {
    if nodegraphs(g).is_empty() {
        return g.clone();
    }
    let mut nodes = Vec::new();
    for n in &g.material.nodes {
        match member(n) {
            Some((graph, _)) => {
                if !nodes.iter().any(|x: &GraphNode| x.name == graph) {
                    nodes.push(bare(graph, NODEGRAPH));
                }
            }
            None => nodes.push(n.clone()),
        }
    }
    let node = |name: &str| g.material.nodes.iter().find(|n| n.name == name);
    let mut links = Vec::new();
    for l in &g.material.links {
        let from = node(l.from.node()).and_then(member);
        let to = node(l.to.node()).and_then(member);
        if from.is_some() && from.map(|f| f.0) == to.map(|t| t.0) {
            continue; // inside one nodegraph
        }
        let from_ref = match from {
            Some((graph, own)) => SocketRef::new(graph, &out_port(own, l.from.key())),
            None => l.from.clone(),
        };
        let to_ref = match to {
            Some((graph, own)) => SocketRef::new(graph, &in_port(own, l.to.key())),
            None => l.to.clone(),
        };
        links.push(GraphLink {
            from: from_ref,
            to: to_ref,
            extra: BTreeMap::new(),
        });
    }
    with(g, &g.material.name, nodes, links)
}

/// Nodegraph `graph`'s inside: its nodes under their own names, with a
/// Group Input for the wires coming in and a Group Output for those
/// going out.
fn inside(g: &StoredGraph, graph: &str) -> StoredGraph {
    let own = |name: &str| -> Option<String> {
        let n = g.material.nodes.iter().find(|n| n.name == name)?;
        member(n)
            .filter(|(x, _)| *x == graph)
            .map(|(_, own)| own.to_string())
    };
    let mut nodes: Vec<GraphNode> = Vec::new();
    for n in &g.material.nodes {
        if let Some((x, name)) = member(n)
            && x == graph
        {
            nodes.push(GraphNode {
                name: name.to_string(),
                ..n.clone()
            });
        }
    }
    let (mut links, mut ins, mut outs) = (Vec::new(), false, false);
    for l in &g.material.links {
        let link = |from: SocketRef, to: SocketRef| GraphLink {
            from,
            to,
            extra: BTreeMap::new(),
        };
        match (own(l.from.node()), own(l.to.node())) {
            (Some(a), Some(b)) => links.push(link(
                SocketRef::new(&a, l.from.name()),
                SocketRef::new(&b, l.to.name()),
            )),
            (None, Some(b)) => {
                ins = true;
                links.push(link(
                    SocketRef::new(INPUT_NAME, &in_port(&b, l.to.key())),
                    SocketRef::new(&b, l.to.name()),
                ));
            }
            (Some(a), None) => {
                let port = out_port(&a, l.from.key());
                let to = SocketRef::new(OUTPUT_NAME, &port);
                // One Group Output row per inside output, however many
                // nodes outside read it.
                if !links.iter().any(|x: &GraphLink| x.to == to) {
                    outs = true;
                    links.push(link(SocketRef::new(&a, l.from.name()), to));
                }
            }
            (None, None) => {}
        }
    }
    if ins {
        nodes.insert(0, bare(INPUT_NAME, GROUP_INPUT));
    }
    if outs {
        nodes.push(bare(OUTPUT_NAME, GROUP_OUTPUT));
    }
    with(g, graph, nodes, links)
}
