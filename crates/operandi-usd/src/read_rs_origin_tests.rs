//! Import fills in each item's USD origin (step 3, #227) for prims brought
//! in by a sublayer, a reference, a payload and a variant selection
//! (fixtures/usd/origins). The scene is otherwise the one import made
//! before: this step only adds information.
use crate::read_rs;
use operandi_core::usd_origin::{UsdArc, UsdOrigin};
use std::path::Path;

fn import() -> (operandi_core::Scene, String) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/usd/origins/set.usda");
    let stage = read_rs::read(&path).unwrap();
    let scene = crate::import::build(&stage, &path, &Default::default(), &crate::FileAssets)
        .unwrap()
        .scene;
    let file = path.canonicalize().unwrap().to_string_lossy().into_owned();
    (scene, file)
}

fn origin(scene: &operandi_core::Scene, name: &str) -> UsdOrigin {
    let item = scene.items.iter().find(|i| i.name == name).unwrap();
    item.usd_origin
        .as_deref()
        .cloned()
        .unwrap_or_else(|| panic!("{name} has no origin"))
}

#[test]
fn each_arc_is_recorded_outermost_first() {
    let (scene, file) = import();
    let at = |prim: &str, arcs: Vec<UsdArc>| UsdOrigin {
        file: file.clone(),
        prim: prim.into(),
        arcs,
        selections: Default::default(),
        payload: false,
        unloaded: None,
    };
    assert_eq!(origin(&scene, "Floor"), at("/World/Floor", vec![]));
    assert_eq!(
        origin(&scene, "Rug"),
        at(
            "/World/Rug",
            vec![UsdArc::Sublayer {
                layer: "./layout.usda".into()
            }]
        )
    );
    assert_eq!(
        origin(&scene, "Chair_01"),
        at(
            "/World/Chair_01",
            vec![UsdArc::Reference {
                asset: "./chair.usda".into(),
                prim: "/Chair".into()
            }]
        )
    );
    // Lamp's prim holds the payload, so its origin says so (step 6b).
    assert_eq!(
        origin(&scene, "Lamp"),
        UsdOrigin {
            payload: true,
            ..at(
                "/World/Lamp",
                vec![UsdArc::Payload {
                    asset: "./lamp.usda".into(),
                    prim: "/Lamp".into()
                }]
            )
        }
    );
    // The variant set sits on Table, which the opened file defines; what the
    // selection brings in is below it.
    assert_eq!(origin(&scene, "Table"), at("/World/Table", vec![]));
    assert_eq!(
        origin(&scene, "Top"),
        at(
            "/World/Table/Top",
            vec![UsdArc::Variant {
                set: "size".into(),
                selection: "round".into()
            }]
        )
    );
    assert_eq!(
        origin(&scene, "Chair_01").describe(),
        "From USD: set.usda, /World/Chair_01 (reference to chair.usda)"
    );
}

#[test]
fn every_item_stands_for_a_different_prim() {
    let (scene, _) = import();
    let mut prims: Vec<&str> = scene
        .items
        .iter()
        .filter_map(|i| i.usd_origin.as_deref())
        .map(|o| o.prim.as_str())
        .collect();
    let n = prims.len();
    prims.sort();
    prims.dedup();
    assert_eq!(prims.len(), n);
}
