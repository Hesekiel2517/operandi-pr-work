//! Channel driver and constraint batches run after the caller samples keys.
//! This cache holds sampled values only. Authored setup and edits belong to
//! the document's channel commands.
use crate::animation::ChannelKey;
use crate::time_tick::Tick;
use crate::{Result, eval_graph::EvalGraph, eval_graph::NodeKey};
pub use operandi_kit_api::identity::{Document, KitGeneration};
pub use operandi_kit_api::value::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// A position in an item's saved driver stack, scoped to the current setup.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct BatchId {
    pub item: u64,
    pub slot: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValueKind {
    Bool,
    Integer,
    Number,
    Text,
    Item,
}

impl ValueKind {
    pub fn accepts(self, value: &Value) -> bool {
        match (self, value) {
            (Self::Number, Value::Number(value)) => value.is_finite(),
            (Self::Bool, Value::Bool(_))
            | (Self::Integer, Value::Integer(_))
            | (Self::Text, Value::Text(_))
            | (Self::Item, Value::Item(_)) => true,
            _ => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Input {
    pub source: Option<ChannelKey>,
    pub kind: ValueKind,
    pub default: Option<Value>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mix {
    Override,
    Blend { weight: f64 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Output {
    pub target: ChannelKey,
    pub kind: ValueKind,
    pub mix: Mix,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Batch {
    pub kind: String,
    pub version: u32,
    pub settings: serde_json::Value,
    pub inputs: Vec<Input>,
    pub outputs: Vec<Output>,
}

/// The callback receives one complete ordered request for the batch.
pub struct Request<'a> {
    pub document: Document,
    pub time: Tick,
    pub id: BatchId,
    pub generation: KitGeneration,
    pub batch: &'a Batch,
    pub inputs: &'a [Value],
}

/// The dispatcher resolves compatible versions against an active kit or a
/// built-in constraint. Its generation must change when that routing changes.
pub trait Host {
    fn generation(&self, kind: &str, version: u32) -> Option<KitGeneration>;
    fn evaluate(&mut self, request: Request<'_>) -> Result<Vec<Value>>;
}

#[derive(Debug)]
pub struct Schedule {
    batches: BTreeMap<BatchId, Arc<Batch>>,
    order: Vec<BatchId>,
}

type Writers = BTreeMap<ChannelKey, Vec<BatchId>>;

impl Schedule {
    pub fn new(batches: BTreeMap<BatchId, Batch>) -> Result<Self> {
        let writers = writers(&batches)?;
        let mut graph = EvalGraph::<()>::new();
        for id in batches.keys() {
            graph.node(node_key(*id));
        }
        for (id, batch) in &batches {
            for input in &batch.inputs {
                if let Some(source) = &input.source
                    && let Some(writer) = writers.get(source).and_then(|ids| ids.last())
                {
                    connect(&mut graph, &batches, *writer, *id, source)?;
                }
            }
        }
        for (channel, ids) in writers {
            for pair in ids.windows(2) {
                connect(&mut graph, &batches, pair[0], pair[1], &channel)?;
            }
        }
        let order = graph
            .stable_order()
            .into_iter()
            .filter_map(|id| match graph.key(id) {
                NodeKey::DriverBatch(item, slot) => Some(BatchId {
                    item: *item,
                    slot: *slot,
                }),
                _ => None,
            })
            .collect();
        Ok(Self {
            batches: batches
                .into_iter()
                .map(|(id, batch)| (id, Arc::new(batch)))
                .collect(),
            order,
        })
    }

    pub fn order(&self) -> &[BatchId] {
        &self.order
    }
}

fn node_key(id: BatchId) -> NodeKey {
    NodeKey::DriverBatch(id.item, id.slot)
}

fn writers(batches: &BTreeMap<BatchId, Batch>) -> Result<Writers> {
    let mut writers = Writers::new();
    for (&id, batch) in batches {
        if batch.outputs.is_empty() {
            return Err(format!("Driver {} has no outputs", batch.kind));
        }
        for output in &batch.outputs {
            let ids = writers.entry(output.target.clone()).or_default();
            if ids.last() == Some(&id) {
                return Err(format!("Duplicate driver output {}", output.target.text()));
            }
            if let Mix::Blend { weight } = output.mix
                && (output.kind != ValueKind::Number || !(0.0..=1.0).contains(&weight))
            {
                return Err(format!("Invalid blend for {}", output.target.text()));
            }
            ids.push(id);
        }
    }
    Ok(writers)
}

fn connect(
    graph: &mut EvalGraph<()>,
    batches: &BTreeMap<BatchId, Batch>,
    from: BatchId,
    to: BatchId,
    channel: &ChannelKey,
) -> Result<()> {
    let source = graph.node(node_key(from));
    let reader = graph.node(node_key(to));
    graph.connect(source, reader).map_err(|_| {
        let channels = [from, to]
            .into_iter()
            .flat_map(|id| &batches[&id].outputs)
            .map(|output| output.target.text())
            .chain([channel.text()])
            .collect::<BTreeSet<_>>();
        format!(
            "Driver dependency cycle involving {}",
            channels.into_iter().collect::<Vec<_>>().join(", ")
        )
    })
}

#[derive(Default)]
pub struct Sample {
    /// Successfully driven channels. All others use the caller's keyed/rest sample.
    pub values: BTreeMap<ChannelKey, Value>,
    pub diagnostics: BTreeMap<BatchId, String>,
}

struct Inputs {
    values: Vec<Value>,
    previous: Vec<Value>,
    upstream: Vec<u64>,
}

struct CachedBatch {
    setup: Arc<Batch>,
    generation: Option<KitGeneration>,
    inputs: Inputs,
    result: Result<Vec<Value>>,
    revision: u64,
}

/// One last sample per batch. A document or time change clears the memo.
/// Failed callbacks retry on the next sample, including at the same tick.
#[derive(Default)]
pub struct Evaluator {
    frame: Option<(Document, Tick)>,
    entries: BTreeMap<BatchId, CachedBatch>,
    revision: u64,
}

impl Evaluator {
    pub fn sample(
        &mut self,
        document: Document,
        time: Tick,
        schedule: &Schedule,
        keyed: &BTreeMap<ChannelKey, Value>,
        host: &mut impl Host,
    ) -> Sample {
        self.sample_with(document, time, schedule, keyed, host, |_, values| {
            Ok(values)
        })
    }

    pub(super) fn sample_with(
        &mut self,
        document: Document,
        time: Tick,
        schedule: &Schedule,
        keyed: &BTreeMap<ChannelKey, Value>,
        host: &mut impl Host,
        mut apply: impl FnMut(&Batch, Vec<Value>) -> Result<Vec<Value>>,
    ) -> Sample {
        if self.frame != Some((document, time)) {
            self.entries.clear();
            self.frame = Some((document, time));
        }
        self.entries
            .retain(|id, _| schedule.batches.contains_key(id));
        let mut sample = Sample::default();
        let mut upstream = BTreeMap::new();
        for &id in schedule.order() {
            let setup = &schedule.batches[&id];
            let inputs = Inputs::read(setup, keyed, &sample.values, &upstream);
            let (result, revision) = match inputs {
                Ok(inputs) => self.run(id, setup, inputs, document, time, host),
                Err(message) => {
                    self.entries.remove(&id);
                    self.revision += 1;
                    (Err(message), self.revision)
                }
            };
            match result.and_then(|values| apply(setup, values)) {
                Ok(values) => {
                    for (output, value) in setup.outputs.iter().zip(values) {
                        sample.values.insert(output.target.clone(), value);
                    }
                }
                Err(message) => {
                    sample.diagnostics.insert(id, message);
                }
            }
            for output in &setup.outputs {
                upstream.insert(output.target.clone(), revision);
            }
        }
        sample
    }

    fn run(
        &mut self,
        id: BatchId,
        setup: &Arc<Batch>,
        inputs: Inputs,
        document: Document,
        time: Tick,
        host: &mut impl Host,
    ) -> (Result<Vec<Value>>, u64) {
        let generation = host.generation(&setup.kind, setup.version);
        if let Some(cached) = self.entries.get(&id)
            && cached.generation == generation
            && (generation.is_none() || cached.result.is_ok())
            && (Arc::ptr_eq(&cached.setup, setup) || cached.setup == *setup)
            && cached.inputs.matches(&inputs)
        {
            return (cached.result.clone(), cached.revision);
        }
        let result = match generation {
            Some(generation) => {
                let reply = host.evaluate(Request {
                    document,
                    time,
                    id,
                    generation,
                    batch: setup,
                    inputs: &inputs.values,
                });
                if host.generation(&setup.kind, setup.version) == Some(generation) {
                    reply.and_then(|reply| combine(setup, &inputs.previous, reply))
                } else {
                    Err(format!(
                        "Driver {} generation changed during evaluation",
                        setup.kind
                    ))
                }
            }
            None => Err(format!(
                "Driver {} version {} is unavailable",
                setup.kind, setup.version
            )),
        };
        self.revision += 1;
        self.entries.insert(
            id,
            CachedBatch {
                setup: Arc::clone(setup),
                generation,
                inputs,
                result: result.clone(),
                revision: self.revision,
            },
        );
        (result, self.revision)
    }
}

impl Inputs {
    fn matches(&self, other: &Self) -> bool {
        self.upstream == other.upstream
            && same_values(&self.values, &other.values)
            && same_values(&self.previous, &other.previous)
    }

    fn read(
        batch: &Batch,
        keyed: &BTreeMap<ChannelKey, Value>,
        values: &BTreeMap<ChannelKey, Value>,
        upstream: &BTreeMap<ChannelKey, u64>,
    ) -> Result<Self> {
        let mut revisions = Vec::new();
        let mut read = |key: &ChannelKey, kind| {
            revisions.push(upstream.get(key).copied().unwrap_or_default());
            checked(values.get(key).or_else(|| keyed.get(key)), kind)
                .ok_or_else(|| format!("Missing or incompatible channel {}", key.text()))
        };
        let values = batch
            .inputs
            .iter()
            .enumerate()
            .map(|(index, input)| match &input.source {
                Some(source) => read(source, input.kind),
                None => checked(input.default.as_ref(), input.kind).ok_or_else(|| {
                    format!(
                        "Driver {} input {} has no compatible value",
                        batch.kind,
                        index + 1
                    )
                }),
            })
            .collect::<Result<_>>()?;
        let previous = batch
            .outputs
            .iter()
            .map(|out| read(&out.target, out.kind))
            .collect::<Result<_>>()?;
        Ok(Self {
            values,
            previous,
            upstream: revisions,
        })
    }
}

fn same_values(left: &[Value], right: &[Value]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .all(|(left, right)| match (left, right) {
                // Formulas can observe the sign of zero.
                (Value::Number(left), Value::Number(right)) => left.to_bits() == right.to_bits(),
                (left, right) => left == right,
            })
}

fn checked(value: Option<&Value>, kind: ValueKind) -> Option<Value> {
    value.filter(|value| kind.accepts(value)).cloned()
}

fn combine(batch: &Batch, previous: &[Value], reply: Vec<Value>) -> Result<Vec<Value>> {
    if reply.len() != batch.outputs.len() {
        return Err(format!(
            "Driver {} returned the wrong number of outputs",
            batch.kind
        ));
    }
    batch
        .outputs
        .iter()
        .zip(previous)
        .zip(reply)
        .map(|((out, old), new)| {
            let value = match (out.mix, old, new) {
                (Mix::Override, _, new) => new,
                (Mix::Blend { weight }, Value::Number(old), Value::Number(new)) => {
                    Value::Number(old * (1.0 - weight) + new * weight)
                }
                (_, _, new) => {
                    return Err(format!(
                        "Incompatible driver reply for {} ({new:?})",
                        out.target.text()
                    ));
                }
            };
            if !out.kind.accepts(&value) {
                return Err(format!(
                    "Incompatible driver reply for {}",
                    out.target.text()
                ));
            }
            Ok(value)
        })
        .collect()
}
