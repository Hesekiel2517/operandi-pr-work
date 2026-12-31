//! A selection's or falloff's wire let go on empty space (NG-173).
use super::*;
use crate::node_canvas::events::{CanvasEvent, WireDrop};
use crate::tests::box_app;
use operandi_core::Command;

/// The app on the graph of a mesh with one step that has a `port` input.
fn setup(port: &str) -> (Operandi, OpRef) {
    let kind = if port == SELECTION {
        "poly.extrude.item"
    } else {
        "deform.bend.item"
    };
    let mut app = box_app();
    let item = app.editor.scene.items[0].id;
    app.editor.scene.selection.item = Some(item);
    app.editor
        .dispatch(Command::MeshOpCreate(kind.into()))
        .unwrap();
    let stack = app.editor.scene.item(item).unwrap().mesh_stack.as_ref();
    let op = stack.unwrap().ops[0].id;
    app.execute(&format!("operandi.graph.openLevel level:stack:{item}"));
    (app, OpRef { item, op })
}

fn graph(app: &Operandi, op: OpRef) -> StackGraph {
    stack_level::build(&app.editor, op.item).unwrap()
}

/// Lets a wire from input `port` of `node` go on empty space at `at`.
fn let_go(app: &mut Operandi, op: OpRef, node: &str, port: &str, at: Pos2) -> ChainAdd {
    let g = graph(app, op);
    app.schematic.stack.shell.pointer_page = at;
    let event = CanvasEvent::WireDropped {
        from: PortRef::new(node, port, Side::Input),
        lifted: None,
        drop: WireDrop::Empty,
    };
    let mut lines = vec![];
    let level = stack_level::address(op.item);
    app.stack_event(&g, &level, op.item, event, &mut lines);
    assert!(lines.is_empty(), "{lines:?}");
    let open = app.schematic.stack.chain_add.take();
    open.unwrap_or_else(|| panic!("no list for {port}"))
}

fn first_new(app: &Operandi, add: &ChainAdd) -> String {
    let entries = app.stack_chain_catalog(add).entries;
    let new = entries.into_iter().find(|e| e.id.starts_with("new:"));
    new.expect("a new one").id
}

const AT: Pos2 = Pos2::new(-300., 220.);

#[test]
fn ng173_a_chain_wire_on_empty_space_adds_what_is_picked_there() {
    for port in [SELECTION, FALLOFF] {
        let (mut app, op) = setup(port);
        let step = format!("op:{}", op.op);
        let add = let_go(&mut app, op, &step, port, AT);
        let id = first_new(&app, &add);
        let undo = app.editor.history.undo.len();
        app.stack_chain_add(&add, &id);
        assert_eq!(app.editor.history.undo.len(), undo + 1, "one undo step");
        let ids = rows(&app, op, port);
        assert_eq!(ids.len(), 1, "{port}: {}", app.status);
        let g = graph(&app, op);
        let key = chain_key(port, ids[0]);
        assert!(g.wires.iter().any(|w| w.from == key && w.to == step));
        let i = g.nodes.iter().position(|n| n.key == key).unwrap();
        let place = super::super::stack_canvas::places(&g)[i];
        let right = place.x + box_size(&g.nodes[i])[0];
        assert!((right - AT.x).abs() < 1. && (place.y - AT.y).abs() < 1.);
        app.editor.dispatch(Command::Undo).unwrap();
        assert!(rows(&app, op, port).is_empty(), "undone whole");
    }
}

#[test]
fn ng173_from_a_rows_input_it_goes_right_below_that_row() {
    for port in [SELECTION, FALLOFF] {
        let (mut app, op) = setup(port);
        let step = format!("op:{}", op.op);
        for _ in 0..2 {
            let add = target(
                &graph(&app, op),
                &PortRef::new(&step, port, Side::Input),
                AT,
            );
            let add = add.unwrap();
            let id = first_new(&app, &add);
            app.stack_chain_add(&add, &id);
        }
        let [low, high] = rows(&app, op, port)[..] else {
            panic!("two rows: {}", app.status);
        };
        let from = chain_key(port, high);
        let add = let_go(&mut app, op, &from, port, AT);
        // What the chain holds already isn't offered again.
        let offered = |id: u64| {
            let entries = app.stack_chain_catalog(&add).entries;
            entries.iter().any(|e| e.id == format!("{EXISTING}{id}"))
        };
        assert!(!offered(low) && !offered(high));
        let id = first_new(&app, &add);
        app.stack_chain_add(&add, &id);
        let now = rows(&app, op, port);
        assert_eq!((now.len(), now[0], now[2]), (3, low, high), "{port}");
    }
}

#[test]
fn ng173_a_wire_from_an_output_or_a_mesh_port_opens_no_chain_list() {
    let (app, op) = setup(SELECTION);
    let g = graph(&app, op);
    let step = format!("op:{}", op.op);
    let wire = |port: &str, side| target(&g, &PortRef::new(&step, port, side), AT);
    assert_eq!(wire(stack_level::MESH, Side::Input), None);
    assert_eq!(wire(SELECTION, Side::Output), None);
}
