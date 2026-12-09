//! #162: mesh operations show in the Items list under their mesh, with a
//! gear on the mesh row; a click picks the op and shows its values; the
//! eye turns it on and off; Delete removes the op, not the mesh.
use super::*;
use crate::tree_list::Badge;
use operandi_core::mesh_stack_editor::OpRow;

/// A mesh with a Cube op and a Rich Text op.
fn stacked() -> (Operandi, u64, u64, u64) {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.run(Command::MeshOpCreate("prim.cube.item".into()));
    a.run(Command::MeshOpCreate(
        operandi_core::typeop_op::RICH_TEXT_ID.into(),
    ));
    let item = a.editor.scene.items[0].id;
    let ops: Vec<u64> = a.editor.scene.items[0]
        .mesh_stack
        .as_ref()
        .unwrap()
        .ops
        .iter()
        .map(|o| o.id)
        .collect();
    (a, item, ops[0], ops[1])
}

fn event(a: &mut Operandi, ev: TreeEvent<ItemKey>) {
    let ctx = Context::default();
    let mut ev = Some(ev);
    let _ = ctx.run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(ev) = ev.take() {
                a.item_event(ui, ev, &[]);
            }
        });
    });
}

#[test]
fn ops_show_under_their_mesh_top_first_with_a_gear_on_the_mesh() {
    let (a, item, cube, text) = stacked();
    let s = a.scenes.active_tab().id;
    let rows = a.item_rows();
    let at = rows
        .iter()
        .position(|r| r.key == ItemKey::Item(s, item))
        .unwrap();
    assert!(rows[at].badges.contains(&Badge::MeshStack));
    assert_eq!(rows[at].disclosure, Some(true));
    assert_eq!(rows[at + 1].key, ItemKey::MeshOp(s, item, text));
    assert_eq!(rows[at + 2].key, ItemKey::MeshOp(s, item, cube));
    assert_eq!(rows[at + 1].depth, rows[at].depth + 1);
    assert_eq!(rows[at + 1].name, "Rich Text");
    // Folded, the ops hide with the rest of the item's children.
    let mut a = a;
    a.item_disclosure(ItemKey::Item(s, item), false);
    assert!(
        !a.item_rows()
            .iter()
            .any(|r| matches!(r.key, ItemKey::MeshOp(..)))
    );
}

#[test]
fn a_click_picks_the_op_and_its_eye_and_delete_act_on_the_op() {
    let (mut a, item, cube, text) = stacked();
    a.run(Command::NewMesh);
    let other = a.editor.scene.items.last().unwrap().id;
    assert_eq!(a.editor.scene.selection.item, Some(other));
    let s = a.scenes.active_tab().id;
    let key = ItemKey::MeshOp(s, item, text);
    event(
        &mut a,
        TreeEvent::Click {
            key,
            how: ClickHow::Only,
        },
    );
    assert_eq!(a.editor.scene.selection.item, Some(item));
    assert_eq!(
        a.editor.meshop_row,
        Some(OpRow {
            item,
            op: Some(text)
        })
    );
    assert!(a.mesh_op_tab(), "its values show in Properties");
    let row = a.item_rows().into_iter().find(|r| r.key == key).unwrap();
    assert_eq!(row.selected, Selected::Primary);
    // The eye: one undo step.
    event(
        &mut a,
        TreeEvent::Toggle {
            key,
            column: EYE,
            solo: false,
        },
    );
    let enabled = |a: &Operandi, op: u64| {
        a.editor.scene.items[0]
            .mesh_stack
            .as_ref()
            .unwrap()
            .ops
            .iter()
            .find(|o| o.id == op)
            .map(|o| o.enabled)
    };
    assert_eq!(enabled(&a, text), Some(false));
    a.run(Command::Undo);
    assert_eq!(enabled(&a, text), Some(true));
    // Delete takes the op, keeps the mesh, and undoes.
    let items = a.editor.scene.items.len();
    a.request_delete();
    assert_eq!(a.editor.scene.items.len(), items);
    assert_eq!(enabled(&a, text), None);
    assert_eq!(enabled(&a, cube), Some(true));
    a.run(Command::Undo);
    assert_eq!(enabled(&a, text), Some(true));
    // An item row click goes back to item behaviour.
    event(
        &mut a,
        TreeEvent::Click {
            key: ItemKey::Item(s, item),
            how: ClickHow::Only,
        },
    );
    assert_eq!(a.rig_row, None);
}

#[test]
fn clicking_the_host_item_leaves_operation_properties() {
    use operandi_core::mesh_stack_editor::{OpRef, SelOpEdit};
    use operandi_core::meshop_selection::{SelKind, SelOp};

    let (mut a, item, _, _) = stacked();
    a.run(Command::MeshOpCreate("poly.bevel.item".into()));
    let op = a.editor.meshop_row.unwrap().op.unwrap();
    let r = OpRef { item, op };
    a.run(Command::MeshOpSelOp {
        op: r,
        edit: SelOpEdit::Add(SelOp::new(SelKind::Border {})),
    });
    let s = a.scenes.active_tab().id;
    for with_op in [false, true] {
        a.editor.meshop_select_row(Some((r, 0)), with_op).unwrap();
        let undo = a.editor.history.undo.len();
        event(
            &mut a,
            TreeEvent::Click {
                key: ItemKey::Item(s, item),
                how: ClickHow::Only,
            },
        );
        assert_eq!(a.editor.scene.selection.item, Some(item));
        assert!(a.editor.meshop_row.is_none());
        assert!(a.editor.picked_sel_row().is_none());
        assert!(!a.mesh_op_tab());
        assert_eq!(a.editor.history.undo.len(), undo);
    }
    a.editor.meshop_select_row(Some((r, 0)), false).unwrap();
    a.run(Command::SelectItem(None));
    assert!(a.editor.picked_sel_row().is_none());
    a.run(Command::SelectItem(Some(item)));
    assert!(!a.mesh_op_tab());
}
