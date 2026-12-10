//! Typed port projection for the Schematic. Wires resolve to channel
//! addresses so editing and replay can use the same saved driver bindings.
use super::eval_drivers::{Batch, BatchId, Schedule};
use crate::{Result, animation::ChannelKey};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
pub struct Node {
    pub label: String,
    /// Port names in callback order.
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
    pub batch: Batch,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Port<'a> {
    pub node: BatchId,
    pub name: &'a str,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Wire<'a> {
    pub from: Port<'a>,
    pub to: Port<'a>,
}

/// A validated change for the host to record via its channel edit command.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Binding {
    pub node: BatchId,
    pub input: usize,
    pub source: ChannelKey,
}

#[derive(Debug)]
pub struct Schematic {
    nodes: BTreeMap<BatchId, Node>,
    writers: BTreeMap<ChannelKey, (BatchId, usize)>,
    schedule: Schedule,
}

impl Schematic {
    pub fn new(nodes: BTreeMap<BatchId, Node>) -> Result<Self> {
        let mut writers = BTreeMap::new();
        for (&id, node) in &nodes {
            validate_ports(&node.label, &node.inputs, node.batch.inputs.len())?;
            validate_ports(&node.label, &node.outputs, node.batch.outputs.len())?;
            for (index, out) in node.batch.outputs.iter().enumerate() {
                writers.insert(out.target.clone(), (id, index));
            }
        }
        let schedule = schedule(&nodes)?;
        Ok(Self {
            nodes,
            writers,
            schedule,
        })
    }

    pub fn nodes(&self) -> &BTreeMap<BatchId, Node> {
        &self.nodes
    }

    pub fn schedule(&self) -> &Schedule {
        &self.schedule
    }

    pub fn wires(&self) -> impl Iterator<Item = Wire<'_>> {
        self.nodes.iter().flat_map(move |(&id, node)| {
            node.batch
                .inputs
                .iter()
                .zip(&node.inputs)
                .filter_map(move |(input, name)| {
                    let (source, output) = self.writers.get(input.source.as_ref()?)?;
                    Some(Wire {
                        from: Port {
                            node: *source,
                            name: &self.nodes[source].outputs[*output],
                        },
                        to: Port { node: id, name },
                    })
                })
        })
    }

    /// Behaves like the drag preview. The caller can drop the proposal,
    /// or record the returned change as one document edit on release.
    pub fn wire(&self, from: Port<'_>, to: Port<'_>) -> Result<Binding> {
        let source_node = self.nodes.get(&from.node).ok_or("Driver is gone")?;
        let source_index = port_index(&source_node.outputs, from.name)?;
        let out = &source_node.batch.outputs[source_index];
        if self.writers.get(&out.target) != Some(&(from.node, source_index)) {
            return Err(format!(
                "{} has another driver later in its stack",
                out.target.text()
            ));
        }

        let dest_node = self.nodes.get(&to.node).ok_or("Driver is gone")?;
        let input = port_index(&dest_node.inputs, to.name)?;
        if dest_node.batch.inputs[input].kind != out.kind {
            return Err(format!(
                "Port {} cannot read the type of {}",
                to.name, from.name
            ));
        }

        let mut candidate = self.nodes.clone();
        if let Some(node) = candidate.get_mut(&to.node) {
            node.batch.inputs[input].source = Some(out.target.clone());
        }
        schedule(&candidate)?;
        Ok(Binding {
            node: to.node,
            input,
            source: out.target.clone(),
        })
    }
}

fn schedule(nodes: &BTreeMap<BatchId, Node>) -> Result<Schedule> {
    Schedule::new(
        nodes
            .iter()
            .map(|(&id, node)| (id, node.batch.clone()))
            .collect(),
    )
}

fn port_index(ports: &[String], name: &str) -> Result<usize> {
    ports
        .iter()
        .position(|port| port == name)
        .ok_or_else(|| format!("Driver port {name} is gone"))
}

fn validate_ports(label: &str, names: &[String], count: usize) -> Result<()> {
    if names.len() != count
        || names.iter().any(|name| name.trim().is_empty())
        || names.iter().collect::<BTreeSet<_>>().len() != count
    {
        return Err(format!("Invalid port names for {label}"));
    }
    Ok(())
}
