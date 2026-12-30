//! A rig node's settings in Properties and on the node (NG-95, NG-221).
use eframe::egui::{self, CentralPanel, Context, Event, Modifiers, PointerButton, Shape, vec2};
use operandi_core::animation::ChannelKey;

use super::rig_node_props::RIG_NODE_TAB;
use super::schematic_canvas_tests::{Rig, button};
use crate::node_canvas::model::{
    BoxId, CanvasBox, CanvasModel, Display, Port, PortRef, Side, Wire,
};
use crate::node_canvas::value_cell::CellEdit;

/// The rig scene with a Clamp node whose `In` reads item 0's pos.X.
fn clamp() -> (Rig, u64) {
    let mut rig = Rig::new();
    let a = &mut rig.s.a;
    a.execute(&format!(
        "operandi.rig.modifierAdd kind:clamp item:{} inputs:In={}:pos.X",
        rig.s.ids[1], rig.s.ids[0]
    ));
    assert!(a.last_failure.is_none(), "{}", a.status);
    let id = a.editor.scene.animation.rig.pieces.last().unwrap().id;
    let from = ChannelKey::new(rig.s.ids[0], "pos.X");
    operandi_core::animation::write(&mut a.editor.scene, &from, 1.25).unwrap();
    (rig, id)
}

/// A click on a node of the page, or on empty canvas.
fn click(rig: &mut Rig, node: Option<&str>) {
    let at = match node {
        Some(key) => rig.on_node(key),
        None => rig.canvas().max - vec2(60., 60.),
    };
    let press = |down| button(at, PointerButton::Primary, down, Modifiers::NONE);
    rig.frame(vec![Event::PointerMoved(at)]);
    rig.frame(vec![press(true)]);
    rig.frame(vec![press(false)]);
    // Past the double-click time, so the next click is one of its own.
    for _ in 0..30 {
        rig.frame(vec![]);
    }
}

/// Every text the Properties tab paints.
fn rows(rig: &mut Rig, piece: u64) -> Vec<String> {
    let a = &mut rig.s.a;
    let ctx = Context::default();
    let mut shapes = vec![];
    for _ in 0..2 {
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            CentralPanel::default().show(ctx, |ui| a.rig_node_properties(ui, piece));
        });
        shapes = vec![];
        for c in out.shapes {
            super::schematic_canvas_tests::flatten(c.shape, &mut shapes);
        }
    }
    let text = |s: &Shape| match s {
        Shape::Text(t) => Some(t.galley.job.text.clone()),
        _ => None,
    };
    shapes.iter().filter_map(text).collect()
}

fn node(id: u64, inputs: &[&str]) -> CanvasBox {
    let port = |name: &str, side, i: usize| Port {
        name: name.into(),
        side,
        y: 30. + 20. * i as f32,
        ..Port::default()
    };
    let mut ports: Vec<Port> = (inputs.iter().enumerate())
        .map(|(i, p)| port(p, Side::Input, i))
        .collect();
    ports.push(port("out", Side::Output, inputs.len()));
    CanvasBox {
        id: BoxId(format!("piece:{id}")),
        rect: [0., 0., 200., 160.],
        value_w: 56.,
        display: Display::Expanded,
        ports,
        ..CanvasBox::default()
    }
}

#[test]
fn ng221_a_clicked_rig_node_shows_in_properties_and_selects_nothing() {
    let mut rig = Rig::new();
    let id = rig.s.a.editor.scene.animation.rig.pieces[0].id;
    let node = format!("piece:{id}");
    let item = rig.s.ids[1];
    rig.s.a.execute(&format!("select.item {item}"));
    let before = rig.s.a.property_tabs();
    click(&mut rig, Some(&node));
    assert_eq!(rig.s.a.property_tabs(), [RIG_NODE_TAB]);
    assert_eq!(rig.s.a.editor.scene.selected_items(), [item], "NG-164");
    // Another item's turn, then the node's again, then empty space.
    rig.s.a.execute(&format!("select.item {}", rig.s.ids[0]));
    assert_eq!(rig.s.a.property_tabs(), before);
    click(&mut rig, Some(&node));
    assert_eq!(rig.s.a.shown_rig_node(), Some(id));
    click(&mut rig, None);
    assert_eq!(rig.s.a.shown_rig_node(), None);
    // The item already selected, picked again in the Items list.
    click(&mut rig, Some(&node));
    rig.s.a.pick_item_row(rig.s.ids[0]);
    assert_eq!(rig.s.a.shown_rig_node(), None);
}

#[test]
fn ng221_a_deleted_rig_node_leaves_properties() {
    let mut rig = Rig::new();
    let id = rig.s.a.editor.scene.animation.rig.pieces[0].id;
    let node = format!("piece:{id}");
    click(&mut rig, Some(&node));
    assert_eq!(rig.s.a.shown_rig_node(), Some(id));
    rig.s
        .a
        .editor
        .scene
        .animation
        .rig
        .pieces
        .retain(|p| p.id != id);
    assert_eq!(rig.s.a.shown_rig_node(), None);
}

#[test]
fn ng261_the_tab_lists_a_nodes_settings_and_what_its_wires_bring() {
    let (mut rig, id) = clamp();
    let shown = rows(&mut rig, id);
    for want in ["In", "1.25 m", "Min", "Max", "Enable"] {
        assert!(shown.iter().any(|t| t == want), "{want}: {shown:?}");
    }
    let math = rig.s.a.editor.scene.animation.rig.pieces[0].id;
    let shown = rows(&mut rig, math);
    assert!(shown.iter().any(|t| t == "Operation"), "{shown:?}");
}

#[test]
fn ng95_a_modifiers_free_inputs_edit_and_its_wired_one_shows_its_number() {
    let (mut rig, id) = clamp();
    let mut model = CanvasModel {
        boxes: vec![node(id, &["In", "Min", "Max"])],
        ..CanvasModel::default()
    };
    model.wires.push(Wire {
        id: "0".into(),
        from: PortRef::new(&format!("item:{}", rig.s.ids[0]), "pos.X", Side::Output),
        to: PortRef::new(&format!("piece:{id}"), "In", Side::Input),
        ..Wire::default()
    });
    let cells = rig.s.a.value_cells(&model, None);
    let cells = cells.of(&format!("piece:{id}"));
    let keys: Vec<&str> = cells.iter().map(|(k, _)| k.channel.as_str()).collect();
    assert_eq!(keys, ["In", "min", "max"], "the output has no value");
    assert_eq!(cells[0].1.text, "1.25");
    assert!(cells[0].1.locked.is_some());
    assert_eq!(cells[1].1.locked, None);
    let key = cells[1].0.clone();
    let read = |rig: &Rig| operandi_core::animation::read(&rig.s.a.editor.scene, &key).unwrap();
    let was = read(&rig);
    let edits = vec![(key.clone(), CellEdit::Typed("-2".into()))];
    rig.s.a.value_cells_edit(edits);
    assert_eq!(read(&rig), -2., "{}", rig.s.a.status);
    rig.s.a.execute("undo");
    assert_eq!(read(&rig), was);
}
