//! Join lane C's saved positional records to named driver declarations and
//! the scheduler. Only the recorded edit commits a wire to the document.
use super::eval_driver_nodes::{Node, Port, Schematic};
use super::eval_drivers::{Batch, BatchId, Input, Mix, Output, Value, ValueKind};
use crate::animation::ChannelKey;
use crate::editor::kit_edit::{DriverMix, DriverRecord, DriverStack, Edit, EditPlan, describe};
use crate::{Result, Scene};
use operandi_kit_api::{identity::ItemId, value::ChannelAddress};
use std::collections::BTreeMap;

#[derive(Clone)]
pub struct NamedPort {
    pub name: String,
    pub kind: ValueKind,
}

pub struct Declaration {
    pub label: String,
    pub inputs: Vec<NamedPort>,
    pub outputs: Vec<NamedPort>,
}

pub type Catalog = BTreeMap<(String, u32), Declaration>;

pub struct ResolvedDrivers {
    pub schematic: Schematic,
    pub keyed: BTreeMap<ChannelKey, Value>,
}

pub fn resolve(scene: &Scene, catalog: &Catalog) -> Result<ResolvedDrivers> {
    let mut nodes = BTreeMap::new();
    let mut keyed = BTreeMap::new();
    for item in &scene.items {
        for (slot, record) in item.common.kit_drivers.records().iter().enumerate() {
            let declaration = catalog.get(&(record.kind.clone(), record.version));
            let id = BatchId {
                item: item.id,
                slot,
            };
            let (node, sampled) = resolve_record(scene, id, record, declaration)?;
            nodes.insert(id, node);
            keyed.extend(sampled);
        }
    }
    Ok(ResolvedDrivers {
        schematic: Schematic::new(nodes)?,
        keyed,
    })
}

/// Resolves against the current document, then packages the exact positional
/// slot and source address for undo, replay and save/reopen (UIC-160).
pub fn wire(scene: &Scene, catalog: &Catalog, from: Port<'_>, to: Port<'_>) -> Result<EditPlan> {
    let resolved = resolve(scene, catalog)?;
    let change = resolved.schematic.wire(from, to)?;
    let item = scene.item(change.node.item).ok_or("Driver item is gone")?;
    let mut records = item.common.kit_drivers.records().to_vec();
    let target = records.get_mut(change.node.slot).ok_or("Driver is gone")?;
    *target
        .inputs
        .get_mut(change.input)
        .ok_or("Driver input is gone")? = address(&change.source);
    Ok(EditPlan {
        operations: vec![Edit::SetDrivers {
            item: ItemId(item.id),
            drivers: DriverStack::new(records)?,
        }],
    })
}

fn resolve_record(
    scene: &Scene,
    id: BatchId,
    record: &DriverRecord,
    declaration: Option<&Declaration>,
) -> Result<(Node, BTreeMap<ChannelKey, Value>)> {
    if let Some(declaration) = declaration
        && (declaration.inputs.len() != record.inputs.len()
            || declaration.outputs.len() != record.outputs.len())
    {
        return Err(format!(
            "Saved port count differs from {}",
            declaration.label
        ));
    }
    let mut sampled = BTreeMap::new();
    let mut input_names = Vec::new();
    let mut output_names = Vec::new();
    let mut read = |key: &ChannelKey, port: Option<&NamedPort>| {
        let mut kind = ValueKind::Number;
        if let Ok(descriptor) = describe(scene, address(key)) {
            kind = value_kind(&descriptor.value);
            sampled.insert(key.clone(), descriptor.value);
        }
        port.map_or(kind, |port| port.kind)
    };
    let inputs = record
        .inputs
        .iter()
        .enumerate()
        .map(|(index, binding)| {
            let key = ChannelKey::new(binding.item.0, &binding.key);
            let port = declaration.map(|entry| &entry.inputs[index]);
            input_names
                .push(port.map_or_else(|| format!("Input {}", index + 1), |p| p.name.clone()));
            Input {
                kind: read(&key, port),
                source: Some(key),
                default: None,
            }
        })
        .collect();
    let outputs = record
        .outputs
        .iter()
        .enumerate()
        .map(|(index, binding)| {
            let key = ChannelKey::new(id.item, &binding.channel);
            let port = declaration.map(|entry| &entry.outputs[index]);
            let (kind, mix) = match binding.mix {
                DriverMix::Override => (read(&key, port), Mix::Override),
                DriverMix::Blend { weight } => {
                    let kind = read(&key, port);
                    // A previously numeric channel can be absent or have a new
                    // type on reopen. Keep the saved blend and diagnose at sample.
                    (
                        port.map_or(ValueKind::Number, |_| kind),
                        Mix::Blend { weight },
                    )
                }
            };
            output_names.push(port.map_or_else(|| binding.channel.clone(), |p| p.name.clone()));
            Output {
                target: key,
                kind,
                mix,
            }
        })
        .collect();
    Ok((
        Node {
            label: declaration.map_or_else(|| record.kind.clone(), |d| d.label.clone()),
            inputs: input_names,
            outputs: output_names,
            batch: Batch {
                kind: record.kind.clone(),
                version: record.version,
                settings: record.settings.clone(),
                inputs,
                outputs,
            },
        },
        sampled,
    ))
}

fn address(key: &ChannelKey) -> ChannelAddress {
    ChannelAddress {
        item: ItemId(key.item),
        key: key.channel.clone(),
    }
}

fn value_kind(value: &Value) -> ValueKind {
    match value {
        Value::Bool(_) => ValueKind::Bool,
        Value::Integer(_) => ValueKind::Integer,
        Value::Number(_) => ValueKind::Number,
        Value::Text(_) => ValueKind::Text,
        Value::Item(_) => ValueKind::Item,
    }
}
