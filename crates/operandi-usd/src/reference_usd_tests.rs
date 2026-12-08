//! Reference items in the USD export (USD roadmap step 4, #228): a
//! Reference item linking a USD file is written as a reference arc, not
//! as a copy of the file's items; other linked files are written as
//! geometry.
use operandi_core::item_reference::Reference;
use operandi_core::reference_item::member_id;
use operandi_core::{Command, Editor, Mesh};

/// A scene with a Reference item linking `file` and one evaluated member
/// under it (as `Editor::evaluated(Final)` gives the exporter).
fn scene_linking(file: &str) -> (operandi_core::Scene, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let mut member = e.scene.items[0].clone();
    e.scene.items.clear();
    let id = e
        .scene
        .add_group_locator_named(Some("Chair".into()))
        .unwrap();
    e.scene.item_mut(id).unwrap().reference = Some(Box::new(Reference { file: file.into() }));
    member.id = member_id(id, 0);
    member.parent = Some(id);
    member.name = "Seat".into();
    member.mesh = Mesh::box_mesh(glam::DVec3::ZERO, glam::DVec3::ONE, 0)
        .unwrap()
        .into();
    e.scene.items.push(member);
    (e.scene, id)
}

#[test]
fn a_usd_reference_is_planned_as_an_arc_without_the_files_items() {
    let (scene, _) = scene_linking("/assets/chair.usda");
    let plan = crate::plan(&scene, &Default::default()).unwrap();
    let chair = plan.prims.iter().find(|p| p.name == "Chair").unwrap();
    assert_eq!(chair.reference.as_deref(), Some("/assets/chair.usda"));
    assert!(chair.children.is_empty(), "the file's items aren't copied");
    assert_eq!(plan.polygons, 0);
}

#[test]
fn other_linked_files_are_written_as_geometry() {
    let (scene, _) = scene_linking("/assets/chair.opscene");
    let plan = crate::plan(&scene, &Default::default()).unwrap();
    let chair = plan.prims.iter().find(|p| p.name == "Chair").unwrap();
    assert_eq!(chair.reference, None);
    assert_eq!(chair.children.len(), 1);
    assert_eq!(plan.polygons, 6);
}

#[test]
fn files_below_the_export_folder_are_referenced_relatively() {
    let dir = std::env::temp_dir().join(format!("operandi-usd-ref-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("props")).unwrap();
    let file = dir.join("props").join("chair.usda");
    assert_eq!(
        crate::relative_asset(&file, &dir).as_deref(),
        Some("./props/chair.usda")
    );
    assert_eq!(
        crate::relative_asset(std::path::Path::new("/elsewhere/a.usda"), &dir),
        None
    );
    // A folder reached through a link, its file not written yet (on a Mac
    // the temp folder is under /var, a link to /private/var).
    #[cfg(unix)]
    {
        let real = dir.join("real");
        std::fs::create_dir_all(real.join("props")).unwrap();
        let link = dir.join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert_eq!(
            crate::relative_asset(&link.join("props").join("new.usda"), &link).as_deref(),
            Some("./props/new.usda")
        );
    }
    std::fs::remove_dir_all(dir).ok();
}

/// The bridge writes the arc (Mac build with OpenUSD).
#[cfg(feature = "usd")]
#[test]
fn the_export_writes_a_reference_arc() {
    let dir = std::env::temp_dir().join(format!("operandi-usd-ref-out-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let asset = dir.join("chair.usda");
    std::fs::write(
        &asset,
        "#usda 1.0\n(\n    defaultPrim = \"Chair\"\n)\n\ndef Xform \"Chair\"\n{\n}\n",
    )
    .unwrap();
    let (scene, _) = scene_linking(&asset.to_string_lossy());
    let out = dir.join("set.usda");
    crate::export(&out, &scene, operandi_core::interchange::ExportFormat::Usda).unwrap();
    let text = std::fs::read_to_string(&out).unwrap();
    assert!(text.contains("@./chair.usda@"), "{text}");
    assert!(!text.contains("Seat"), "{text}");
    std::fs::remove_dir_all(dir).ok();
}
