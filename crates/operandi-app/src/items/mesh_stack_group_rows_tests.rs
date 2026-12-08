//! Grouping rows in the Mesh Stack list (mesh_stack_group_rows_ui.rs):
//! Ctrl / Shift picks, Group and Ungroup, and drags into and out of
//! groups.
use crate::items::mesh_stack_group_rows_ui::ListRow;
use crate::mesh_stack_ui::OpKey;
use crate::tests::draw;
use crate::tree_list::{ClickHow, DropAt, Selected, TreeEvent};
use crate::*;
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::meshop_selection::SelKind;

const SIZE: Vec2 = vec2(1440., 900.);

/// A mesh with a Polygon Bevel op holding three selection rows, Mesh
/// Stack tab in front.
fn three_rows() -> (Operandi, Context, OpRef) {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.run(Command::MeshOpCreate("poly.bevel.item".into()));
    let item = a.editor.scene.items[0].id;
    let op = a.editor.scene.items[0].mesh_stack.as_ref().unwrap().ops[0].id;
    let op = OpRef { item, op };
    let page = a
        .upper_frame
        .tabs
        .iter()
        .position(|k| *k == panel_registry::PanelKind::MeshStack)
        .unwrap();
    a.upper_frame.show_page(page);
    for id in [
        "new:Select Border",
        "new:Select by Normal",
        "new:Select Border",
    ] {
        let edit = crate::mesh_stack_selection_ui::picked_selection(id).unwrap();
        a.run(Command::MeshOpSelOp { op, edit });
    }
    let ctx = Context::default();
    theme::install(&ctx);
    for _ in 0..3 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    (a, ctx, op)
}
fn links(a: &Operandi, op: OpRef) -> Vec<u64> {
    let s = a
        .editor
        .scene
        .item(op.item)
        .unwrap()
        .mesh_stack
        .as_ref()
        .unwrap();
    s.ops[s.index_of(op.op).unwrap()]
        .selection
        .iter()
        .map(|l| l.item)
        .collect()
}
fn group_items(a: &Operandi, group: u64) -> Vec<u64> {
    match &a.editor.scene.selection_items.get(group).unwrap().kind {
        SelKind::Group { rows, .. } => rows.iter().map(|l| l.item).collect(),
        _ => panic!("a group"),
    }
}
fn click(a: &mut Operandi, key: OpKey, how: ClickHow) {
    let ev = TreeEvent::Click { key, how };
    if !a.row_pick_event(&ev) {
        // A plain click picks the row as the list does.
        if let Some(ListRow::Sel { op, list: None, n }) = ListRow::of(key) {
            a.pick_op_selection(op, n);
        }
    }
}

/// UIC-31/32: Ctrl+click picks a second row and Shift+click a range in
/// the same list; both show selected; Group puts them in a new group in
/// place; Ungroup puts them back.
#[test]
fn picked_rows_group_and_ungroup() {
    let (mut a, ctx, op) = three_rows();
    let before = links(&a, op);
    let k = |n| OpKey::Sel(op.item, op.op, n);
    click(&mut a, k(0), ClickHow::Only);
    click(&mut a, k(1), ClickHow::Toggle);
    assert_eq!(a.mesh_stack_toggled.rows_picked, [k(0), k(1)]);
    draw(&mut a, &ctx, SIZE, vec![]);
    // The range from the last clicked row.
    click(&mut a, k(2), ClickHow::Range);
    assert_eq!(a.mesh_stack_toggled.rows_picked.len(), 2);
    click(&mut a, k(0), ClickHow::Only);
    click(&mut a, k(1), ClickHow::Toggle);
    let mut rows = vec![crate::tree_list::TreeRow::new(k(0), 0, "a", 2)];
    a.mark_picked_rows(&mut rows);
    assert_eq!(rows[0].selected, Selected::Yes);
    a.group_list_rows(k(1));
    let now = links(&a, op);
    assert_eq!(now.len(), 2);
    assert_eq!(now[1], before[2]);
    assert_eq!(group_items(&a, now[0]), before[..2]);
    assert_eq!(
        a.mesh_stack_toggled.selection,
        Some((op, 0)),
        "the group is picked"
    );
    draw(&mut a, &ctx, SIZE, vec![]);
    let groups = a.group_row_keys(&[crate::tree_list::TreeRow::new(k(0), 0, "g", 2)]);
    assert_eq!(groups, [k(0)]);
    a.ungroup_list_row(k(0));
    assert_eq!(links(&a, op), before);
}

/// UIC-143: rows dropped on a group row go into it, on top; a group row's
/// row dropped on the Selection row goes back on top of the op's rows.
#[test]
fn rows_drag_into_and_out_of_a_group() {
    let (mut a, ctx, op) = three_rows();
    let before = links(&a, op);
    let k = |n| OpKey::Sel(op.item, op.op, n);
    a.group_list_rows(k(2));
    let group = links(&a, op)[2];
    draw(&mut a, &ctx, SIZE, vec![]);
    let into = TreeEvent::Drop {
        keys: vec![OpKey::Op(op.item, op.op), k(0), k(1)],
        at: DropAt::On(k(2)),
        alt: false,
    };
    assert!(a.rows_drop_event(&into));
    assert_eq!(links(&a, op), [group]);
    assert_eq!(group_items(&a, group), [before[2], before[0], before[1]]);
    // A group can't go into itself: nothing changes.
    let itself = TreeEvent::Drop {
        keys: vec![k(0)],
        at: DropAt::On(k(0)),
        alt: false,
    };
    a.rows_drop_event(&itself);
    assert_eq!(links(&a, op), [group]);
    draw(&mut a, &ctx, SIZE, vec![]);
    let out = TreeEvent::Drop {
        keys: vec![OpKey::GroupSel(op.item, op.op, group, 0)],
        at: DropAt::On(OpKey::SelSlot(op.item, op.op)),
        alt: false,
    };
    assert!(a.rows_drop_event(&out));
    assert_eq!(links(&a, op), [group, before[2]]);
    // A single row reordered in its own list is left to the list.
    let reorder = TreeEvent::Drop {
        keys: vec![k(0)],
        at: DropAt::On(k(1)),
        alt: false,
    };
    assert!(!a.rows_drop_event(&reorder));
}

/// Falloff rows: Group in place and Ungroup from the row menu.
#[test]
fn falloff_rows_group_and_ungroup() {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.run(Command::MeshOpCreate("xfrm.push.item".into()));
    let item = a.editor.scene.items[0].id;
    let op = a.editor.scene.items[0].mesh_stack.as_ref().unwrap().ops[0].id;
    let op = OpRef { item, op };
    let mut ids = Vec::new();
    for _ in 0..2 {
        let edit = crate::mesh_stack_falloff_ui::picked_edit("new:linear", op).unwrap();
        a.run(Command::MeshOpFalloff(Box::new(edit)));
        ids.push(a.editor.scene.items.last().unwrap().id);
    }
    let chain = |a: &Operandi| -> Vec<u64> {
        let s = a
            .editor
            .scene
            .item(item)
            .unwrap()
            .mesh_stack
            .as_ref()
            .unwrap();
        s.ops[0].falloffs.iter().map(|l| l.falloff).collect()
    };
    let k = |f| OpKey::Falloff(item, op.op, f);
    click(&mut a, k(ids[0]), ClickHow::Only);
    click(&mut a, k(ids[1]), ClickHow::Toggle);
    a.group_list_rows(k(ids[0]));
    let g = chain(&a)[0];
    assert_eq!(chain(&a).len(), 1);
    let rows: Vec<u64> = a
        .editor
        .scene
        .falloff_group(g)
        .unwrap()
        .iter()
        .map(|l| l.falloff)
        .collect();
    assert_eq!(rows, ids);
    assert_eq!(a.mesh_stack_falloff, Some((op, g)), "the group is picked");
    a.ungroup_list_row(k(g));
    assert_eq!(chain(&a), ids);
}

/// Presses Ctrl+G with the pointer at `at`.
fn ctrl_g_at(a: &mut Operandi, ctx: &Context, at: Pos2) {
    let press = |pressed| Event::Key {
        key: Key::G,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::CTRL,
    };
    draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(a, ctx, SIZE, vec![Event::PointerMoved(at), press(true)]);
    draw(a, ctx, SIZE, vec![press(false)]);
}

/// MSS-Q11: Ctrl+G over the Mesh Stack panel groups the picked rows in
/// place, one undo step; over the view it stays Parent to Group Locator.
/// The row menu's Group shows the key from the input map.
#[test]
fn ctrl_g_over_the_mesh_stack_groups_the_picked_rows() {
    let (mut a, ctx, op) = three_rows();
    let before = links(&a, op);
    let k = |n| OpKey::Sel(op.item, op.op, n);
    click(&mut a, k(0), ClickHow::Only);
    click(&mut a, k(1), ClickHow::Toggle);
    let (_, rects) = ctx
        .data(|d| d.get_temp::<(u64, Vec<Rect>)>(Id::new("mesh-stack-key-rects")))
        .expect("the Mesh Stack panel was drawn");
    let over = rects[0].center();
    let items = a.editor.scene.items.len();
    ctrl_g_at(&mut a, &ctx, over);
    let now = links(&a, op);
    assert_eq!(now.len(), 2, "{}", a.status);
    assert_eq!(group_items(&a, now[0]), before[..2]);
    assert_eq!(a.editor.scene.items.len(), items, "no Group Locator");
    a.execute("app.undo");
    assert_eq!(links(&a, op), before);
    let shown = crate::input_devices::menu_chord_text::chord_text("Ctrl+G");
    assert_eq!(a.group_rows_key(), Some(shown));
    // Nothing picked: a note, nothing changes.
    a.mesh_stack_toggled.rows_picked.clear();
    ctrl_g_at(&mut a, &ctx, over);
    assert_eq!(links(&a, op), before);
    // Over the view, Ctrl+G is Parent to Group Locator (N11).
    a.run(Command::Mode(Mode::Item));
    let view = a.viewport_rect.center();
    ctrl_g_at(&mut a, &ctx, view);
    assert_eq!(a.editor.scene.items.len(), items + 1, "{}", a.status);
}
