//! NG-467a: a Mesh Stack ends at the node wired to its `mesh` output.
use crate::meshops::stack_level::{self, StackGraph};
use crate::{Command, Editor};

/// A mesh with four cube steps, its item and their ids, bottom first.
fn four() -> (Editor, u64, Vec<u64>) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    for _ in 0..4 {
        e.dispatch(Command::MeshOpCreate("prim.cube.item".into()))
            .unwrap();
    }
    let item = e.scene.active().unwrap().id;
    let ops = order(&e, item);
    (e, item, ops)
}

fn stack(e: &Editor, item: u64) -> &crate::mesh_stack::MeshStack {
    e.scene.item(item).unwrap().mesh_stack.as_ref().unwrap()
}

fn order(e: &Editor, item: u64) -> Vec<u64> {
    stack(e, item).ops.iter().map(|o| o.id).collect()
}

/// The steps that run, bottom first.
fn running(e: &Editor, item: u64) -> Vec<u64> {
    let live = stack(e, item).ops.iter().filter(|o| o.live());
    live.map(|o| o.id).collect()
}

fn graph(e: &Editor, item: u64) -> StackGraph {
    stack_level::build(e, item).unwrap()
}

fn run(e: &mut Editor, line: &str) -> Result<(), String> {
    crate::command_line::run_line(e, line)
        .expect("headless")
        .map(|_| ())
}

fn wire(e: &mut Editor, item: u64, from: &str, to: &str) -> Result<(), String> {
    run(
        e,
        &format!("operandi.graph.connect level:stack:{item} from:{from}.mesh to:{to}.mesh"),
    )
}

fn polygons(e: &Editor, item: u64) -> usize {
    e.stack_result(item).map_or(0, |r| r.mesh.faces.len())
}

#[test]
fn ng467a_wiring_an_earlier_step_to_the_output_turns_the_later_ones_off_in_order() {
    let (mut e, item, ops) = four();
    assert_eq!(polygons(&e, item), 24);
    let mark = e.history_mark();
    wire(&mut e, item, &format!("op:{}", ops[1]), "result").unwrap();
    assert_eq!(e.steps_since(mark), 1);
    assert_eq!(order(&e, item), ops, "nothing moves");
    assert_eq!(running(&e, item), ops[..2]);
    assert_eq!(polygons(&e, item), 12);
    let g = graph(&e, item);
    // Every step keeps its wire, and the output takes its own.
    assert_eq!(stack_level::chain_steps(&g), ops);
    let into = |key: &str| {
        let w = g.wires.iter().find(|w| w.to == key && w.to_port == "mesh");
        w.unwrap().from.clone()
    };
    assert_eq!(into(&format!("op:{}", ops[2])), format!("op:{}", ops[1]));
    assert_eq!(into("result"), format!("op:{}", ops[1]));
    // Wiring the last one turns them all on again.
    wire(&mut e, item, &format!("op:{}", ops[3]), "result").unwrap();
    assert_eq!(running(&e, item), ops);
    assert!(!super::has_stack_end(&e.scene));
    // Base Mesh turns them all off; undo brings them back.
    wire(&mut e, item, "base", "result").unwrap();
    assert!(running(&e, item).is_empty());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(running(&e, item), ops);
}

#[test]
fn ng467a_the_end_is_saved_with_the_scene() {
    let (mut e, item, ops) = four();
    run(
        &mut e,
        &format!("operandi.meshStack.end item:{item} step:op:{}", ops[0]),
    )
    .unwrap();
    assert!(super::has_stack_end(&e.scene));
    let bytes = crate::persistence::encode(&e.scene).unwrap();
    let back = crate::persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.item(item).unwrap().mesh_stack,
        e.scene.item(item).unwrap().mesh_stack
    );
}

#[test]
fn ng467a_a_step_added_at_the_end_runs_and_the_later_ones_stay_off() {
    let (mut e, item, ops) = four();
    wire(&mut e, item, &format!("op:{}", ops[1]), "result").unwrap();
    run(
        &mut e,
        &format!("operandi.graph.add level:stack:{item} kind:prim.cube.item"),
    )
    .unwrap();
    let new = graph(&e, item).next_id - 1;
    assert_eq!(order(&e, item), [ops[0], ops[1], new, ops[2], ops[3]]);
    assert_eq!(running(&e, item), [ops[0], ops[1], new]);
    // One added after a step that is off is off too.
    run(
        &mut e,
        &format!(
            "operandi.graph.add level:stack:{item} kind:prim.cube.item after:op:{}",
            ops[2]
        ),
    )
    .unwrap();
    assert_eq!(running(&e, item), [ops[0], ops[1], new]);
    assert_eq!(order(&e, item).len(), 6);
}

#[test]
fn ng467a_deleting_or_unplugging_the_end_step_ends_the_stack_before_it() {
    for line in [
        "item.delete item:op:{item}:{op}",
        "operandi.meshStack.unplug deformer:op:{item}:{op}",
    ] {
        let (mut e, item, ops) = four();
        wire(&mut e, item, &format!("op:{}", ops[1]), "result").unwrap();
        let line = line
            .replace("{item}", &item.to_string())
            .replace("{op}", &ops[1].to_string());
        run(&mut e, &line).unwrap();
        assert_eq!(running(&e, item), ops[..1], "{line}");
        assert_eq!(stack(&e, item).end(), Some(ops[0]));
    }
}

#[test]
fn ng467a_moving_steps_keeps_the_ones_off_last() {
    let (mut e, item, ops) = four();
    wire(&mut e, item, &format!("op:{}", ops[1]), "result").unwrap();
    let mut to = |op: u64, position: usize| {
        run(
            &mut e,
            &format!("item.parent item:op:{item}:{op} position:{position}"),
        )
        .unwrap();
        let state = (order(&e, item), running(&e, item));
        e.dispatch(Command::Undo).unwrap();
        state
    };
    let [a, b, c, d] = ops[..] else { panic!() };
    // A step that runs, moved among the ones off, is off.
    assert_eq!(to(a, 3), (vec![b, c, d, a], vec![b]));
    // One that is off, moved among the ones that run, runs.
    assert_eq!(to(d, 0), (vec![d, a, b, c], vec![d, a, b]));
    // Two that are off swap.
    assert_eq!(to(d, 2), (vec![a, b, d, c], vec![a, b]));
    // So does the step the stack ends at: it then ends before it.
    assert_eq!(to(b, 3), (vec![a, c, d, b], vec![a]));
    assert_eq!(to(b, 0), (vec![b, a, c, d], vec![b, a]));
}

#[test]
fn ng467a_a_step_dropped_on_the_outputs_wire_becomes_the_end() {
    let (mut e, item, ops) = four();
    wire(&mut e, item, &format!("op:{}", ops[1]), "result").unwrap();
    let g = graph(&e, item);
    let (_, lines) = stack_level::move_before(&g, &format!("op:{}", ops[3]), "result").unwrap();
    for line in lines {
        run(&mut e, &line).unwrap();
    }
    assert_eq!(order(&e, item), [ops[0], ops[1], ops[3], ops[2]]);
    assert_eq!(running(&e, item), [ops[0], ops[1], ops[3]]);
}

#[test]
fn ng467a_an_unplugged_step_wired_to_the_output_joins_there() {
    let (mut e, item, ops) = four();
    run(
        &mut e,
        &format!("operandi.meshStack.unplug deformer:op:{item}:{}", ops[0]),
    )
    .unwrap();
    wire(&mut e, item, &format!("op:{}", ops[1]), "result").unwrap();
    let refused = run(
        &mut e,
        &format!("operandi.meshStack.end item:{item} step:{}", ops[0]),
    );
    assert!(refused.is_err());
    wire(&mut e, item, &format!("op:{}", ops[0]), "result").unwrap();
    assert_eq!(running(&e, item), [ops[1], ops[0]]);
    assert_eq!(order(&e, item), [ops[1], ops[0], ops[2], ops[3]]);
}

#[test]
fn ng467a_freeze_all_bakes_what_runs_and_keeps_the_rest_off() {
    let (mut e, item, ops) = four();
    wire(&mut e, item, &format!("op:{}", ops[1]), "result").unwrap();
    e.dispatch(Command::MeshOpFreezeAll).unwrap();
    assert_eq!(order(&e, item), ops[2..]);
    assert!(running(&e, item).is_empty());
    assert_eq!(e.scene.item(item).unwrap().mesh.faces.len(), 12);
    assert!(e.dispatch(Command::MeshOpFreezeAll).is_err());
}

#[test]
fn ng467a_moving_the_top_step_down_turns_nothing_off() {
    let (mut e, item, ops) = four();
    run(
        &mut e,
        &format!("item.parent item:op:{item}:{} position:0", ops[3]),
    )
    .unwrap();
    assert_eq!(running(&e, item), [ops[3], ops[0], ops[1], ops[2]]);
}
