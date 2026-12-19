//! Node graph plan 4.7 (#1762): the Schematic panel's tabs (NG-450,
//! NG-451).
use super::schematic_instances::Domain;
use super::schematic_tabs::{Tab, Tabs};
use crate::tests::box_app;
use operandi_core::Command;
use operandi_core::schematic_pages::PageId;

const CUBE: &str = "prim.cube.item";

/// The app with `n` meshes, each with a one-step stack; their ids.
fn meshes(n: usize) -> (crate::Operandi, Vec<u64>) {
    let mut app = box_app();
    let mut ids = Vec::new();
    for _ in 0..n {
        app.editor.scene.new_mesh().unwrap();
        let id = app.editor.scene.items.last().unwrap().id;
        app.editor.scene.selection.item = Some(id);
        app.editor
            .dispatch(Command::MeshOpCreate(CUBE.into()))
            .unwrap();
        ids.push(id);
    }
    app.editor.scene.selection.item = None;
    (app, ids)
}

fn tabs(app: &mut crate::Operandi) -> Tabs {
    app.schematics.current_mut().tabs.clone()
}

fn domain(app: &mut crate::Operandi) -> Domain {
    app.schematics.current_mut().domain
}

#[test]
fn ng450_opening_levels_adds_tabs_and_coming_back_reuses_them() {
    let (mut app, ids) = meshes(2);
    app.schematics.current_mut().follow = false;
    app.schematic_tabs_frame();
    assert!(matches!(tabs(&mut app).list[..], [Tab::Rig(_)]));
    for id in &ids {
        app.execute(&format!("operandi.graph.openLevel level:stack:{id}"));
        app.schematic_tabs_frame();
    }
    let t = tabs(&mut app);
    assert_eq!(t.list[1..], [Tab::Stack(ids[0]), Tab::Stack(ids[1])]);
    assert_eq!(t.active, 2);
    // Back to the first stack: its tab, no new one.
    app.execute(&format!("operandi.graph.openLevel level:stack:{}", ids[0]));
    app.schematic_tabs_frame();
    assert_eq!((tabs(&mut app).list.len(), tabs(&mut app).active), (3, 1));
}

#[test]
fn ng450_clicking_a_tab_shows_it_and_closing_shows_the_one_before() {
    let (mut app, ids) = meshes(1);
    app.schematics.current_mut().follow = false;
    app.schematic_tabs_frame();
    app.execute(&format!("operandi.graph.openLevel level:stack:{}", ids[0]));
    app.schematic_tabs_frame();
    let rig = tabs(&mut app).list[0].clone();
    app.schematic_show_tab(&rig);
    app.schematic_tabs_frame();
    assert_eq!(domain(&mut app), Domain::Rig);
    assert_eq!(tabs(&mut app).active, 0);
    // Closing the stack tab while it's shown goes back to the rig.
    app.schematic_show_tab(&Tab::Stack(ids[0]));
    app.schematic_tabs_frame();
    let next = app.schematics.current_mut().tabs.close(1);
    assert_eq!(next, Some(rig));
    // A rig page tab stays.
    assert_eq!(app.schematics.current_mut().tabs.close(0), None);
    assert_eq!(tabs(&mut app).list.len(), 1);
}

#[test]
fn ng451_the_following_tab_shows_the_selected_meshs_stack() {
    let (mut app, ids) = meshes(2);
    app.schematics.current_mut().follow = true;
    app.schematic_tabs_frame();
    assert!(
        !tabs(&mut app).list.contains(&Tab::Follow),
        "nothing to follow yet"
    );
    app.editor.scene.selection.item = Some(ids[0]);
    app.schematic_tabs_frame();
    let t = tabs(&mut app);
    assert_eq!(t.active_tab(), Some(&Tab::Follow));
    assert_eq!(t.followed, Some(ids[0]));
    assert_eq!(app.schematic.stack.item, Some(ids[0]));
    // Back on the rig tab, the same selection doesn't pull it again.
    let rig = t.list[0].clone();
    app.schematic_show_tab(&rig);
    app.schematic_tabs_frame();
    assert_eq!(domain(&mut app), Domain::Rig);
    // Another mesh with a stack: the following tab comes to the front.
    app.editor.scene.selection.item = Some(ids[1]);
    app.schematic_tabs_frame();
    assert_eq!(app.schematic.stack.item, Some(ids[1]));
    assert_eq!(
        tabs(&mut app)
            .list
            .iter()
            .filter(|t| **t == Tab::Follow)
            .count(),
        1
    );
    // ⇱ keeps it in its own tab.
    app.schematics.current_mut().tabs.keep();
    assert!(tabs(&mut app).list.contains(&Tab::Stack(ids[1])));
    // Follow off: no following tab.
    app.schematics.current_mut().follow = false;
    app.schematic_tabs_frame();
    assert!(!tabs(&mut app).list.contains(&Tab::Follow));
    assert!(tabs(&mut app).list.contains(&Tab::Stack(ids[1])));
}

#[test]
fn ng450_a_stack_thats_gone_loses_its_tab() {
    let (mut app, ids) = meshes(1);
    app.schematics.current_mut().follow = false;
    app.execute(&format!("operandi.graph.openLevel level:stack:{}", ids[0]));
    app.schematic_tabs_frame();
    app.execute(&format!("item.delete item:{}", ids[0]));
    assert!(app.editor.scene.item(ids[0]).is_none(), "{}", app.status);
    app.schematic_tabs_frame();
    let t = tabs(&mut app);
    assert!(
        !t.list.contains(&Tab::Stack(ids[0])),
        "{t:?} {:?} {:?}",
        domain(&mut app),
        app.schematic.stack.item
    );
    assert!(matches!(tabs(&mut app).list[..], [Tab::Rig(PageId::All)]));
}
