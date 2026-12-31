//! The channel menu on an item node's "+" (node graph plan 2.2b, #1394;
//! NG-178, NG-178a, NG-179).
use super::schematic_add::tests::{let_go, listed, pick};
use super::schematic_canvas_tests::{Rig, button, key};
use super::schematic_channel_pick::{ChannelPick, pick_line, pick_rows};
use crate::node_canvas::model::Side;
use eframe::egui::{Key, Modifiers, PointerButton, Pos2};
use operandi_core::nodes::graph_model::PortType;

/// A "+" button's centre is this far from its word: the 4-point gap and
/// the 7-point radius (`paint_fan::paint_button`).
const WORD_TO_BUTTON: f32 = 11.;

fn menu(rig: &Rig, item: u64, input: bool) -> ChannelPick {
    let _ = rig;
    ChannelPick {
        item,
        input,
        line: None,
        wire: None,
        other: None,
        whole: vec![],
        port_lines: vec![],
        taken: vec![],
        matrix: false,
        at: Pos2::ZERO,
        search: String::new(),
        held: false,
        stack: None,
    }
}

impl Rig {
    /// The "+" button on one side of a compact node, from its word: OUT
    /// sits left of its button, IN right of it (Sylvain, 2026-12-15).
    fn plus_dot(&mut self, node: &str, output: bool) -> Pos2 {
        let middle = self.middle_of(node);
        self.hover(middle);
        let word = if output { "OUT" } else { "IN" };
        let texts = self.texts();
        let (_, r) = texts
            .iter()
            .find(|(t, _)| t == word)
            .unwrap_or_else(|| panic!("no {word} on {node}: {texts:?}"));
        if output {
            Pos2::new(r.right() + WORD_TO_BUTTON, r.center().y)
        } else {
            Pos2::new(r.left() - WORD_TO_BUTTON, r.center().y)
        }
    }

    fn click_plus(&mut self, p: Pos2) -> Vec<String> {
        let mut lines = vec![];
        for events in [
            vec![eframe::egui::Event::PointerMoved(p)],
            vec![button(p, PointerButton::Primary, true, Modifiers::NONE)],
            vec![button(p, PointerButton::Primary, false, Modifiers::NONE)],
            vec![],
        ] {
            lines.extend(self.frame(events).1);
        }
        lines
    }
}

#[test]
fn ng178_the_menu_offers_the_channels_not_on_that_side_and_filters_by_search() {
    let rig = Rig::new();
    let item = rig.s.ids[0];
    let scene = &rig.s.a.editor.scene;
    let mut pick = menu(&rig, item, false);
    pick.taken = vec!["pos.X".into()];
    let names: Vec<String> = pick_rows(scene, &pick)
        .into_iter()
        .map(|r| r.name)
        .collect();
    assert!(names.iter().any(|n| n == "pos.Y"), "{names:?}");
    let taken = pick_rows(scene, &pick)
        .into_iter()
        .find(|r| r.name == "pos.X")
        .expect("listed greyed");
    assert!(taken.refused.is_some(), "already on that side");
    pick.search = "ROT".into();
    let names: Vec<String> = pick_rows(scene, &pick)
        .into_iter()
        .map(|r| r.name)
        .collect();
    assert!(!names.is_empty());
    assert!(
        names.iter().all(|n| n.to_lowercase().contains("rot")),
        "{names:?}"
    );
}

#[test]
fn ng178_channels_that_don_t_fit_the_wire_are_listed_with_the_reason() {
    let rig = Rig::new();
    let scene = &rig.s.a.editor.scene;
    let mut pick = menu(&rig, rig.s.ids[0], true);
    pick.search = "pos.x".into();
    pick.wire = Some(PortType::Matrix);
    let rows = pick_rows(scene, &pick);
    let pos_x = rows.iter().find(|r| r.name == "pos.X").expect("pos.X");
    let why = pos_x.refused.as_deref().expect("a matrix wire doesn't fit");
    assert!(why.contains("doesn't fit"), "{why}");
    pick.wire = Some(PortType::Number);
    let rows = pick_rows(scene, &pick);
    assert!(rows.iter().all(|r| r.refused.is_none()), "{rows:?}");
}

#[test]
fn ng178a_a_pick_without_a_wire_maps_the_channel_on_that_side() {
    let rig = Rig::new();
    let pick = menu(&rig, 7, true);
    assert_eq!(
        pick_line(&pick, "pos.Y"),
        "operandi.graph.map node:item:7 channel:{pos.Y} as:input"
    );
    let mut wired = menu(&rig, 7, false);
    wired.line = Some("operandi.rig.linkAdd driven:3:scl.Z driver:7:{}".into());
    assert_eq!(
        pick_line(&wired, "pos.Y"),
        "operandi.rig.linkAdd driven:3:scl.Z driver:7:pos.Y"
    );
}

#[test]
fn ng178a_clicking_plus_opens_the_menu_and_enter_maps_the_first_channel() {
    let mut rig = Rig::compact();
    let item = rig.item(0);
    let at = rig.plus_dot(&item, true);
    rig.click_plus(at);
    let pick = rig.s.a.schematic.pick.clone().expect("the menu is open");
    assert!(!pick.input, "the output side's +");
    assert!(pick.line.is_none());
    let lines = rig.frame(vec![key(Key::Enter)]).1;
    assert_eq!(lines.len(), 1, "{lines:?}");
    let line = &lines[0];
    assert!(
        line.starts_with(&format!("operandi.graph.map node:{item} "))
            && line.ends_with("as:output"),
        "{line}"
    );
    assert!(rig.s.a.schematic.pick.is_none(), "the pick closes the menu");
    let ok = rig.s.a.history.log.records.back().is_some_and(|r| r.ok);
    assert!(ok, "{}", rig.s.a.status);
}

#[test]
fn ng178_esc_closes_the_menu_and_changes_nothing() {
    let mut rig = Rig::compact();
    let item = rig.item(0);
    let at = rig.plus_dot(&item, false);
    rig.click_plus(at);
    assert!(rig.s.a.schematic.pick.as_ref().is_some_and(|p| p.input));
    let lines = rig.frame(vec![key(Key::Escape)]).1;
    assert!(lines.is_empty(), "{lines:?}");
    assert!(rig.s.a.schematic.pick.is_none());
}

#[test]
fn pressing_plus_opens_the_menu_and_letting_go_on_a_row_picks_it() {
    let mut rig = Rig::compact();
    let item = rig.item(0);
    let at = rig.plus_dot(&item, true);
    rig.frame(vec![eframe::egui::Event::PointerMoved(at)]);
    rig.frame(vec![button(
        at,
        PointerButton::Primary,
        true,
        Modifiers::NONE,
    )]);
    let pick = rig.s.a.schematic.pick.clone().expect("open on the press");
    assert!(pick.held, "the button is still down");
    let first = pick_rows(&rig.s.a.editor.scene, &pick)
        .into_iter()
        .find(|r| r.refused.is_none())
        .expect("a channel to add")
        .name;
    let row = rig
        .texts()
        .into_iter()
        .find(|(t, _)| *t == first)
        .map(|(_, r)| r.center())
        .expect("its row on screen");
    rig.frame(vec![eframe::egui::Event::PointerMoved(row)]);
    assert!(rig.s.a.schematic.pick.is_some(), "still open while held");
    let lines = rig
        .frame(vec![button(
            row,
            PointerButton::Primary,
            false,
            Modifiers::NONE,
        )])
        .1;
    assert_eq!(
        lines,
        vec![format!(
            "operandi.graph.map node:{item} channel:{first} as:output"
        )]
    );
    assert!(rig.s.a.schematic.pick.is_none(), "the pick closes it");
}

#[test]
fn letting_go_of_plus_where_it_was_pressed_leaves_the_menu_open_for_a_click() {
    let mut rig = Rig::compact();
    let item = rig.item(0);
    let at = rig.plus_dot(&item, false);
    let lines = rig.click_plus(at);
    assert!(lines.is_empty(), "{lines:?}");
    let pick = rig.s.a.schematic.pick.clone().expect("still open");
    assert!(pick.input && !pick.held);
}

impl Rig {
    /// The port dot drawn beside a menu channel: the small circle on that
    /// channel's row nearest its name (a node's dot can sit level with it).
    fn menu_dot(&mut self, channel: &str) -> Pos2 {
        let row = self
            .texts()
            .into_iter()
            .find(|(t, _)| t == channel)
            .map(|(_, r)| r)
            .unwrap_or_else(|| panic!("no {channel} row"));
        let (shapes, _) = self.frame(vec![]);
        shapes
            .iter()
            .filter_map(|s| match s {
                eframe::egui::epaint::Shape::Circle(c)
                    if (c.center.y - row.center().y).abs() < 3. && c.radius < 7. =>
                {
                    Some(c.center)
                }
                _ => None,
            })
            .min_by(|a, b| row.distance_to_pos(*a).total_cmp(&row.distance_to_pos(*b)))
            .unwrap_or_else(|| panic!("no dot on the {channel} row"))
    }
}

#[test]
fn a_channel_s_dot_in_the_menu_drags_a_wire_that_links_it_to_the_port_it_is_let_go_on() {
    let mut rig = Rig::compact();
    let (item, piece) = (rig.item(0), rig.piece_key());
    let at = rig.plus_dot(&item, true);
    rig.click_plus(at);
    assert!(rig.s.a.schematic.pick.is_some(), "the OUT menu is open");
    let dot = rig.menu_dot("pos.Y");
    let step = dot + eframe::egui::vec2(20., 0.);
    for events in [
        vec![eframe::egui::Event::PointerMoved(dot)],
        vec![button(dot, PointerButton::Primary, true, Modifiers::NONE)],
        vec![eframe::egui::Event::PointerMoved(step)],
        vec![],
    ] {
        rig.frame(events);
    }
    assert!(rig.s.a.schematic.menu_wire.is_some(), "a wire is drawn");
    // The piece lights up the inputs that can take it; B is one.
    let to = rig.fan_dot("B", false);
    let mut lines = vec![];
    for events in [
        vec![eframe::egui::Event::PointerMoved(to)],
        vec![button(to, PointerButton::Primary, false, Modifiers::NONE)],
        vec![],
    ] {
        lines.extend(rig.frame(events).1);
    }
    let id = piece.trim_start_matches("piece:");
    assert!(
        lines
            .iter()
            .any(|l| l.contains(&format!("piece:{id}")) && l.contains("B=") && l.contains("pos.Y")),
        "pos.Y wired into B: {lines:?} ({})",
        rig.s.a.status
    );
    assert!(rig.s.a.schematic.menu_wire.is_none());
    assert!(rig.s.a.schematic.pick.is_none(), "the menu closes");
}

/// Opens the OUT menu on the rig's first item and drags `pos.Y` out of it
/// to `by` from its row; the button stays down.
fn drag_menu_wire(rig: &mut Rig, by: eframe::egui::Vec2) -> (Pos2, Pos2) {
    let item = rig.item(0);
    let at = rig.plus_dot(&item, true);
    rig.click_plus(at);
    let dot = rig.menu_dot("pos.Y");
    for events in [
        vec![eframe::egui::Event::PointerMoved(dot)],
        vec![button(dot, PointerButton::Primary, true, Modifiers::NONE)],
        vec![eframe::egui::Event::PointerMoved(dot + by)],
        vec![],
    ] {
        rig.frame(events);
    }
    (dot, dot + by)
}

#[test]
fn ng178b_a_menu_wire_leaves_from_the_port_it_would_make() {
    let mut rig = Rig::compact();
    let item = rig.item(0);
    let middle = rig.middle_of(&item);
    let (row, _) = drag_menu_wire(&mut rig, eframe::egui::vec2(120., 140.));
    let wire = rig
        .s
        .a
        .schematic
        .menu_wire
        .clone()
        .expect("a wire is drawn");
    assert_ne!(wire.start, row, "not from the menu's row");
    assert!(
        (wire.start.y - middle.y).abs() < 60. && wire.start.x > middle.x,
        "on the node's output side: {:?}, node at {middle:?}",
        wire.start
    );
    let map = |rig: &Rig| {
        operandi_core::rigging::rig_node_maps::map_of(&rig.s.a.editor.scene, rig.s.ids[0]).cloned()
    };
    assert!(map(&rig).is_none(), "shown, not mapped yet");
}

#[test]
fn ng178b_a_menu_wire_let_go_on_empty_background_changes_nothing() {
    let mut rig = Rig::compact();
    let (_, empty) = drag_menu_wire(&mut rig, eframe::egui::vec2(120., 140.));
    let up = button(empty, PointerButton::Primary, false, Modifiers::NONE);
    let mut lines = rig.frame(vec![up]).1;
    lines.extend(rig.frame(vec![]).1);
    assert!(lines.is_empty(), "{lines:?}");
    assert!(rig.s.a.schematic.menu_wire.is_none());
    assert!(rig.s.a.schematic.adding.is_none(), "no list");
}

#[test]
fn ng188_an_outputs_wire_let_go_on_empty_space_makes_a_nodegraph_port() {
    for global in [false, true] {
        let mut rig = Rig::compact();
        let item = rig.item(0);
        let undo = rig.s.a.editor.history.undo.len();
        let_go(&mut rig, &item, "pos.Y", Side::Output);
        pick(&mut rig, if global { "port:global" } else { "port:local" });
        let ports = &rig.s.a.editor.scene.animation.rig.graph_ports;
        assert_eq!(ports.len(), 1, "{}", rig.s.a.status);
        assert_eq!((ports[0].node.as_str(), ports[0].global), (&*item, global));
        assert!(ports[0].channel == "pos.Y" && ports[0].instances[0].receiving);
        assert_eq!(rig.s.a.editor.history.undo.len(), undo + 1, "one undo step");
        // Its instance is drawn on the page, under its name (NG-127c), and
        // selected, so its box can rename it.
        let (name, id) = (ports[0].name.clone(), ports[0].id);
        assert!(
            rig.s
                .a
                .schematic
                .selected_nodes
                .contains(&format!("ngport:{id}.0"))
        );
        assert!(rig.texts().iter().any(|(t, _)| *t == name), "{name}");
    }
}

#[test]
fn ng189_an_input_picks_a_port_from_the_list_and_gets_a_giving_instance() {
    let mut rig = Rig::compact();
    let (item, piece) = (rig.item(0), rig.piece_key());
    let ws = rig.s.a.editor.scene.animation.rig.workspaces[0].id;
    for line in [
        format!("operandi.graph.map node:{item} channel:pos.Y as:output"),
        format!(
            "operandi.graph.ngPortAdd workspace:{ws} node:{item} channel:pos.Y name:Lift at:400/40"
        ),
    ] {
        rig.s.a.execute(&line);
    }
    let id = rig.s.a.editor.scene.animation.rig.graph_ports[0].id;
    let_go(&mut rig, &piece, "B", Side::Input);
    let rows = listed(&rig);
    assert_eq!(
        (rows[0].1.as_str(), rows[0].2.as_str()),
        ("Lift", "Nodegraph Ports")
    );
    let lines = pick(&mut rig, &format!("use:{id}"));
    assert!(
        lines
            .iter()
            .any(|l| l.contains("B=") && l.contains("pos.Y")),
        "the rig wire from the source: {lines:?} ({})",
        rig.s.a.status
    );
    let p = &rig.s.a.editor.scene.animation.rig.graph_ports[0];
    assert_eq!(p.instances.len(), 2, "{lines:?} ({})", rig.s.a.status);
    assert_eq!(p.instances[1].feeds, [format!("{piece}|B")]);
    // Two instances on the page, under the same name.
    rig.frame(vec![]);
    assert!(rig.texts().iter().filter(|(t, _)| t == "Lift").count() >= 2);
    // Delete on the giving instance takes it and its wire away.
    // Keys reach the canvas while the pointer is over it.
    let over = Pos2::new(300., 300.);
    rig.frame(vec![eframe::egui::Event::PointerMoved(over)]);
    rig.s.a.schematic.selected_nodes = [format!("ngport:{id}.1")].into_iter().collect();
    let lines = rig.frame(vec![key(Key::Delete)]).1;
    assert!(
        lines.iter().any(|l| l.contains("ngPortUnplace")),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|l| l.contains("operandi.rig.unwire")),
        "{lines:?}"
    );
    assert_eq!(
        rig.s.a.editor.scene.animation.rig.graph_ports[0]
            .instances
            .len(),
        1
    );
}

/// A port "Lift" from item 0's pos.Y, with a giving instance feeding the
/// piece's B: (receiving key, giving key).
pub(super) fn lift_port(rig: &mut Rig) -> (String, String) {
    let (item, piece) = (rig.item(0), rig.piece_key());
    let ws = rig.s.a.editor.scene.animation.rig.workspaces[0].id;
    for line in [
        format!("operandi.graph.map node:{item} channel:pos.Y as:output"),
        format!(
            "operandi.graph.ngPortAdd workspace:{ws} node:{item} channel:pos.Y name:Lift at:400/40"
        ),
    ] {
        rig.s.a.execute(&line);
    }
    let id = rig.s.a.editor.scene.animation.rig.graph_ports[0].id;
    // The page as it is now, with pos.Y mapped as an output.
    rig.frame(vec![]);
    let view = rig.s.a.schematic.shown_page_view().expect("a page").clone();
    let to = crate::node_canvas::model::PortRef::new(
        &piece,
        "B",
        crate::node_canvas::model::Side::Input,
    );
    let lines = rig.s.a.schematic_port_feed_lines(
        operandi_core::schematic_pages::PageId::Saved(ws),
        &view,
        id,
        None,
        &to,
        [420., 220.],
    );
    for line in lines {
        rig.s.a.execute(&line);
    }
    assert_eq!(
        rig.s.a.editor.scene.animation.rig.graph_ports[0]
            .instances
            .len(),
        2
    );
    assert!(
        rig.s
            .a
            .editor
            .scene
            .animation
            .rig
            .pieces
            .iter()
            .any(|p| format!("{p:?}").contains("pos.Y")),
        "the rig wire from the source to B"
    );
    (format!("ngport:{id}.0"), format!("ngport:{id}.1"))
}

/// How far left of a name its ring reaches, in screen points.
const RING_REACH: f32 = 30.;

#[test]
fn ng127c_a_port_s_name_never_crosses_its_ring_in_either_flow() {
    for vertical in [false, true] {
        let mut rig = Rig::compact();
        rig.s.a.ui_preferences.rig_vertical = vertical;
        lift_port(&mut rig);
        let (shapes, _) = rig.frame(vec![]);
        let names: Vec<_> = rig
            .texts()
            .into_iter()
            .filter(|(t, _)| t == "Lift")
            .map(|(_, r)| r)
            .collect();
        assert_eq!(names.len(), 2, "both instances named");
        // The ring's dashes: short segments; every one stays off the names.
        let dashes: Vec<[Pos2; 2]> = shapes
            .iter()
            .filter_map(|s| match s {
                eframe::egui::epaint::Shape::LineSegment { points, .. }
                    if points[0].distance(points[1]) < 4. =>
                {
                    Some(*points)
                }
                _ => None,
            })
            .collect();
        assert!(!dashes.is_empty(), "rings drawn");
        for name in &names {
            for d in &dashes {
                assert!(
                    !name.contains(d[0]) && !name.contains(d[1]),
                    "vertical {vertical}: a dash at {d:?} crosses the name at {name:?}"
                );
            }
        }
        if !vertical {
            // Centred on its dot: the ring's middle is level with the name.
            for name in &names {
                // The ring sits beside its name, on one side; the dashed
                // port link (NG-127d) may pass close by on the other. The
                // ring is the side whose dashes are as wide as they're
                // tall (a circle); the link's are a narrow run.
                let side = |left: bool| -> [f32; 4] {
                    dashes
                        .iter()
                        .filter(|d| (d[0].y - name.center().y).abs() < 15.)
                        .filter(|d| {
                            if left {
                                d[0].x < name.left() && d[0].x > name.left() - RING_REACH
                            } else {
                                d[0].x > name.right() && d[0].x < name.right() + RING_REACH
                            }
                        })
                        .flat_map(|d| [d[0], d[1]])
                        .fold([f32::MAX, f32::MIN, f32::MAX, f32::MIN], |b, p| {
                            [b[0].min(p.x), b[1].max(p.x), b[2].min(p.y), b[3].max(p.y)]
                        })
                };
                let width = |b: &[f32; 4]| b[1] - b[0];
                let ring = [side(true), side(false)]
                    .into_iter()
                    .max_by(|a, b| width(a).total_cmp(&width(b)))
                    .unwrap();
                let (lo, hi) = (ring[2], ring[3]);
                assert!(hi > lo, "a ring beside {name:?}");
                let mid = (lo + hi) / 2.;
                assert!(
                    (name.center().y - mid).abs() < 2.,
                    "name {name:?} off its ring's middle {mid}"
                );
            }
        }
    }
}

#[test]
fn ng127d_port_links_toggle_and_are_on_by_default() {
    let mut rig = Rig::compact();
    assert!(rig.s.a.ui_preferences.graph_port_links);
    lift_port(&mut rig);
    rig.s.a.execute("operandi.graph.portLinks value:toggle");
    assert!(!rig.s.a.ui_preferences.graph_port_links);
    rig.s.a.execute("operandi.graph.portLinks value:on");
    assert!(rig.s.a.ui_preferences.graph_port_links);
}

/// Clicks the text `label` on screen and returns the lines it ran.
fn click_text(rig: &mut Rig, label: &str) -> Vec<String> {
    rig.frame(vec![]);
    let at = rig
        .texts()
        .into_iter()
        .find(|(t, _)| t == label)
        .map(|(_, r)| r.center())
        .unwrap_or_else(|| panic!("{label} on screen: {:?}", rig.texts()));
    let mut lines = vec![];
    for events in [
        vec![eframe::egui::Event::PointerMoved(at)],
        vec![button(at, PointerButton::Primary, true, Modifiers::NONE)],
        vec![button(at, PointerButton::Primary, false, Modifiers::NONE)],
        vec![],
    ] {
        lines.extend(rig.frame(events).1);
    }
    lines
}

#[test]
fn ng69_deleting_the_receiving_instance_unbinds_and_bind_wires_it_again() {
    let mut rig = Rig::compact();
    let (receiving, _) = lift_port(&mut rig);
    let piece = rig.piece_key();
    // Keys reach the canvas while the pointer is over it.
    rig.frame(vec![eframe::egui::Event::PointerMoved(Pos2::new(
        300., 300.,
    ))]);
    rig.s.a.schematic.selected_nodes = [receiving].into_iter().collect();
    let lines = rig.frame(vec![key(Key::Delete)]).1;
    assert!(
        lines.iter().any(|l| l.contains("ngPortUnbind")),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|l| l.contains("operandi.rig.unwire")),
        "the source's wire to B goes: {lines:?}"
    );
    let p = &rig.s.a.editor.scene.animation.rig.graph_ports[0];
    assert!(p.node.is_empty(), "unbound");
    assert_eq!(p.instances.len(), 1, "the giving instance stays");
    assert_eq!(p.instances[0].feeds, [format!("{piece}|B")]);
    rig.frame(vec![]);
    assert_eq!(rig.texts().iter().filter(|(t, _)| t == "Lift").count(), 1);

    // An output's wire let go on the background offers to bind it.
    let id = rig.s.a.editor.scene.animation.rig.graph_ports[0].id;
    let item = rig.item(0);
    let_go(&mut rig, &item, "pos.Y", Side::Output);
    let lines = pick(&mut rig, &format!("bind:{id}"));
    assert!(lines.iter().any(|l| l.contains("ngPortBind")), "{lines:?}");
    assert!(
        lines
            .iter()
            .any(|l| l.contains("B=") && l.contains("pos.Y")),
        "the source is wired to B again: {lines:?} ({})",
        rig.s.a.status
    );
    let p = &rig.s.a.editor.scene.animation.rig.graph_ports[0];
    assert_eq!(p.node, rig.item(0));
    assert_eq!(p.instances.len(), 2);
}

#[test]
fn ng188_an_output_that_feeds_a_port_places_another_instance_of_it() {
    let mut rig = Rig::compact();
    lift_port(&mut rig);
    let item = rig.item(0);
    let_go(&mut rig, &item, "pos.Y", Side::Output);
    let id = rig.s.a.editor.scene.animation.rig.graph_ports[0].id;
    let rows = listed(&rig);
    assert_eq!(rows[0].1, "Another instance of \"Lift\"");
    assert!(!rows.iter().any(|r| r.0.starts_with("port:")), "{rows:?}");
    let lines = pick(&mut rig, &format!("another:{id}"));
    assert!(lines.iter().any(|l| l.contains("ngPortPlace")), "{lines:?}");
    let p = &rig.s.a.editor.scene.animation.rig.graph_ports[0];
    assert_eq!(p.instances.len(), 3);
    assert!(!p.instances[2].receiving && p.instances[2].feeds.is_empty());
}

#[test]
fn ng189_a_selected_instance_shows_its_port_and_delete_port_removes_it() {
    let mut rig = Rig::compact();
    let (_, giving) = lift_port(&mut rig);
    rig.s.a.schematic.selected_nodes = [giving].into_iter().collect();
    rig.frame(vec![]);
    let texts: Vec<String> = rig.texts().into_iter().map(|(t, _)| t).collect();
    for want in ["Nodegraph port", "Instances: 2", "Inputs fed: 1"] {
        assert!(texts.iter().any(|t| t == want), "{want} in {texts:?}");
    }
    assert!(texts.iter().any(|t| t.starts_with("Source: ")), "{texts:?}");
    let lines = click_text(&mut rig, "Delete port");
    assert!(
        lines.iter().any(|l| l.contains("ngPortRemove")),
        "{lines:?}"
    );
    assert!(rig.s.a.editor.scene.animation.rig.graph_ports.is_empty());
}

/// A point on the port wire `key`, found by clicking the middle of every
/// wire drawn; it is left picked.
fn pick_port_wire(rig: &mut Rig, key: &str) -> Pos2 {
    use eframe::egui::epaint::Shape;
    let mids: Vec<Pos2> = rig
        .frame(vec![])
        .0
        .iter()
        .filter_map(|s| match s {
            Shape::CubicBezier(c) => Some(c.sample(0.5)),
            _ => None,
        })
        .collect();
    for at in mids {
        for pressed in [None, Some(true), Some(false)] {
            let e = match pressed {
                None => eframe::egui::Event::PointerMoved(at),
                Some(p) => button(at, PointerButton::Primary, p, Modifiers::NONE),
            };
            rig.frame(vec![e]);
        }
        rig.frame(vec![]);
        if rig.s.a.schematic.selected_port_wires.contains(key) {
            return at;
        }
    }
    panic!("no wire {key} to click");
}

#[test]
fn ng130c_a_port_wire_is_picked_and_deleted_as_any_other() {
    let mut rig = Rig::compact();
    let (receiving, giving) = lift_port(&mut rig);
    let (item, piece) = (rig.item(0), rig.piece_key());
    let feeds = |rig: &Rig| {
        let p = &rig.s.a.editor.scene.animation.rig.graph_ports[0];
        p.instances.iter().map(|i| i.feeds.len()).sum::<usize>()
    };
    // The giving wire: the input is no longer fed, both instances stay.
    pick_port_wire(&mut rig, &format!("{giving}|out>{piece}|B"));
    let undo = rig.s.a.editor.history.undo.len();
    assert!(rig.s.a.schematic.selected_wires.is_empty());
    let lines = rig.frame(vec![key(Key::Delete)]).1;
    assert!(lines.iter().any(|l| l.contains("rig.unwire")), "{lines:?}");
    assert_eq!(feeds(&rig), 0, "{lines:?} ({})", rig.s.a.status);
    assert!(rig.s.a.schematic.selected_port_wires.is_empty());
    let p = &rig.s.a.editor.scene.animation.rig.graph_ports[0];
    assert_eq!(p.instances.len(), 2);
    assert_eq!(rig.s.a.editor.history.undo.len(), undo + 1, "one undo step");
    rig.s.a.run(operandi_core::Command::Undo);
    rig.frame(vec![]);
    assert_eq!(feeds(&rig), 1);
    // The receiving wire: the port is unbound, its giving instance stays.
    pick_port_wire(&mut rig, &format!("{item}|pos.Y>{receiving}|in"));
    rig.frame(vec![key(Key::Backspace)]);
    let p = &rig.s.a.editor.scene.animation.rig.graph_ports[0];
    assert!(p.node.is_empty(), "unbound");
    assert_eq!((p.instances.len(), feeds(&rig)), (1, 1));
}

#[test]
fn ng130c_a_port_wire_is_cut_and_bent_as_any_other() {
    let mut rig = Rig::compact();
    let (_, giving) = lift_port(&mut rig);
    let wire = format!("{giving}|out>{}|B", rig.piece_key());
    let ws = rig.s.a.editor.scene.animation.rig.workspaces[0].id;
    let at = pick_port_wire(&mut rig, &wire);
    // Past the time a third click would count with the first two.
    for _ in 0..30 {
        rig.frame(vec![]);
    }
    rig.double_click(at);
    let elbows = |rig: &Rig| {
        let scene = &rig.s.a.editor.scene;
        operandi_core::rigging::schematic_elbows::elbows(scene, ws, &wire).len()
    };
    assert_eq!(elbows(&rig), 1, "{}", rig.s.a.status);
    // A middle-drag across it, near where the elbow is.
    let (a, b) = (
        at - eframe::egui::vec2(30., 41.),
        at + eframe::egui::vec2(30., 40.),
    );
    for events in [
        vec![eframe::egui::Event::PointerMoved(a)],
        vec![button(a, PointerButton::Middle, true, Modifiers::NONE)],
        vec![eframe::egui::Event::PointerMoved(a + (b - a) * 0.4)],
        vec![eframe::egui::Event::PointerMoved(b)],
        vec![button(b, PointerButton::Middle, false, Modifiers::NONE)],
        vec![],
    ] {
        rig.frame(events);
    }
    let p = &rig.s.a.editor.scene.animation.rig.graph_ports[0];
    assert!(p.instances[1].feeds.is_empty(), "cut: {}", rig.s.a.status);
    assert_eq!(elbows(&rig), 0, "its elbows go with it");
}

/// Sylvain's QA, 2026-12-27: the menu only gave `pos.X`, `pos.Y`, `pos.Z`,
/// so there was no vector port to open (NG-17d, NG-120).
#[test]
fn ng17d_the_menu_offers_each_transform_vector_before_its_parts() {
    let rig = Rig::compact();
    let id = rig.s.ids[0];
    let scene = &rig.s.a.editor.scene;
    let mut pick = menu(&rig, id, false);
    let names: Vec<String> = pick_rows(scene, &pick)
        .into_iter()
        .map(|r| r.name)
        .collect();
    for whole in ["pos", "rot", "scl"] {
        let at = names.iter().position(|n| n == whole).expect(whole);
        assert_eq!(names[at + 1], format!("{whole}.X"));
        assert_eq!(names.iter().filter(|n| *n == whole).count(), 1);
    }
    // A number's wire can't take the whole vector.
    pick.wire = Some(PortType::Number);
    let rows = pick_rows(scene, &pick);
    let refused = |n: &str| rows.iter().find(|r| r.name == n).unwrap().refused.is_some();
    assert!(refused("pos") && !refused("pos.X"));
    // A side holds the whole vector or its parts, not both.
    pick.wire = None;
    for (taken, grey, free) in [("pos", "pos.Y", "rot.Y"), ("pos.X", "pos", "pos.Y")] {
        pick.taken = vec![taken.into()];
        let rows = pick_rows(scene, &pick);
        let row = |n: &str| rows.iter().find(|r| r.name == n).unwrap();
        assert!(row(grey).refused.is_some(), "{grey} beside {taken}");
        assert!(row(free).refused.is_none(), "{free} beside {taken}");
    }
}

#[test]
fn ng120_a_vector_picked_in_the_menu_becomes_one_port_that_opens() {
    let mut rig = Rig::compact();
    let id = rig.s.ids[0];
    let line = pick_line(&menu(&rig, id, true), "pos");
    rig.s.a.schematic_run(vec![line]);
    let map = operandi_core::rigging::rig_node_maps::map_of(&rig.s.a.editor.scene, id).cloned();
    assert_eq!(map.expect("mapped").inputs, ["pos"]);
    let page = rig.s.a.schematic.page.unwrap();
    let view = rig.s.a.schematic_page(page);
    let key = format!("item:{id}");
    let n = view.schematic.nodes.iter().find(|n| n.key == key).unwrap();
    let open = operandi_core::rigging::composed_ports::composed(&rig.s.a.editor.scene, n);
    assert_eq!(open, ["pos"]);
}

/// Instance `n`'s corner, and item 0's place, on the page.
fn port_and_node(rig: &Rig, n: usize, node: &str) -> ([f32; 2], [f32; 2]) {
    let scene = &rig.s.a.editor.scene;
    let i = &scene.animation.rig.graph_ports[0].instances[n];
    let ws = &scene.animation.rig.workspaces[0];
    let at = ws.nodes.iter().find(|k| k.key == node).expect("saved");
    ([i.x, i.y], [at.x, at.y])
}

/// Drags box `key` by (40, 60) screen points.
fn drag_box(rig: &mut Rig, key: &str) {
    use eframe::egui::{Event, Modifiers, PointerButton, vec2};
    let p = match operandi_core::rigging::graph_ports::parse_key(key) {
        Some((_, n)) => {
            let i = &rig.s.a.editor.scene.animation.rig.graph_ports[0].instances[n];
            let t = rig.s.a.schematic.transform.expect("drawn");
            // On its name, clear of its dot.
            t.to_screen(Pos2::new(i.x + 28., i.y + 10.))
        }
        None => rig.middle_of(key),
    };
    let press = |p, down| button(p, PointerButton::Primary, down, Modifiers::NONE);
    for e in [
        Event::PointerMoved(p),
        press(p, true),
        Event::PointerMoved(p + vec2(8., 0.)),
        Event::PointerMoved(p + vec2(40., 60.)),
        press(p + vec2(40., 60.), false),
    ] {
        let (_, lines) = rig.frame(vec![e]);
        for l in lines {
            assert!(!l.contains("ngPortMove") || l.contains("instance:"), "{l}");
        }
    }
    rig.frame(vec![]);
}

#[test]
fn ng189a_an_instance_follows_the_node_it_is_wired_to() {
    // The receiving instance follows its source, the giving one the only
    // node it feeds.
    for (n, source) in [(0, true), (1, false)] {
        let mut rig = Rig::compact();
        lift_port(&mut rig);
        let node = if source { rig.item(0) } else { rig.piece_key() };
        let (port, at) = port_and_node(&rig, n, &node);
        let (other, _) = port_and_node(&rig, 1 - n, &node);
        let undo = rig.s.a.editor.history.undo.len();
        drag_box(&mut rig, &node);
        let (port2, at2) = port_and_node(&rig, n, &node);
        let d = [at2[0] - at[0], at2[1] - at[1]];
        assert!(d[0].abs() > 1. && d[1].abs() > 1., "the node moved: {d:?}");
        let e = [port2[0] - port[0], port2[1] - port[1]];
        assert!(
            (d[0] - e[0]).abs() <= 1. && (d[1] - e[1]).abs() <= 1.,
            "node {d:?}, port {e:?}"
        );
        assert_eq!(port_and_node(&rig, 1 - n, &node).0, other, "stays put");
        assert_eq!(rig.s.a.editor.history.undo.len(), undo + 1, "one undo step");
    }
}

#[test]
fn ng189a_dragging_an_instance_leaves_its_node() {
    let mut rig = Rig::compact();
    let (receiving, _) = lift_port(&mut rig);
    let node = rig.item(0);
    let (port, at) = port_and_node(&rig, 0, &node);
    drag_box(&mut rig, &receiving);
    let (port2, at2) = port_and_node(&rig, 0, &node);
    assert_ne!(port, port2, "the port moved");
    assert_eq!(at, at2, "its node didn't");
}
