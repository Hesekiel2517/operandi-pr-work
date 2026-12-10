use operandi_core::animation::ChannelKey;
use operandi_core::meshops::eval_drivers::{
    Batch, BatchId, Document, Evaluator, Host, Input, KitGeneration, Mix, Output, Request,
    Schedule, Value, ValueKind,
};
use operandi_core::time_tick::Tick;
use std::collections::BTreeMap;

const DOCUMENT: Document = Document(1);
const SOURCE: BatchId = BatchId { item: 4, slot: 0 };
const LINK: BatchId = BatchId { item: 2, slot: 0 };
const OTHER: BatchId = BatchId { item: 3, slot: 0 };
const STACKED: BatchId = BatchId { item: 4, slot: 1 };

fn input(item: u64, name: &str) -> Input {
    Input {
        source: Some(ChannelKey::new(item, name)),
        kind: ValueKind::Number,
        default: None,
    }
}

fn output(item: u64, name: &str) -> Output {
    Output {
        target: ChannelKey::new(item, name),
        kind: ValueKind::Number,
        mix: Mix::Override,
    }
}

fn batch(kind: &str, inputs: Vec<Input>, outputs: Vec<Output>) -> Batch {
    Batch {
        kind: kind.into(),
        version: 1,
        settings: serde_json::Value::Null,
        inputs,
        outputs,
    }
}

fn setup() -> BTreeMap<BatchId, Batch> {
    BTreeMap::from([
        (
            SOURCE,
            batch(
                "split",
                vec![input(4, "in")],
                vec![output(4, "first"), output(4, "second")],
            ),
        ),
        (
            LINK,
            batch(
                "constraint",
                vec![input(4, "second"), input(4, "first")],
                vec![output(2, "out")],
            ),
        ),
        (OTHER, batch("independent", vec![], vec![output(3, "out")])),
    ])
}

fn keyed() -> BTreeMap<ChannelKey, Value> {
    BTreeMap::from([
        (ChannelKey::new(4, "in"), Value::Number(2.0)),
        (ChannelKey::new(4, "first"), Value::Number(3.0)),
        (ChannelKey::new(4, "second"), Value::Number(4.0)),
        (ChannelKey::new(2, "out"), Value::Number(0.0)),
        (ChannelKey::new(3, "out"), Value::Number(0.0)),
    ])
}

#[derive(Default)]
struct Callback {
    calls: Vec<BatchId>,
    generation: u64,
    fault: Fault,
}

#[derive(Default)]
enum Fault {
    #[default]
    None,
    Missing,
    Offline,
    Short,
    WrongType,
    NonFinite,
    Reloaded,
}

impl Host for Callback {
    fn generation(&self, kind: &str, _: u32) -> Option<KitGeneration> {
        (kind != "split" || !matches!(self.fault, Fault::Missing)).then_some(KitGeneration(
            if kind == "split" { self.generation } else { 0 },
        ))
    }

    fn evaluate(&mut self, request: Request<'_>) -> Result<Vec<Value>, String> {
        self.calls.push(request.id);
        match (request.batch.kind.as_str(), request.inputs) {
            ("split", [Value::Number(n)]) => match self.fault {
                Fault::Offline => Err("worker timed out".into()),
                Fault::Short => Ok(vec![Value::Number(99.0)]),
                Fault::WrongType => Ok(vec![Value::Number(99.0), Value::Bool(true)]),
                Fault::NonFinite => Ok(vec![Value::Number(99.0), Value::Number(f64::INFINITY)]),
                Fault::Reloaded => {
                    self.generation += 1;
                    Ok(vec![Value::Number(99.0), Value::Number(99.0)])
                }
                _ => {
                    let offset = request.batch.settings.as_f64().unwrap_or_default();
                    Ok(vec![Value::Number(n + offset), Value::Number(n * 2.0)])
                }
            },
            ("constraint", [Value::Number(first), Value::Number(second)]) => {
                Ok(vec![Value::Number(first * 10.0 + second)])
            }
            ("independent" | "blend", []) => Ok(vec![Value::Number(10.0)]),
            _ => panic!("unexpected callback {}", request.batch.kind),
        }
    }
}

#[test]
fn two_output_driver_runs_once_before_its_constraint_in_stable_order() {
    let schedule = Schedule::new(setup()).unwrap();
    let mut host = Callback::default();
    let result = Evaluator::default().sample(DOCUMENT, Tick::ZERO, &schedule, &keyed(), &mut host);
    assert_eq!(schedule.order(), [OTHER, SOURCE, LINK]);
    assert_eq!(host.calls, schedule.order());
    assert_eq!(
        result.values[&ChannelKey::new(2, "out")],
        Value::Number(42.0)
    );
    assert!(result.diagnostics.is_empty());
}

#[test]
fn channel_stacks_feed_consumers_the_final_mixed_value() {
    let mut batches = setup();
    let mut blend = output(4, "first");
    blend.mix = Mix::Blend { weight: 0.25 };
    batches.insert(STACKED, batch("blend", vec![], vec![blend]));
    let schedule = Schedule::new(batches).unwrap();
    let mut host = Callback::default();
    let result = Evaluator::default().sample(DOCUMENT, Tick::ZERO, &schedule, &keyed(), &mut host);
    assert_eq!(host.calls, [OTHER, SOURCE, STACKED, LINK]);
    assert_eq!(
        result.values[&ChannelKey::new(4, "first")],
        Value::Number(4.0)
    );
    assert_eq!(
        result.values[&ChannelKey::new(2, "out")],
        Value::Number(44.0)
    );
}

#[test]
fn cycles_name_channels_including_loops_created_by_stack_order() {
    let mut batches = setup();
    batches.get_mut(&SOURCE).unwrap().inputs[0] = input(4, "first");
    assert!(Schedule::new(batches).unwrap_err().contains("4:first"));

    let mut batches = setup();
    batches.get_mut(&SOURCE).unwrap().inputs[0] = input(2, "out");
    let error = Schedule::new(batches).unwrap_err();
    assert!(
        error.contains("2:out") && error.contains("4:second"),
        "{error}"
    );

    let mut batches = setup();
    batches.get_mut(&SOURCE).unwrap().inputs[0] = input(4, "third");
    batches.insert(
        STACKED,
        batch(
            "blend",
            vec![],
            vec![output(4, "first"), output(4, "third")],
        ),
    );
    let error = Schedule::new(batches).unwrap_err();
    assert!(
        error.contains("4:first") && error.contains("4:third"),
        "{error}"
    );
}

#[test]
fn invalidation_follows_input_setup_generation_time_and_document() {
    let mut batches = setup();
    let mut schedule = Schedule::new(batches.clone()).unwrap();
    let mut evaluator = Evaluator::default();
    let mut host = Callback::default();
    let mut keyed = keyed();
    evaluator.sample(DOCUMENT, Tick::ZERO, &schedule, &keyed, &mut host);
    host.calls.clear();
    keyed.insert(ChannelKey::new(88, "unrelated"), Value::Number(11.0));
    evaluator.sample(DOCUMENT, Tick::ZERO, &schedule, &keyed, &mut host);
    assert!(host.calls.is_empty());

    // A source edit must invalidate the dependent even when the first
    // batch's effective output happens to stay the same after rebuild.
    batches.get_mut(&SOURCE).unwrap().settings = serde_json::json!(0.0);
    schedule = Schedule::new(batches.clone()).unwrap();
    evaluator.sample(DOCUMENT, Tick::ZERO, &schedule, &keyed, &mut host);
    assert_eq!(std::mem::take(&mut host.calls), [SOURCE, LINK]);

    keyed.insert(ChannelKey::new(4, "in"), Value::Number(5.0));
    let sample = evaluator.sample(DOCUMENT, Tick::ZERO, &schedule, &keyed, &mut host);
    assert_eq!(std::mem::take(&mut host.calls), [SOURCE, LINK]);
    assert_eq!(
        sample.values[&ChannelKey::new(2, "out")],
        Value::Number(105.0)
    );

    host.generation += 1;
    evaluator.sample(DOCUMENT, Tick::ZERO, &schedule, &keyed, &mut host);
    assert_eq!(std::mem::take(&mut host.calls), [SOURCE, LINK]);

    evaluator.sample(DOCUMENT, Tick(1), &schedule, &keyed, &mut host);
    assert_eq!(std::mem::take(&mut host.calls), [OTHER, SOURCE, LINK]);

    evaluator.sample(Document(2), Tick(1), &schedule, &keyed, &mut host);
    assert_eq!(host.calls, [OTHER, SOURCE, LINK]);
}

#[test]
fn failed_or_missing_batches_publish_no_partial_output_and_recover_at_same_tick() {
    let schedule = Schedule::new(setup()).unwrap();
    let mut evaluator = Evaluator::default();
    let mut host = Callback::default();
    let keyed = keyed();
    evaluator.sample(DOCUMENT, Tick::ZERO, &schedule, &keyed, &mut host);
    for fault in [
        Fault::Missing,
        Fault::Offline,
        Fault::Short,
        Fault::WrongType,
        Fault::NonFinite,
        Fault::Reloaded,
    ] {
        host.fault = fault;
        host.generation += 1;
        let sample = evaluator.sample(DOCUMENT, Tick::ZERO, &schedule, &keyed, &mut host);
        assert!(sample.diagnostics.contains_key(&SOURCE));
        assert!(!sample.values.contains_key(&ChannelKey::new(4, "first")));
        assert!(!sample.values.contains_key(&ChannelKey::new(4, "second")));
        assert_eq!(
            sample.values[&ChannelKey::new(2, "out")],
            Value::Number(43.0)
        );
    }
    host.fault = Fault::None;
    let sample = evaluator.sample(DOCUMENT, Tick::ZERO, &schedule, &keyed, &mut host);
    assert!(sample.diagnostics.is_empty());
    assert_eq!(
        sample.values[&ChannelKey::new(2, "out")],
        Value::Number(42.0)
    );
}

#[test]
fn bad_input_does_not_run_the_batch_and_unbound_input_uses_its_default() {
    let mut batches = setup();
    let mut keyed = keyed();
    keyed.remove(&ChannelKey::new(4, "in"));
    let schedule = Schedule::new(batches.clone()).unwrap();
    let mut evaluator = Evaluator::default();
    let mut host = Callback::default();
    let sample = evaluator.sample(DOCUMENT, Tick::ZERO, &schedule, &keyed, &mut host);
    assert!(sample.diagnostics[&SOURCE].contains("4:in"));
    assert_eq!(std::mem::take(&mut host.calls), [OTHER, LINK]);

    batches.get_mut(&SOURCE).unwrap().inputs[0] = Input {
        source: None,
        kind: ValueKind::Number,
        default: Some(Value::Number(3.0)),
    };
    let schedule = Schedule::new(batches).unwrap();
    let sample = evaluator.sample(DOCUMENT, Tick::ZERO, &schedule, &keyed, &mut host);
    assert!(sample.diagnostics.is_empty());
    assert_eq!(
        sample.values[&ChannelKey::new(2, "out")],
        Value::Number(63.0)
    );
}

#[test]
fn schematic_wires_two_named_outputs_and_keeps_setup_on_rejected_edits() {
    use operandi_core::meshops::eval_driver_nodes::{Node, Port, Schematic};

    let mut batches = setup();
    let source = Node {
        label: "Split".into(),
        inputs: vec!["Input".into()],
        outputs: vec!["Straight".into(), "Double".into()],
        batch: batches.remove(&SOURCE).unwrap(),
    };
    let mut link = Node {
        label: "Constraint".into(),
        inputs: vec!["Tens".into(), "Ones".into()],
        outputs: vec!["Result".into()],
        batch: batches.remove(&LINK).unwrap(),
    };
    for input in &mut link.batch.inputs {
        input.source = None;
        input.default = Some(Value::Number(0.0));
    }
    let mut nodes = BTreeMap::from([(SOURCE, source), (LINK, link)]);
    let schematic = Schematic::new(nodes.clone()).unwrap();
    let port = |node, name| Port { node, name };
    for (from, to) in [("Double", "Tens"), ("Straight", "Ones")] {
        let binding = schematic.wire(port(SOURCE, from), port(LINK, to)).unwrap();
        nodes.get_mut(&binding.node).unwrap().batch.inputs[binding.input].source =
            Some(binding.source);
    }
    assert_eq!(
        schematic.wires().count(),
        0,
        "proposals do not edit the source"
    );

    let schematic = Schematic::new(nodes.clone()).unwrap();
    let wires: Vec<_> = schematic.wires().collect();
    assert_eq!(wires[0].from, port(SOURCE, "Double"));
    assert_eq!(wires[1].from, port(SOURCE, "Straight"));
    let mut host = Callback::default();
    let sample = Evaluator::default().sample(
        DOCUMENT,
        Tick::ZERO,
        schematic.schedule(),
        &keyed(),
        &mut host,
    );
    assert_eq!(
        sample.values[&ChannelKey::new(2, "out")],
        Value::Number(42.0)
    );
    let cycle = schematic
        .wire(port(LINK, "Result"), port(SOURCE, "Input"))
        .unwrap_err();
    assert!(
        cycle.contains("2:out") && cycle.contains("4:second"),
        "{cycle}"
    );
    assert_eq!(schematic.wires().collect::<Vec<_>>(), wires);

    nodes.get_mut(&SOURCE).unwrap().batch.inputs[0].kind = ValueKind::Bool;
    let schematic = Schematic::new(nodes).unwrap();
    assert!(
        schematic
            .wire(port(LINK, "Result"), port(SOURCE, "Input"))
            .unwrap_err()
            .contains("type")
    );
}
