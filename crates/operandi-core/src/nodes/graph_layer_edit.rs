//! Edits of a Node Material layer's MaterialX graph (J3).
//!
//! The graph's text is the only copy there is (`MaterialXGraph::text`), so
//! an edit reads it, checks what is asked against what the nodes declare,
//! changes the pieces it names ([`Source`]) and stores the new text. A
//! refused edit says why in one sentence and changes nothing.
//!
//! Every layer that uses the graph follows, because they all read the same
//! one. The undo side of a drag is in `editor/graph_drag.rs`.
use crate::Result;
use crate::materialx::declared::{self, Declared};
use crate::materialx::doc::{Document, Element, Port};
use crate::materialx::source::{NodeAt, Source};
use crate::node_graph::MaterialXGraph;
use crate::shader_tree::{NodeKind, ShaderTree};

/// One change to a graph.
#[derive(Clone, Debug, PartialEq)]
pub enum GraphEdit {
    /// Input `input` of a node (or of a node graph, for a value its nodes
    /// read) gets `value`, as MaterialX writes it (`0.5, 0.5, 0.5`). `None`
    /// puts back the node's default.
    SetValue {
        node: NodeAt,
        input: String,
        value: Option<String>,
    },
}

/// Where an edit stands in a mouse gesture. A gesture is one undo step
/// however many edits it sends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gesture {
    /// An edit of its own: a click, a typed value, a script's line.
    #[default]
    Once,
    /// The first edit of a drag.
    Start,
    /// A later edit of the drag that [`Gesture::Start`] began.
    Continue,
}

/// The key the Schematic and scripts give a node of a graph.
fn key(node: &NodeAt) -> String {
    format!("free:{}", node.name)
}

/// An edit's view of the graph: what its nodes declare, and the text to
/// change.
struct Editing {
    doc: Document,
    source: Source,
}

impl Editing {
    /// The element of `node`: a node, or a node graph as a node.
    fn element(&self, node: &NodeAt) -> Result<&Element> {
        let found = match &node.nodegraph {
            None => self.doc.element(&node.name),
            Some(g) => self
                .doc
                .all("nodegraph")
                .find(|e| &e.name == g)
                .and_then(|g| g.child(&node.name)),
        };
        found.ok_or_else(|| format!("There's no node {} on this level", key(node)))
    }

    fn declared(&self, node: &NodeAt) -> Result<Declared> {
        let el = self.element(node)?;
        declared::of(&self.doc, el)
            .ok_or_else(|| format!("Operandi doesn't know the inputs of a {} node", el.category))
    }

    /// Input `input` of `node` as declared, and as the node has it now.
    fn input(&self, node: &NodeAt, input: &str) -> Result<(Port, Option<Port>)> {
        let own = self.element(node)?.input(input).cloned();
        let declared = match self.declared(node) {
            Ok(d) => d.input(input).cloned(),
            // A node this build doesn't know still says its own inputs.
            Err(reason) if own.is_none() => return Err(reason),
            Err(_) => None,
        };
        let port = declared
            .or_else(|| own.clone())
            .ok_or_else(|| format!("{} has no input {input}", node.name))?;
        Ok((port, own))
    }

    fn set_value(&mut self, node: &NodeAt, input: &str, value: Option<&str>) -> Result<String> {
        let (port, own) = self.input(node, input)?;
        if let Some(p) = &own {
            if let Some(from) = &p.interfacename {
                let group = node.nodegraph.as_deref().unwrap_or_default();
                return Err(format!(
                    "{} takes {input} from {from} on the group {group}: change it there",
                    node.name
                ));
            }
            if wired(p) {
                return Err(format!(
                    "{}'s {input} is wired: unplug it to give it a value",
                    node.name
                ));
            }
        }
        match value {
            Some(v) => {
                let v = tidy_value(&port.ty, v)?;
                self.source.set_value(node, input, &port.ty, &v)?;
            }
            None if self.element(node)?.category == "nodegraph" => {
                return Err(format!(
                    "{}'s {input} has no default to go back to",
                    node.name
                ));
            }
            None => self
                .source
                .reset_value(node, input, port.value.as_deref())?,
        }
        Ok(format!("Edit {} {input}", node.name))
    }
}

/// Whether a port takes its value from another node.
fn wired(p: &Port) -> bool {
    p.nodename.is_some() || p.nodegraph.is_some() || p.output.is_some()
}

/// `value` for an input of type `ty`, or why it doesn't fit. Text that fits
/// is kept as given, so putting a value back gives the same graph.
fn tidy_value(ty: &str, value: &str) -> Result<String> {
    let given = value.trim();
    let whole = crate::node_view::check_value(ty, given)?;
    if ty == "integer" && given.parse::<i64>().is_err() {
        return Err(format!("'{given}' isn't a whole number"));
    }
    let count = |s: &str| s.split(',').count();
    Ok(if count(given) == count(&whole) {
        given.to_string()
    } else {
        // One number for a colour or vector is all its parts.
        whole
    })
}

impl MaterialXGraph {
    /// This graph after `edit`, and the undo step's name.
    pub fn edited_by(&self, edit: &GraphEdit) -> Result<(Self, String)> {
        let mut e = Editing {
            doc: self.document()?,
            source: Source::parse(&self.text)?,
        };
        let label = match edit {
            GraphEdit::SetValue { node, input, value } => {
                e.set_value(node, input, value.as_deref())?
            }
        };
        Ok((self.with_source(&e.source)?, label))
    }
}

impl ShaderTree {
    /// Why graph `graph` can't be edited, `None` when it can.
    pub fn graph_edit_block(&self, graph: u64) -> Option<String> {
        let Some(stored) = self.node_graphs.get(graph) else {
            return Some(format!("There's no graph {graph} in this scene any more"));
        };
        if stored.materialx.is_none() {
            return Some(
                "Only MaterialX graphs can be edited, and this one came from Blender".into(),
            );
        }
        let used = self
            .nodes
            .iter()
            .any(|n| matches!(&n.kind, NodeKind::NodeMaterial(m) if m.graph == Some(graph)));
        (!used).then(|| "No layer uses this graph any more".into())
    }

    /// Runs `edit` on graph `graph`; the undo step's name.
    pub fn edit_graph(&mut self, graph: u64, edit: &GraphEdit) -> Result<String> {
        if let Some(reason) = self.graph_edit_block(graph) {
            return Err(reason);
        }
        let stored = self
            .node_graphs
            .graphs
            .iter_mut()
            .find(|g| g.id == graph)
            .expect("checked above");
        let old = stored.materialx.as_ref().expect("checked above");
        let (new, label) = old.edited_by(edit)?;
        stored.materialx = Some(new);
        Ok(label)
    }
}

#[cfg(test)]
#[path = "graph_layer_edit_tests.rs"]
mod tests;
