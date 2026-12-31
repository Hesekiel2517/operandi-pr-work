//! Live sessions drawn by a kit's command (`live_command`;
//! docs/guide/src/kits/renderers.md, "Draw live with a command"): the
//! manifest's checks, what the kit is told, and how a session ends. The
//! Python side is tested in the app (preview_by_command_tests.rs).
use operandi_core::Editor;
use operandi_core::kit_folder::{self, KitState};
use operandi_core::kit_live::{LiveSession, LiveState, LiveView};
use operandi_core::kit_manifest::KitManifest;
use operandi_core::kit_render::{self, KitRenderer};
use operandi_core::kits::kit_render_job::{REPORT_FILE, frozen_scene};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const KIT: &str = r#"[kit]
id = "moon"
name = "Moon"
version = "1.0.0"
api_version = 3
licence = "MIT"

[python]

[[python.command]]
name = "frame"
label = "Frame"
args = ["job"]

[[python.command]]
name = "live"
label = "Live"
args = ["session"]

[[renderer]]
name = "fast"
label = "Fast"
command = "frame"
live_command = "live"
snapshot = "none"
cancel_grace_seconds = 0

[[renderer.setting]]
key = "size"
label = "Size"
type = "int"
default = 3
"#;

fn renderer(tag: &str) -> KitRenderer {
    let root = std::env::temp_dir().join(format!("operandi-livecmd-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let kit = root.join("Kits/moon");
    std::fs::create_dir_all(kit.join("python/moon")).unwrap();
    std::fs::write(kit.join("kit.toml"), KIT).unwrap();
    std::fs::write(kit.join("python/moon/__init__.py"), "").unwrap();
    let mut state = KitState::default();
    state.enabled.insert("moon".into());
    let found = kit_folder::discover(&root.join("Kits"));
    let mut report = kit_render::load(&found, &state, &root.join("caches"));
    assert!(report.problems.is_empty(), "{:?}", report.problems);
    report.renderers.remove(0)
}

fn open(renderer: &KitRenderer) -> LiveSession {
    let asked = RefCell::new(PathBuf::new());
    let session = LiveSession::open(renderer, &|folder| *asked.borrow_mut() = folder.into());
    let session = session.unwrap();
    assert_eq!(
        *asked.borrow(),
        session.folder(),
        "the kit's command is asked for"
    );
    session
}

/// Every order in the session's folder, file after file.
fn orders(folder: &Path) -> Vec<serde_json::Value> {
    (1..)
        .map_while(|n| std::fs::read_to_string(folder.join(format!("orders-{n}.jsonl"))).ok())
        .flat_map(|text| {
            let lines = text.lines().map(|l| serde_json::from_str(l).unwrap());
            lines.collect::<Vec<_>>()
        })
        .collect()
}

fn ended(session: &mut LiveSession) -> String {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        if let LiveState::Exited(why) = session.state() {
            return why;
        }
        assert!(Instant::now() < until, "the session never ended");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn view(eye: f64) -> LiveView {
    LiveView {
        width: 4,
        height: 2,
        eye: [eye, 0., 0.],
        right: [1., 0., 0.],
        up: [0., 1., 0.],
        forward: [0., 0., -1.],
        orthographic: false,
        half: [1., 0.5],
        shift: [0., 0.],
        near: 0.1,
        far: 0.,
    }
}

#[test]
fn the_manifest_names_a_command_that_takes_a_session() {
    let r = renderer("manifest");
    assert!(r.live && r.live_command.as_deref() == Some("live"));
    let refused = |from: &str, to: &str, says: &str| {
        let why = KitManifest::parse(&KIT.replace(from, to)).unwrap_err();
        assert!(why.contains(says), "{why}");
    };
    refused(
        "live_command = \"live\"",
        "live_command = \"gone\"",
        "live_command \"gone\" must be one of this kit's [[python.command]]s",
    );
    refused(
        "live_command = \"live\"",
        "live_command = \"frame\"",
        "needs \"session\" in its args",
    );
    // Without its command it can't ask for no snapshot either.
    let alone = KIT.replace("\ncommand = \"frame\"", "");
    let alone = alone.replace("\nsnapshot = \"none\"", "");
    let why = KitManifest::parse(&alone).unwrap_err();
    assert!(why.contains("live_command needs a command too"), "{why}");
}

#[test]
fn the_kit_reads_the_newest_scene_and_its_settings() {
    let r = renderer("scene");
    let mut session = open(&r);
    let text = std::fs::read_to_string(session.folder().join("session.json")).unwrap();
    let id = serde_json::from_str::<serde_json::Value>(&text).unwrap()["id"]
        .as_str()
        .expect("a scene to read")
        .to_owned();
    let mut e = Editor::default();
    for meshes in 1..=2 {
        operandi_core::command_line::run_line(&mut e, "mesh.new")
            .expect("a command")
            .unwrap();
        session.set_settings(&r, &e.scene.render);
        session.send_document(e.scene.clone());
        let kept = frozen_scene(&id).unwrap();
        assert_eq!(kept.items.len(), e.scene.items.len(), "after {meshes}");
    }
    let sent = orders(session.folder());
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[1]["seq"], 2);
    assert_eq!(sent[1]["settings"]["size"], 3, "unchanged ones go too");
    drop(session);
    assert!(frozen_scene(&id).is_err(), "nothing is kept afterwards");
}

#[test]
fn a_long_session_starts_new_order_files() {
    let r = renderer("long");
    let mut session = open(&r);
    let views = 6000;
    for n in 0..views {
        assert!(session.send_view(&view(f64::from(n) + 0.123_456_789)));
    }
    assert!(session.folder().join("orders-2.jsonl").is_file());
    let sent = orders(session.folder());
    let seqs: Vec<u64> = sent.iter().filter_map(|o| o["seq"].as_u64()).collect();
    assert_eq!(seqs, (1..=views as u64).collect::<Vec<_>>(), "none is lost");
    assert!(sent.iter().any(|o| o["cmd"] == "more"));
}

#[test]
fn the_kit_ends_a_session_and_its_folder_goes() {
    let r = renderer("end");
    let mut session = open(&r);
    assert_eq!(session.state(), LiveState::Starting);
    let folder = session.folder().to_owned();
    std::fs::write(
        folder.join(REPORT_FILE),
        "status: warming up\nfailed: no licence\n",
    )
    .unwrap();
    assert_eq!(ended(&mut session), "Fast: no licence");
    assert_eq!(session.status(), "warming up");
    drop(session);
    assert!(!folder.exists());
}
