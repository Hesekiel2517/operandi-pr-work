//! Get Arnold Kit… / `operandi.kit.get` against a fake release (no
//! network in tests): the newest package for this computer is fetched,
//! checked and handed to the ordinary install, and each failure says
//! plainly what's missing (kit_get_ui.rs, core kit_get.rs).
use crate::online_library::Fetch;
use crate::*;
use operandi_core::kit_folder::{self, KitState};
use operandi_core::kits::kit_get;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long a fake download may take before the test gives up.
const WAIT: Duration = Duration::from_secs(20);

fn temp(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("operandi-kitget-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn app(root: &Path) -> (Operandi, PathBuf) {
    let data = root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    (Operandi::empty_at(data.clone()), data)
}

/// A stand-in Arnold kit package (no plug-ins: only the install matters).
fn package(root: &Path) -> (String, Vec<u8>) {
    let dir = root.join("src-arnold");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("kit.toml"),
        "[kit]\nid = \"arnold\"\nname = \"Arnold\"\nversion = \"0.1.0\"\napi_version = 2\nlicence = \"Apache-2.0\"\n",
    )
    .unwrap();
    let name = format!(
        "arnold-0.1.0-{}.opkit",
        operandi_core::kit_manifest::this_platform()
    );
    let out = root.join(&name);
    kit_folder::write_package(&dir, &out).unwrap();
    (name.clone(), std::fs::read(out).unwrap())
}

/// GitHub's release list with one release carrying `assets`.
fn release_list(assets: &[&str]) -> String {
    let assets: Vec<String> = assets
        .iter()
        .map(|a| format!(r#"{{"name": "{a}", "browser_download_url": "https://fake.test/{a}"}}"#))
        .collect();
    format!(
        r#"[{{"tag_name": "v0.1.0", "draft": false, "prerelease": false, "assets": [{}]}}]"#,
        assets.join(",")
    )
}

/// A fetch serving `list` as the release list and `files` by name.
fn fake(list: std::result::Result<String, String>, files: Vec<(String, Vec<u8>)>) -> Fetch {
    let releases = kit_get::releases_url(kit_get::gettable("arnold").unwrap().repo);
    Arc::new(move |url: &str, _to: Option<&Path>| {
        if url == releases {
            return list.clone().map(String::into_bytes);
        }
        let name = url.rsplit('/').next().unwrap_or("");
        files
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, b)| b.clone())
            .ok_or(format!("fake.test: no {name} (error: 404)"))
    })
}

/// Run `line` and wait for its download to end.
fn get(a: &mut Operandi, line: &str) {
    a.execute(line);
    let until = Instant::now() + WAIT;
    while a.kit_manager.get.busy() {
        a.poll_kit_get();
        assert!(Instant::now() < until, "the download never finished");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn last(a: &Operandi) -> String {
    a.kit_manager.get.last.clone().unwrap_or_default()
}

fn kit_table_turn() -> std::sync::MutexGuard<'static, ()> {
    crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

#[test]
fn getting_with_install_installs_the_checked_package_and_turns_it_on() {
    let _turn = kit_table_turn();
    let root = temp("install");
    let (mut a, data) = app(&root);
    let (name, bytes) = package(&root);
    let sums = format!("{}  {name}\n", kit_get::sha256_hex(&bytes));
    a.kit_manager.get.set_fetch(fake(
        Ok(release_list(&[
            &name,
            "arnold-0.1.0-amiga-m68k.opkit",
            kit_get::SUMS_FILE,
        ])),
        vec![
            (name.clone(), bytes),
            (kit_get::SUMS_FILE.into(), sums.into_bytes()),
        ],
    ));
    get(&mut a, "operandi.kit.get id:arnold install:true");
    assert!(data.join("Kits/arnold/kit.toml").is_file(), "{}", last(&a));
    assert!(
        KitState::read(&data.join("kits.toml"))
            .enabled
            .contains("arnold")
    );
}

#[test]
fn getting_without_install_shows_the_install_dialog() {
    let _turn = kit_table_turn();
    let root = temp("ask");
    let (mut a, data) = app(&root);
    let (name, bytes) = package(&root);
    let sums = format!("{}  {name}\n", kit_get::sha256_hex(&bytes));
    a.kit_manager.get.set_fetch(fake(
        Ok(release_list(&[&name, kit_get::SUMS_FILE])),
        vec![
            (name.clone(), bytes),
            (kit_get::SUMS_FILE.into(), sums.into_bytes()),
        ],
    ));
    get(&mut a, "operandi.kit.get id:arnold");
    let message = a
        .kit_manager
        .install_message()
        .expect("the Install Kit dialog");
    assert!(message.contains("Arnold 0.1.0"), "{message}");
    assert!(
        !data.join("Kits/arnold").exists(),
        "nothing before the answer"
    );
}

#[test]
fn each_failure_says_what_is_missing_and_installs_nothing() {
    let _turn = kit_table_turn();
    let root = temp("fail");
    let (mut a, data) = app(&root);
    let (name, bytes) = package(&root);
    let cases: Vec<(Fetch, &str)> = vec![
        (
            fake(
                Err("api.github.com could not be reached (Could not resolve host)".into()),
                vec![],
            ),
            "Couldn't download the Arnold kit",
        ),
        (
            fake(Err("The requested URL returned error: 404".into()), vec![]),
            "has no release yet",
        ),
        (fake(Ok("[]".into()), vec![]), "has no release yet"),
        (
            fake(
                Ok(release_list(&[
                    "arnold-0.1.0-amiga-m68k.opkit",
                    kit_get::SUMS_FILE,
                ])),
                vec![],
            ),
            "no download for this computer",
        ),
        (
            fake(
                Ok(release_list(&[&name, kit_get::SUMS_FILE])),
                vec![
                    (name.clone(), bytes.clone()),
                    (
                        kit_get::SUMS_FILE.into(),
                        format!("{}  {name}\n", "0".repeat(64)).into_bytes(),
                    ),
                ],
            ),
            "didn't download correctly",
        ),
    ];
    for (fetch, want) in cases {
        a.kit_manager.get.set_fetch(fetch);
        get(&mut a, "operandi.kit.get id:arnold install:true");
        assert!(last(&a).contains(want), "{want}: {}", last(&a));
        assert!(!data.join("Kits/arnold").exists(), "{want}");
    }
    a.execute("operandi.kit.get id:renderman");
    assert!(
        a.status.contains("can't get a kit called renderman"),
        "{}",
        a.status
    );
}

#[test]
fn checksum_lists_are_read_like_shasum_writes_them() {
    let sums = "abc  other.opkit\nBA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD *a.opkit\n";
    assert!(kit_get::check_sum(b"abc", sums, "a.opkit").is_ok());
    assert!(kit_get::check_sum(b"abd", sums, "a.opkit").is_err());
    assert!(
        kit_get::check_sum(b"abc", sums, "missing.opkit")
            .unwrap_err()
            .contains("doesn't list")
    );
}
