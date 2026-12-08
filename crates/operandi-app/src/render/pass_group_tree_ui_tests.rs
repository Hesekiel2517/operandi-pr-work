//! Render pass groups in the Groups panel (pass_group_tree_ui.rs, #188):
//! the Passes / Items / Channels rows, (add pass), and adding and
//! removing items from the Items menu.
use crate::Operandi;
use crate::groups_ui::{GroupKey, PassPart};
use crate::tests::{box_app, draw};
use eframe::egui::{self, Context, Pos2, Vec2, vec2};

const SIZE: Vec2 = vec2(1440., 1600.);

fn texts(out: &egui::FullOutput) -> Vec<(String, Pos2)> {
    let mut v = Vec::new();
    for s in &out.shapes {
        if let egui::Shape::Text(t) = &s.shape {
            v.push((
                t.galley.job.text.clone(),
                t.pos + t.galley.rect.center().to_vec2(),
            ));
        }
    }
    v
}

fn at(t: &[(String, Pos2)], label: &str) -> Pos2 {
    t.iter()
        .find(|(s, _)| s == label)
        .unwrap_or_else(|| panic!("no {label:?} in {t:?}"))
        .1
}

fn click(a: &mut Operandi, ctx: &Context, pos: Pos2, button: egui::PointerButton) {
    let press = |pressed| egui::Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    draw(
        a,
        ctx,
        SIZE,
        vec![egui::Event::PointerMoved(pos), press(true), press(false)],
    );
}

fn row(a: &Operandi, key: GroupKey) -> Pos2 {
    a.groups_tree
        .rects
        .iter()
        .find(|(k, _)| *k == key)
        .unwrap_or_else(|| panic!("no row {key:?}"))
        .1
        .center()
}

#[test]
fn pass_groups_list_passes_items_and_channels_and_take_items_in_and_out() {
    let mut a = box_app();
    let id = a.editor.scene.active().unwrap().id;
    let name = a.editor.scene.item(id).unwrap().name.clone();
    a.execute(&format!(
        "operandi.passGroup.create name:Looks channels:{id}:pos.X items:{id}"
    ));
    let gid = a.editor.scene.current_pass_group().unwrap().id;
    let ctx = Context::default();
    a.upper_frame.show_page(crate::groups_ui::GROUPS_PAGE);
    draw(&mut a, &ctx, SIZE, vec![]);
    // The group starts open; open Passes, Items and Channels.
    for part in [PassPart::Passes, PassPart::Items, PassPart::Channels] {
        Operandi::pass_group_disclosure(&ctx, GroupKey::PassPart(gid, part));
    }
    draw(&mut a, &ctx, SIZE, vec![]);
    let t = texts(&draw(&mut a, &ctx, SIZE, vec![]));
    for label in [
        "New Pass Group",
        "Looks",
        "Passes",
        "(add pass)",
        "Items",
        name.as_str(),
        "Channels",
        &format!("pos.X  {name}"),
    ] {
        at(&t, label);
    }
    // (add pass) makes a pass and activates it: one undo step.
    let steps = a.editor.history.undo.len();
    let add = row(&a, GroupKey::AddPass(gid));
    click(&mut a, &ctx, add, egui::PointerButton::Primary);
    let g = a.editor.scene.pass_group(gid).unwrap();
    assert_eq!(g.passes.len(), 1);
    assert_eq!(g.active, Some(g.passes[0].id));
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    // Items' menu takes the selected item out again.
    draw(&mut a, &ctx, SIZE, vec![]);
    let items = row(&a, GroupKey::PassPart(gid, PassPart::Items));
    click(&mut a, &ctx, items, egui::PointerButton::Secondary);
    let t = texts(&draw(&mut a, &ctx, SIZE, vec![]));
    let remove = at(&t, "Remove Selected Items (1)");
    click(&mut a, &ctx, remove, egui::PointerButton::Primary);
    let g = a.editor.scene.pass_group(gid).unwrap();
    assert!(g.items.is_empty());
    assert_eq!(g.channels.len(), 1, "its channels stay");
    // ... and adds it back.
    draw(&mut a, &ctx, SIZE, vec![]);
    let items = row(&a, GroupKey::PassPart(gid, PassPart::Items));
    click(&mut a, &ctx, items, egui::PointerButton::Secondary);
    let t = texts(&draw(&mut a, &ctx, SIZE, vec![]));
    let add = at(&t, "Add Selected Items (1)");
    click(&mut a, &ctx, add, egui::PointerButton::Primary);
    assert_eq!(a.editor.scene.pass_group(gid).unwrap().items, [id]);
}

#[test]
fn new_pass_group_takes_the_selected_items_in_one_step() {
    let mut a = box_app();
    let id = a.editor.scene.active().unwrap().id;
    let steps = a.editor.history.undo.len();
    a.new_pass_group_from_selection();
    let g = a.editor.scene.current_pass_group().unwrap();
    assert_eq!(g.name, "Render Pass");
    assert_eq!(g.items, [id]);
    assert_eq!(a.editor.history.undo.len(), steps + 1);
}

/// Lets go of whatever is being dragged over `pos`.
fn release(a: &mut Operandi, ctx: &Context, pos: Pos2) {
    draw(
        a,
        ctx,
        SIZE,
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
}

#[test]
fn dropping_items_and_channels_on_a_pass_group_adds_them() {
    let mut a = box_app();
    let id = a.editor.scene.active().unwrap().id;
    a.execute("operandi.passGroup.create name:Looks");
    let gid = a.editor.scene.current_pass_group().unwrap().id;
    let ctx = Context::default();
    a.upper_frame.show_page(crate::groups_ui::GROUPS_PAGE);
    draw(&mut a, &ctx, SIZE, vec![]);
    draw(&mut a, &ctx, SIZE, vec![]);
    // Items from the Items list, let go over the group's Items row.
    let items = row(&a, GroupKey::PassPart(gid, PassPart::Items));
    egui::DragAndDrop::set_payload(&ctx, crate::pass_group_tree_ui::ItemsDrag(vec![id]));
    release(&mut a, &ctx, items);
    assert_eq!(a.editor.scene.pass_group(gid).unwrap().items, [id]);
    assert!(!egui::DragAndDrop::has_any_payload(&ctx));
    // A channel label, let go over the group's Channels row.
    draw(&mut a, &ctx, SIZE, vec![]);
    let channels = row(&a, GroupKey::PassPart(gid, PassPart::Channels));
    egui::DragAndDrop::set_payload(
        &ctx,
        crate::form::rows::ChannelDrag {
            channels: vec![format!("{id}:pos.Y")],
            selected: false,
        },
    );
    assert!(egui::DragAndDrop::has_payload_of_type::<
        crate::form::rows::ChannelDrag,
    >(&ctx));
    assert_eq!(a.pass_group_row_at(channels), Some(gid));
    release(&mut a, &ctx, channels);
    let texts: Vec<String> = a
        .editor
        .scene
        .pass_group(gid)
        .unwrap()
        .channels
        .iter()
        .map(|c| c.text())
        .collect();
    assert_eq!(texts, [format!("{id}:pos.Y")], "{}", a.status);
    // Let go anywhere else: nothing joins.
    egui::DragAndDrop::set_payload(&ctx, crate::pass_group_tree_ui::ItemsDrag(vec![id]));
    release(&mut a, &ctx, Pos2::new(5., 5.));
    assert_eq!(a.editor.scene.pass_group(gid).unwrap().items, [id]);
}
