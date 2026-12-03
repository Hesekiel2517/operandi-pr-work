//! #447: the Items list's Rename… on a multi-selection renames every
//! selected item when the inline edit is committed; a rename started any
//! other way still renames just its row.
use super::*;

fn three() -> (Operandi, [u64; 3]) {
    let mut a = Operandi::empty();
    for _ in 0..3 {
        a.run(Command::NewMesh);
    }
    let ids: Vec<u64> = a.editor.scene.items.iter().map(|i| i.id).collect();
    (a, [ids[0], ids[1], ids[2]])
}

fn rename(a: &mut Operandi, id: u64, name: &str) {
    let key = ItemKey::Item(a.scenes.active_tab().id, id);
    let ctx = Context::default();
    let mut ev = Some(TreeEvent::Rename {
        key,
        name: name.into(),
    });
    let _ = ctx.run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(ev) = ev.take() {
                a.item_event(ui, ev, &[]);
            }
        });
    });
}

fn names(a: &Operandi) -> Vec<String> {
    a.editor
        .scene
        .items
        .iter()
        .map(|i| i.name.clone())
        .collect()
}

#[test]
fn menu_rename_on_a_multi_selection_renames_them_all() {
    let (mut a, [x, y, z]) = three();
    a.run(Command::SelectItems(vec![x, y]));
    // What the row menu's Rename… leaves for the inline edit.
    a.item_list.rename_many = a.rename_order(a.menu_targets(y), y);
    rename(&mut a, y, "Bolt");
    let n = names(&a);
    // The edited row takes the typed name, the others numbered ones.
    assert_eq!(&n[..2], ["Bolt (2)", "Bolt"], "{}", a.status);
    assert_ne!(n[2], "Bolt");
    assert!(
        a.item_list.rename_many.is_empty(),
        "the targets are used up"
    );
    assert_eq!(a.editor.scene.selected_items().len(), 2, "selection kept");
    // A later plain rename takes just its row.
    rename(&mut a, z, "Nut");
    assert_eq!(names(&a)[..2], ["Bolt (2)", "Bolt"]);
    assert_eq!(names(&a)[2], "Nut");
}
