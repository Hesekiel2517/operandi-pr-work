//! An imported item's USD origin (docs/USD_DIRECTION.md, step 3; #227):
//! it survives save and reopen, undo and redo, and moving to another
//! scene; copies, merges and deleted items don't keep it; a scene with
//! origins saves as native version 83 and older builds' files can't claim
//! one. Import filling it in is tested in operandi-usd
//! (`import_origin_tests.rs`).
use operandi_core::usd_origin::{UsdArc, UsdOrigin};
use operandi_core::*;

fn chair() -> UsdOrigin {
    UsdOrigin {
        file: "/shots/set.usda".into(),
        prim: "/World/Chair_01".into(),
        arcs: vec![UsdArc::Reference {
            asset: "./chair.usda".into(),
            prim: "/Chair".into(),
        }],
        selections: Default::default(),
        payload: false,
        unloaded: None,
    }
}

/// An editor with one mesh item that came from USD, and one made here.
fn editor() -> (Editor, u64, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.dispatch(Command::NewMesh).unwrap();
    let (imported, native) = (e.scene.items[0].id, e.scene.items[1].id);
    e.scene.items[0].usd_origin = Some(Box::new(chair()));
    e.scene.select_item(Some(imported));
    (e, imported, native)
}

fn origin(e: &Editor, id: u64) -> Option<UsdOrigin> {
    e.scene
        .item(id)
        .and_then(|i| i.usd_origin.as_deref().cloned())
}

fn version(bytes: &[u8]) -> u64 {
    let doc: serde_json::Value = serde_json::from_slice(bytes).unwrap();
    doc["version"].as_u64().unwrap()
}

#[test]
fn it_saves_and_reopens_exactly_as_version_83() {
    let (e, imported, native) = editor();
    let bytes = persistence::encode(&e.scene).unwrap();
    assert_eq!(version(&bytes), 83);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.item(imported).unwrap().usd_origin.as_deref(),
        Some(&chair())
    );
    assert_eq!(back.item(native).unwrap().usd_origin, None);

    // No origin, no new number: the file still opens in older builds.
    let mut plain = e.scene.clone();
    plain.items[0].usd_origin = None;
    assert!(version(&persistence::encode(&plain).unwrap()) < 83);

    // A file that says it is older can't hold one.
    let mut doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    doc["version"] = 82.into();
    let err = persistence::decode(&serde_json::to_vec(&doc).unwrap()).unwrap_err();
    assert!(err.contains("83"), "{err}");
}

#[test]
fn duplicate_gives_the_copy_none_and_undo_redo_keep_the_original() {
    let (mut e, imported, _) = editor();
    e.dispatch(Command::DuplicateItem).unwrap();
    let copy = e.scene.selection.item.unwrap();
    assert_ne!(copy, imported);
    assert_eq!(origin(&e, copy), None, "a copy is a new item, not the prim");
    assert_eq!(origin(&e, imported), Some(chair()));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(origin(&e, imported), Some(chair()));
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(origin(&e, imported), Some(chair()));
    assert_eq!(origin(&e, copy), None);
}

#[test]
fn delete_takes_it_and_undo_brings_it_back() {
    let (mut e, imported, _) = editor();
    e.dispatch(Command::DeleteItem).unwrap();
    assert!(e.scene.item(imported).is_none());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(origin(&e, imported), Some(chair()));
}

#[test]
fn a_merged_mesh_has_none() {
    let (mut e, imported, native) = editor();
    e.scene.select_item(Some(imported));
    e.scene.selection.also = vec![native].into();
    e.dispatch(Command::MergeItems).unwrap();
    assert_eq!(e.scene.items.len(), 1);
    assert_eq!(e.scene.items[0].usd_origin, None);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(origin(&e, imported), Some(chair()));
}

#[test]
fn moving_to_another_scene_keeps_it_and_a_second_copy_drops_it() {
    let (e, imported, _) = editor();
    let branch = e.scene.branch(imported).unwrap();
    let mut other = Editor::default();
    let insert = |dst: &mut Editor| {
        dst.dispatch(Command::InsertItems {
            items: branch.clone(),
            parent: None,
            images: vec![],
        })
        .unwrap();
        dst.scene.selection.item.unwrap()
    };
    let first = insert(&mut other);
    assert_eq!(origin(&other, first), Some(chair()), "still that prim");
    // Pasting it again next to the first: only one item stands for a prim.
    let second = insert(&mut other);
    assert_eq!(origin(&other, second), None);
    assert_eq!(origin(&other, first), Some(chair()));
}

#[test]
fn file_import_keeps_it_once() {
    // File > Import adds a file's items as an assembly preset.
    let (e, imported, _) = editor();
    let file = Scene {
        items: e.scene.branch(imported).unwrap().into(),
        ..Default::default()
    };
    let preset = || {
        Box::new(preset::Preset {
            header: preset::PresetHeader {
                kind: preset::PresetKind::Assembly,
                thumbnail: None,
                source: None,
            },
            scene: file.clone(),
        })
    };
    let mut other = Editor::default();
    other
        .dispatch(Command::LoadPreset {
            preset: preset(),
            group: None,
        })
        .unwrap();
    let first = other.scene.selection.item.unwrap();
    assert_eq!(origin(&other, first), Some(chair()));
    other
        .dispatch(Command::LoadPreset {
            preset: preset(),
            group: None,
        })
        .unwrap();
    let second = other.scene.selection.item.unwrap();
    assert_ne!(first, second);
    assert_eq!(origin(&other, second), None);
}
