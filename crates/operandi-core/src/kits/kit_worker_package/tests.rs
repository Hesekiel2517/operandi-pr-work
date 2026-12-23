use super::*;
use crate::kits::kit_folder;
use std::fs;

const CONTRACT: &str = include_str!("../../../../../fixtures/kit-api/v1/contract.toml");
const WHEEL_PATH: &str = "example-1.0-py3-none-any.whl";

#[test]
fn kit_worker_fixture_installs_from_a_package_and_stays_off() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("fixture");
    fs::create_dir(&source).unwrap();
    fs::write(source.join(MANIFEST_FILE), CONTRACT).unwrap();
    let archive = root.path().join("loom.opkit");
    kit_folder::write_package(&source, &archive).unwrap();
    let kits = root.path().join("Kits");
    assert_eq!(kit_folder::install(&archive, &kits, false).unwrap(), "loom");
    let installed = kit_folder::discover(&kits).pop().unwrap();
    assert_eq!(
        installed.manifest.as_ref().unwrap().kit.api_version,
        MANIFEST_API
    );
    assert!(!kit_folder::KitState::default().is_on(&installed));
    assert!(kit_folder::install(&archive, &kits, false).is_err());
    let broken = CONTRACT.replace("api_version = 4", "api_version = 9");
    fs::write(source.join(MANIFEST_FILE), broken).unwrap();
    assert!(kit_folder::install(&source, &kits, true).is_err());
    assert_eq!(
        fs::read_to_string(kits.join("loom/kit.toml")).unwrap(),
        CONTRACT
    );
    kit_folder::remove(&kits, "loom").unwrap();
    assert!(kit_folder::discover(&kits).is_empty());
}

fn wheel(version_value: &str, extra: Option<(&str, &[u8], Option<u32>)>) -> Vec<u8> {
    let path = format!("example-{version_value}.dist-info");
    let wheel = format!("{path}/WHEEL");
    let metadata = format!("{path}/METADATA");
    let metadata_text = format!("Name: example\nVersion: {version_value}\n");
    let mut entries = vec![
        (wheel.as_str(), b"Tag: py3-none-any\n".as_slice(), None),
        (metadata.as_str(), metadata_text.as_bytes(), None),
        ("example.py", b"value = 1".as_slice(), None),
    ];
    entries.extend(extra);
    crate::interchange::zip::write_with_modes(&entries).unwrap()
}

fn package(data: Vec<u8>, target: &str, checksum: &str) -> Vec<Entry> {
    let manifest = format!("{CONTRACT}\n[runtime]\npython = \"entry.py\"\n");
    let entry = b"def callback(request): return {'kind': 'echo', 'value': request}";
    let entry_checksum = sha256_hex(entry);
    let lock = format!(
        r#"target = "{target}"
python_tag = "cpython-314"
[[file]]
path = "entry.py"
sha256 = "{entry_checksum}"
version = "1.0"
licence = "GPL-3.0-or-later"
[[file]]
path = "{WHEEL_PATH}"
sha256 = "{checksum}"
version = "1.0"
licence = "GPL-3.0-or-later"
"#
    );
    vec![
        (MANIFEST_FILE.into(), manifest.into_bytes(), None),
        (LOCK_FILE.into(), lock.into_bytes(), None),
        ("entry.py".into(), entry.to_vec(), None),
        (WHEEL_PATH.into(), data, None),
    ]
}

#[test]
fn kit_worker_lock_checks_target_and_hashes_before_staging_private_dependencies() {
    let bytes = wheel("1.0", None);
    let sum = sha256_hex(&bytes);
    let package_for =
        |target, checksum| WorkerPackage::from_files(package(bytes.clone(), target, checksum));
    let target = this_platform();
    let package = package_for(&target, &sum).unwrap();
    let a = package.stage().unwrap();
    let b = package.stage().unwrap();
    assert_ne!(a.directory(), b.directory());
    assert_eq!(
        fs::read(a.directory().join("deps/example.py")).unwrap(),
        b"value = 1"
    );
    assert_eq!(
        package.dependencies().collect::<Vec<_>>(),
        [("example", None)]
    );
    assert!(
        package_for("wrong-target", &sum)
            .err()
            .unwrap()
            .contains("needs target")
    );
    assert!(
        package_for(&target, "incorrect")
            .err()
            .unwrap()
            .contains("checksum")
    );
}

#[test]
fn kit_worker_wheel_rejects_links_and_python_path_hooks() {
    for entry in [
        ("linked", b"a".as_slice(), Some(0o120777)),
        ("../outside.py", b"a".as_slice(), None),
        ("auto.pth", b"a".as_slice(), None),
    ] {
        let data = wheel("1.0", Some(entry));
        let sum = sha256_hex(&data);
        assert!(WorkerPackage::from_files(package(data, &this_platform(), &sum)).is_err());
    }
}

#[cfg(unix)]
#[test]
fn kit_worker_refuses_folder_symlinks_even_to_regular_files() {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join(MANIFEST_FILE), CONTRACT).unwrap();
    std::os::unix::fs::symlink(MANIFEST_FILE, root.path().join("link")).unwrap();
    assert!(
        WorkerPackage::read(root.path())
            .err()
            .unwrap()
            .contains("not a regular file")
    );
}

/// A Python worker package whose manifest ends with `items`.
fn item_package(items: &str) -> Vec<Entry> {
    let manifest = format!("{CONTRACT}\n[runtime]\npython = \"entry.py\"\n\n{items}");
    let entry = b"def draw_shape(arguments): return []";
    let lock = format!(
        r#"target = "{}"
python_tag = "cpython-314"
[[file]]
path = "entry.py"
sha256 = "{}"
version = "1.0"
licence = "GPL-3.0-or-later"
"#,
        this_platform(),
        sha256_hex(entry)
    );
    vec![
        (MANIFEST_FILE.into(), manifest.into_bytes(), None),
        (LOCK_FILE.into(), lock.into_bytes(), None),
        ("entry.py".into(), entry.to_vec(), None),
    ]
}

const DRAWN_ITEM: &str = r#"[[item]]
name = "shape"
label = "Shape"
size = [1, 1, 1]
draw = "draw_shape"
draw_time = true

  [[item.field]]
  key = "radius"
  label = "Radius"
  kind = "distance"
  default = 0.5
"#;

#[test]
fn api4_items_may_name_a_drawing_callback() {
    let package = WorkerPackage::from_files(item_package(DRAWN_ITEM)).unwrap();
    let [item] = package.items() else {
        panic!("one item kind");
    };
    assert_eq!(item.draw.as_deref(), Some("draw_shape"));
    assert!(item.draw_time);
    assert_eq!(item.fields.len(), 1);
    // The old loaders see none of it: the summary manifest stays empty.
    assert!(package.manifest.items.is_empty());
}

#[test]
fn api4_item_drawings_are_checked_before_anything_runs() {
    let refused = |items: &str| {
        WorkerPackage::from_files(item_package(items))
            .err()
            .expect("refused")
    };
    assert!(refused(&DRAWN_ITEM.replace("draw_shape\"", "draw shape\"")).contains("callback"));
    assert!(
        refused(&DRAWN_ITEM.replace("draw = \"draw_shape\"\n", "")).contains("draw_time needs")
    );
    // The API 3 checks apply too.
    assert!(
        refused(&DRAWN_ITEM.replace("name = \"shape\"", "name = \"Shape\"")).contains("Item kind")
    );
    // No worker, no drawing: the echo fixture has no runtime.
    let echo = vec![(
        MANIFEST_FILE.into(),
        format!("{CONTRACT}\n{DRAWN_ITEM}").into_bytes(),
        None,
    )];
    assert!(
        WorkerPackage::from_files(echo)
            .err()
            .unwrap()
            .contains("Python worker")
    );
}
