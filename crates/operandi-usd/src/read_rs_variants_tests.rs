//! Live variants (step 6, #230) on fixtures/usd/variants: the picker's
//! sets, a switch through `Command::UsdVariant` (one undo step, saved as
//! native v85), and the override layer keeping the selection.
use crate::read_rs_variants::{import_with_selections, variant_sets};
use operandi_core::preset::usd_variant_switch::VariantSwitch;
use operandi_core::usd_origin::VariantSelections;
use operandi_core::{Command, Editor, Scene};
use std::path::{Path, PathBuf};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/usd/variants/variants.usda")
        .canonicalize()
        .unwrap()
}

fn tallest(scene: &Scene) -> f64 {
    scene
        .items
        .iter()
        .flat_map(|i| i.mesh.vertices.iter().map(|v| v.y))
        .fold(f64::MIN, f64::max)
}

fn select(prim: &str, set: &str, choice: &str) -> VariantSelections {
    let mut s = VariantSelections::new();
    s.entry(prim.into())
        .or_default()
        .insert(set.into(), choice.into());
    s
}

#[test]
fn the_picker_lists_the_sets_of_a_prim_and_its_ancestors() {
    let sets = variant_sets(&fixture(), "/Shelf/Box").unwrap();
    assert_eq!(sets.len(), 1, "{sets:?}");
    assert_eq!(sets[0].prim, "/Shelf");
    assert_eq!(sets[0].set, "size");
    assert_eq!(sets[0].choices, ["short", "tall"]);
    assert_eq!(sets[0].selection, "tall");
}

#[test]
fn another_selection_composes_the_other_variant() {
    let file = fixture();
    let short = import_with_selections(
        &file,
        &select("/Shelf", "size", "short"),
        &Default::default(),
    )
    .unwrap()
    .scene;
    assert!((tallest(&short) - 1.0).abs() < 1e-6, "{}", tallest(&short));
    let origin = short
        .items
        .iter()
        .find_map(|i| i.usd_origin.as_deref())
        .unwrap();
    assert_eq!(
        Path::new(&origin.file),
        file,
        "origins name the file itself"
    );
}

#[test]
fn a_switch_is_one_undo_step_and_saves() {
    let file = fixture();
    let imported = crate::import(&file, &Default::default()).unwrap().scene;
    let mut e = Editor::default();
    e.scene = imported;
    e.next_item_id = e.scene.next_id;
    let crate_item = e.scene.items.iter().find(|i| i.name == "Crate").unwrap().id;
    assert!((tallest(&e.scene) - 3.0).abs() < 1e-6);
    let selections = select("/Shelf", "size", "short");
    let switched = import_with_selections(&file, &selections, &Default::default())
        .unwrap()
        .scene;
    let undo = e.history.undo.len();
    e.dispatch(Command::UsdVariant(Box::new(VariantSwitch {
        file: file.to_string_lossy().into_owned(),
        prims: vec!["/Shelf".into()],
        selections: selections.clone(),
        imported: switched,
        label: "Switch Variant".into(),
        bounds: Default::default(),
    })))
    .unwrap();
    assert_eq!(e.history.undo.len(), undo + 1);
    assert!(
        (tallest(&e.scene) - 1.0).abs() < 1e-6,
        "{}",
        tallest(&e.scene)
    );
    assert_eq!(e.scene.items.iter().filter(|i| i.name == "Box").count(), 1);
    assert!(
        e.scene
            .items
            .iter()
            .filter_map(|i| i.usd_origin.as_deref())
            .all(|o| o.selections == selections),
        "every item from the file holds the selection"
    );
    let bytes = operandi_core::persistence::encode(&e.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"].as_u64(), Some(85));
    let back = operandi_core::persistence::decode(&bytes).unwrap();
    assert!((tallest(&back) - 1.0).abs() < 1e-6);

    e.dispatch(Command::Undo).unwrap();
    assert!((tallest(&e.scene) - 3.0).abs() < 1e-6);
    assert!(e.scene.item(crate_item).is_some());
    e.dispatch(Command::Redo).unwrap();
    assert!((tallest(&e.scene) - 1.0).abs() < 1e-6);

    // The override layer selects it too, and shows nothing else changed.
    let dir = std::env::temp_dir().join(format!("operandi-variants-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (text, report) = crate::override_layer::override_layer(
        &dir.join("edits.usda"),
        &e.scene,
        &Default::default(),
    )
    .unwrap();
    assert!(text.contains("string size = \"short\""), "{text}");
    assert_eq!(report, Default::default(), "{text}");
    std::fs::remove_dir_all(dir).ok();
}
