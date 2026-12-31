//! The rig's Add list: on empty space, from a wire and into a wire
//! (NG-170, NG-173, NG-458; Sylvain, 2026-12-31).
use super::super::schematic_canvas_tests::{Rig, button, key};
use super::*;
use eframe::egui::{Event, Key, Modifiers, PointerButton, vec2};

/// Where the tests let a wire go, on the page.
const AT: [f32; 2] = [380., 260.];

/// Opens the list for a wire from `port` of `node` let go at [`AT`].
pub(in crate::rigging) fn let_go(rig: &mut Rig, node: &str, port: &str, side: Side) {
    let to = AddTo::From(PortRef::new(node, port, side), AT);
    rig.s.a.schematic_add_open(to, Pos2::new(300., 200.));
}

/// The open list's entries: (id, label, folder).
pub(in crate::rigging) fn listed(rig: &Rig) -> Vec<(String, String, String)> {
    let add = rig.s.a.schematic.adding.as_ref();
    let add = add.unwrap_or_else(|| panic!("no list: {}", rig.s.a.status));
    let row = |e: &Entry| (e.id.clone(), e.label.clone(), e.folder.join("/"));
    add.entries.iter().map(row).collect()
}

/// Picks entry `id` of the open list with Enter; the lines it ran.
pub(in crate::rigging) fn pick(rig: &mut Rig, id: &str) -> Vec<String> {
    assert!(listed(rig).iter().any(|e| e.0 == id), "{:?}", listed(rig));
    rig.frame(vec![]);
    let (state, _) = rig.s.a.add_browsers.get_mut(KEY).expect("open");
    state.selected = Some(id.to_owned());
    let mut lines = rig.frame(vec![key(Key::Enter)]).1;
    lines.extend(rig.frame(vec![]).1);
    assert!(rig.s.a.schematic.adding.is_none(), "the list closes");
    lines
}

fn undo_steps(rig: &Rig) -> usize {
    rig.s.a.editor.history.undo.len()
}

/// The rig's wires as `from|port>to|port`.
fn wires(rig: &Rig) -> Vec<String> {
    let model = rig_schematic::build(&rig.s.a.editor.scene);
    let text =
        |w: &rig_schematic::Wire| format!("{}|{}>{}|{}", w.from, w.from_port, w.to, w.to_port);
    model.wires.iter().map(text).collect()
}

fn place(rig: &Rig, key: &str) -> [f32; 2] {
    let ws = &rig.s.a.editor.scene.animation.rig.workspaces[0];
    let n = ws.nodes.iter().find(|n| n.key == key).expect("on the page");
    [n.x, n.y]
}

/// The one selected node, which is what was just added.
fn added(rig: &Rig) -> String {
    let picked = &rig.s.a.schematic.selected_nodes;
    assert_eq!(picked.len(), 1, "{picked:?} ({})", rig.s.a.status);
    picked.iter().next().unwrap().clone()
}

#[test]
fn ng173_an_outputs_wire_lists_ports_first_then_the_nodes_that_take_it() {
    let mut rig = Rig::compact();
    let item = rig.item(0);
    let_go(&mut rig, &item, "pos.Y", Side::Output);
    let rows = listed(&rig);
    assert_eq!(
        (rows[0].1.as_str(), rows[0].2.as_str()),
        ("Local nodegraph port", PORTS)
    );
    assert_eq!(rows[1].1, "Global nodegraph port");
    let nodes: Vec<&str> = rows.iter().skip(2).map(|r| r.0.as_str()).collect();
    assert!(nodes.contains(&"node:mod.math"), "{nodes:?}");
    // It has no input before it has a formula.
    assert!(!nodes.contains(&"node:mod.expression"), "{nodes:?}");

    let (undo, before) = (undo_steps(&rig), rig.s.a.editor.scene.clone());
    pick(&mut rig, "node:mod.math");
    let math = added(&rig);
    let wire = format!("{item}|pos.Y>{math}|A");
    assert!(wires(&rig).contains(&wire), "{:?}", wires(&rig));
    assert_eq!(place(&rig, &math), AT, "where the wire was let go");
    assert_eq!(undo_steps(&rig), undo + 1, "one undo step");
    rig.s.a.editor.dispatch(Command::Undo).unwrap();
    assert_eq!(rig.s.a.editor.scene.animation.rig, before.animation.rig);
}

#[test]
fn ng173_an_inputs_wire_lists_the_ports_it_can_use_then_the_nodes() {
    let mut rig = Rig::compact();
    let item = rig.item(2);
    let_go(&mut rig, &item, "scl.X", Side::Input);
    let rows = listed(&rig);
    assert!(rows.iter().all(|r| r.2 != PORTS), "no port yet: {rows:?}");
    pick(&mut rig, "node:mod.math");
    let math = added(&rig);
    let wire = format!("{math}|out>{item}|scl.X");
    assert!(wires(&rig).contains(&wire), "{:?}", wires(&rig));
    assert!(place(&rig, &math)[0] < AT[0], "its output is at the wire");
}

#[test]
fn ng458_a_node_picked_for_a_wire_goes_into_it() {
    let mut rig = Rig::compact();
    let (from, to) = (rig.item(0), rig.item(2));
    rig.s.a.execute(&format!(
        "operandi.graph.connect from:{from}.pos.Y to:{to}.scl.X"
    ));
    rig.frame(vec![]);
    let old = format!("{from}|pos.Y>{to}|scl.X");
    let page = rig.s.a.schematic.shown_page_view().expect("a page").clone();
    let is = |w: &rig_schematic::Wire| w.from == from && w.to == to;
    let i = page.schematic.wires.iter().position(is);
    let i = i.unwrap_or_else(|| panic!("{} {:?}", rig.s.a.status, wires(&rig)));
    let undo = undo_steps(&rig);
    let screen = Pos2::new(300., 200.);
    rig.s.a.schematic_add_into(&page, &i.to_string(), screen);
    pick(&mut rig, "node:mod.clamp");
    let clamp = added(&rig);
    let now = wires(&rig);
    assert!(!now.contains(&old), "{now:?}");
    assert!(now.contains(&format!("{from}|pos.Y>{clamp}|A")), "{now:?}");
    assert!(now.contains(&format!("{clamp}|out>{to}|scl.X")), "{now:?}");
    assert_eq!(undo_steps(&rig), undo + 1, "one undo step");
    rig.s.a.editor.dispatch(Command::Undo).unwrap();
    assert!(wires(&rig).contains(&old), "the wire is back");
}

#[test]
fn ng457_tab_over_the_page_adds_a_node_at_the_pointer() {
    let mut rig = Rig::compact();
    let rect = rig.canvas();
    let at = rect.right_bottom() - vec2(60., 60.);
    rig.frame(vec![Event::PointerMoved(at)]);
    rig.frame(vec![key(Key::Tab)]);
    let rows = listed(&rig);
    assert_eq!(rows.len(), operandi_core::rig::MODIFIERS.len(), "{rows:?}");
    let before = wires(&rig);
    let t = rig.s.a.schematic.transform.unwrap();
    pick(&mut rig, "node:mod.math");
    let math = added(&rig);
    let to = t.to_page(at);
    let p = place(&rig, &math);
    assert!((p[0] - to.x).abs() <= 1. && (p[1] - to.y).abs() <= 1.);
    assert_eq!(wires(&rig), before, "wired to nothing");
}

#[test]
fn ng457_the_empty_space_menu_has_add_node() {
    let mut rig = Rig::compact();
    let at = rig.canvas().right_bottom() - vec2(80., 200.);
    let press = |p, b, down| button(p, b, down, Modifiers::NONE);
    rig.frame(vec![Event::PointerMoved(at)]);
    rig.frame(vec![press(at, PointerButton::Secondary, true)]);
    rig.frame(vec![press(at, PointerButton::Secondary, false)]);
    rig.frame(vec![]);
    let row = rig.texts().into_iter().find(|(t, _)| t == "Add Node…");
    let p = row.expect("in the menu").1.center();
    rig.frame(vec![Event::PointerMoved(p)]);
    rig.frame(vec![press(p, PointerButton::Primary, true)]);
    rig.frame(vec![press(p, PointerButton::Primary, false)]);
    assert!(!listed(&rig).is_empty());
}

#[test]
fn ng173_escape_leaves_nothing_behind() {
    let mut rig = Rig::compact();
    let item = rig.item(0);
    let before = rig.s.a.editor.scene.animation.rig.clone();
    let_go(&mut rig, &item, "pos.Y", Side::Output);
    rig.frame(vec![]);
    rig.frame(vec![key(Key::Escape)]);
    rig.frame(vec![]);
    assert!(rig.s.a.schematic.adding.is_none());
    assert_eq!(rig.s.a.editor.scene.animation.rig, before);
}

#[test]
fn ng173_a_ports_own_wire_adds_a_node_fed_by_the_port() {
    let mut rig = Rig::compact();
    let (_, giving) = super::super::schematic_channel_pick_tests::lift_port(&mut rig);
    let_go(&mut rig, &giving, "out", Side::Output);
    assert!(listed(&rig).iter().all(|r| r.2 != PORTS));
    pick(&mut rig, "node:mod.math");
    let math = added(&rig);
    let p = &rig.s.a.editor.scene.animation.rig.graph_ports[0];
    assert!(p.instances[1].feeds.contains(&format!("{math}|A")));
    let wire = format!("{}|pos.Y>{math}|A", rig.item(0));
    assert!(wires(&rig).contains(&wire), "{:?}", wires(&rig));
}
