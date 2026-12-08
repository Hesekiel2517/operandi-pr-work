//! Hydra plug-ins from other kits (`[hydra]`, `kit_hydra`): the manifest
//! table, the helper's environment as kits turn on and off, and finding
//! a library folder (the Arnold kit and Autodesk's Arnold).
use operandi_core::kit_folder::{self, KitState};
use operandi_core::kit_manifest::KitManifest;
use operandi_core::kits::kit_hydra::{self, LIBRARIES_ENV, PLUGIN_PATHS_ENV};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("operandi-kit-hydra-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The library file name this system's Arnold uses.
fn libai() -> &'static str {
    match std::env::consts::OS {
        "macos" => "bin/libai.dylib",
        "windows" => "bin/ai.dll",
        _ => "bin/libai.so",
    }
}

fn manifest(hydra: &str) -> String {
    format!(
        r#"
[kit]
id = "arnold"
name = "Arnold"
version = "0.1.0"
api_version = 3
licence = "Apache-2.0"

{hydra}
"#
    )
}

/// An Arnold-like kit's `[hydra]` with a library searched in `search`.
fn arnold_hydra(search: &str) -> String {
    format!(
        r#"[hydra]
plugins = "usd-plugins"

[[hydra.library]]
name = "Arnold"
pref = "arnold_folder"
file = {{ macos = "bin/libai.dylib", linux = "bin/libai.so", windows = "bin/ai.dll" }}
search = {{ macos = ["{search}"], linux = ["{search}"], windows = ["{search}"] }}
version_marker = "core-"
built_for = "7.5"
"#
    )
}

/// A fake Arnold install: the library file holds its version.
fn fake_arnold(dir: &Path, version: &str) {
    let lib = dir.join(libai());
    std::fs::create_dir_all(lib.parent().unwrap()).unwrap();
    std::fs::write(&lib, format!("\0junk\0core-{version}-abcdef\0")).unwrap();
}

/// A kits folder with the Arnold-like kit (its plug-in folder made).
fn kits_with_arnold(root: &Path, search: &str) -> PathBuf {
    let kits = root.join("kits");
    let kit = kits.join("arnold");
    std::fs::create_dir_all(kit.join("usd-plugins")).unwrap();
    std::fs::write(kit.join("usd-plugins/plugInfo.json"), "{}").unwrap();
    std::fs::write(kit.join("kit.toml"), manifest(&arnold_hydra(search))).unwrap();
    kits
}

fn on(kits: &Path) -> KitState {
    let mut state = KitState::default();
    for k in kit_folder::discover(kits) {
        state.set_on(&k, true);
    }
    state
}

fn env_of(env: &[(String, String)], key: &str) -> Vec<PathBuf> {
    env.iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| std::env::split_paths(v).collect())
        .unwrap_or_default()
}

#[test]
fn the_hydra_table_reads_and_checks() {
    let m = KitManifest::parse(&manifest(&arnold_hydra("~/Arnold-*"))).unwrap();
    let hydra = m.hydra.expect("[hydra]");
    assert_eq!(hydra.plugins, "usd-plugins");
    assert_eq!(hydra.libraries[0].pref, "arnold_folder");
    assert_eq!(hydra.libraries[0].file_here(), Some(libai()));
    for (bad, why) in [
        ("[hydra]\nplugins = \"../out\"", "inside the kit"),
        ("[hydra]\nplugins = \"p\"\nextra = 1", "unknown field"),
        (
            "[hydra]\nplugins = \"p\"\n[[hydra.library]]\nname = \"A\"\npref = \"Bad Key\"\nfile = { macos = \"a\" }",
            "pref must be",
        ),
        (
            "[hydra]\nplugins = \"p\"\n[[hydra.library]]\nname = \"A\"\npref = \"a\"\nfile = { amiga = \"a\" }",
            "unknown system",
        ),
        (
            "[hydra]\nplugins = \"p\"\n[[hydra.library]]\nname = \"A\"\npref = \"a\"\nfile = { macos = \"a\" }\nbuilt_for = \"seven\"",
            "built_for",
        ),
    ] {
        let err = KitManifest::parse(&manifest(bad)).unwrap_err();
        assert!(err.contains(why), "{bad}: {err}");
    }
    // An older kit API doesn't have it.
    let old = manifest("[hydra]\nplugins = \"p\"").replace("api_version = 3", "api_version = 2");
    assert!(KitManifest::parse(&old).unwrap_err().contains("kit API 3"));
}

#[test]
fn a_found_library_hands_its_plug_ins_and_library_to_the_helper() {
    let root = temp_dir("found");
    let install = root.join("Arnold-7.5.4.2");
    fake_arnold(&install, "7.5.4.2");
    let search = root.join("Arnold-*").to_string_lossy().replace('\\', "/");
    let kits = kits_with_arnold(&root, &search);
    let found = kit_folder::discover(&kits);
    let env = kit_hydra::helper_env_with(&found, &on(&kits), &BTreeMap::new());
    assert!(env.problems.is_empty(), "{:?}", env.problems);
    assert_eq!(
        env_of(&env.env, PLUGIN_PATHS_ENV),
        vec![kits.join("arnold/usd-plugins")]
    );
    assert_eq!(env_of(&env.env, LIBRARIES_ENV), vec![install.join(libai())]);
    let check = &env.checks[0];
    assert!(check.automatic);
    assert_eq!(check.version.as_deref(), Some("7.5.4.2"));
    assert_eq!(check.warning, None);
    // Turned off: nothing for the helper.
    let off = kit_hydra::helper_env_with(&found, &KitState::default(), &BTreeMap::new());
    assert!(off.env.is_empty() && off.checks.is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_missing_library_leaves_the_kits_plug_ins_out_and_says_why() {
    let root = temp_dir("missing");
    let search = root.join("Nowhere-*").to_string_lossy().replace('\\', "/");
    let kits = kits_with_arnold(&root, &search);
    let found = kit_folder::discover(&kits);
    let env = kit_hydra::helper_env_with(&found, &on(&kits), &BTreeMap::new());
    assert!(env.env.is_empty(), "{:?}", env.env);
    assert!(
        env.problems[0].contains("Arnold wasn't found"),
        "{:?}",
        env.problems
    );
    // A chosen folder without the library says which file it lacks.
    let chosen = BTreeMap::from([("arnold_folder".to_owned(), root.clone())]);
    let env = kit_hydra::helper_env_with(&found, &on(&kits), &chosen);
    assert!(env.env.is_empty());
    assert!(!env.checks[0].automatic);
    assert!(env.problems[0].contains(libai()), "{:?}", env.problems);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_chosen_folder_wins_and_a_different_version_warns() {
    let root = temp_dir("chosen");
    let auto = root.join("Arnold-7.5.4.2");
    fake_arnold(&auto, "7.5.4.2");
    let other = root.join("mine");
    fake_arnold(&other, "7.4.1.0");
    let search = root.join("Arnold-*").to_string_lossy().replace('\\', "/");
    let kits = kits_with_arnold(&root, &search);
    let found = kit_folder::discover(&kits);
    let chosen = BTreeMap::from([("arnold_folder".to_owned(), other.clone())]);
    let env = kit_hydra::helper_env_with(&found, &on(&kits), &chosen);
    assert_eq!(env_of(&env.env, LIBRARIES_ENV), vec![other.join(libai())]);
    let check = &env.checks[0];
    assert_eq!(check.version.as_deref(), Some("7.4.1.0"));
    assert!(
        check
            .warning
            .as_deref()
            .unwrap()
            .contains("built for Arnold 7.5")
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn searching_prefers_the_version_the_kit_was_built_for() {
    let root = temp_dir("prefer");
    fake_arnold(&root.join("Arnold-7.4.0.0"), "7.4.0.0");
    fake_arnold(&root.join("Arnold-7.5.1.0"), "7.5.1.0");
    fake_arnold(&root.join("Arnold-7.10.0.0"), "7.10.0.0");
    let m = KitManifest::parse(&manifest(&arnold_hydra(
        &root.join("Arnold-*").to_string_lossy().replace('\\', "/"),
    )))
    .unwrap();
    let lib = &m.hydra.unwrap().libraries[0];
    assert_eq!(lib.find_folder(None), Some(root.join("Arnold-7.5.1.0")));
    // `~` is the home folder.
    let home = lib.clone();
    let mut home = home;
    home.search = BTreeMap::from([(
        std::env::consts::OS.to_owned(),
        vec!["~/Arnold-7.4*".to_owned()],
    )]);
    assert_eq!(
        home.find_folder(Some(&root)),
        Some(root.join("Arnold-7.4.0.0"))
    );
    let _ = std::fs::remove_dir_all(&root);
}
