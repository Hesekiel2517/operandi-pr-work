//! UIC-307: Items list rows that used to wait for the tool to drop. The
//! scene row's rename only renames the scene's file, so a live tool is no
//! reason to refuse it. (Freeze Instancer's commands are checked in core:
//! `replicator::freeze_instancer_settles_a_dragged_item_tool`.)
use super::*;

#[test]
fn double_clicking_the_scene_row_starts_its_rename_with_a_tool_on() {
    let mut a = crate::tests::box_app();
    a.activate(Tool::Move);
    assert!(a.editor.session.live.is_some(), "{}", a.status);
    let key = ItemKey::Scene(a.scenes.active_tab().id);
    let ctx = Context::default();
    let mut ev = Some(TreeEvent::DoubleClick(key));
    let _ = ctx.run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(ev) = ev.take() {
                a.item_event(ui, ev, &[]);
            }
        });
    });
    let renaming = a.items_tree.rename.as_ref().map(|(k, _)| *k);
    assert_eq!(renaming, Some(key), "the rename didn't start");
    // The tool is left alone.
    assert_eq!(
        a.editor.session.live.as_ref().map(|l| l.tool),
        Some(Tool::Move)
    );
}
