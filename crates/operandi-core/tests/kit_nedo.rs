//! The NeDO cloth kit (kits/nedo): its manifest passes the same checks
//! an install does, and names what its Python part defines.
use operandi_core::kit_manifest::KitManifest;

const MANIFEST: &str = include_str!("../../../kits/nedo/kit.toml");
const PYTHON: &str = include_str!("../../../kits/nedo/python/nedo/__init__.py");

#[test]
fn the_nedo_kit_manifest_is_valid() {
    let m = KitManifest::parse(MANIFEST).expect("kits/nedo/kit.toml");
    assert_eq!(m.kit.id, "nedo");
    assert_eq!(m.kit.api_version, 2);
    assert!(m.python.is_some());
    assert_eq!(m.meshops.len(), 1);
    assert_eq!(m.panels.len(), 1);
}

#[test]
fn every_nedo_command_and_step_has_its_python_function() {
    let m = KitManifest::parse(MANIFEST).unwrap();
    let python = m.python.as_ref().unwrap();
    for c in &python.commands {
        let def = format!("\ndef {}(", c.name);
        assert!(PYTHON.contains(&def), "no {def} in __init__.py");
    }
    for op in &m.meshops {
        let f = op.function.as_deref().unwrap_or(&op.name);
        assert!(PYTHON.contains(&format!("\ndef {f}(")), "no def {f} in __init__.py");
    }
}
