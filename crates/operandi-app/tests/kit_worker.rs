use operandi_core::kits::kit_folder;
#[cfg(any(feature = "python", unix))]
use operandi_core::kits::kit_get::sha256_hex;
#[cfg(any(feature = "python", unix))]
use operandi_core::kits::kit_manifest::this_platform;
#[cfg(any(feature = "python", unix))]
use operandi_core::kits::kit_worker_package::LOCK_FILE;
use operandi_core::kits::kit_worker_package::WorkerPackage;
use operandi_kit_worker::api::fixture::{Recording, Reply};
use operandi_kit_worker::api::identity::{Sequence, SnapshotBasis};
use operandi_kit_worker::{Event, WORKER_ARG, Worker};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

const CONTRACT: &str = include_str!("../../../fixtures/kit-api/v1/contract.toml");
const RECORDING: &str = include_str!("../../../fixtures/kit-api/v1/exchanges.json");
const WAIT: Duration = Duration::from_secs(10);

struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("operandi-worker-{tag}-{}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn wait(worker: &mut Worker, basis: Option<SnapshotBasis>) -> Event {
    let end = Instant::now() + WAIT;
    loop {
        if let Some(event) = worker.poll(basis).unwrap() {
            return event;
        }
        assert!(Instant::now() < end, "worker delivered no event");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn start(package: WorkerPackage) -> Worker {
    let stage = package.stage().unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_operandi-app"));
    command.arg(WORKER_ARG).arg(stage.directory());
    let mut worker = Worker::spawn(&mut command, WAIT).unwrap();
    worker.keep_alive(stage);
    assert!(matches!(wait(&mut worker, None), Event::Ready));
    worker
}

fn expect_echo(worker: &mut Worker, sequence: u64, bulk: Option<&[u8]>) {
    let recording: Recording = serde_json::from_str(RECORDING).unwrap();
    let mut request = recording.exchanges[0].request.clone();
    request.stamp.generation = worker.generation();
    request.stamp.sequence = Sequence(sequence);
    let input = bulk.map(|bytes| worker.pages().publish(bytes).unwrap());
    worker.submit_bulk(request.clone(), input, WAIT).unwrap();
    let reply = match wait(worker, Some(request.basis)) {
        Event::Reply(reply) if bulk.is_none() => reply,
        Event::BulkReply(reply, range) => {
            assert_eq!(worker.pages().read(range).unwrap().as_ref(), bulk.unwrap());
            worker.pages().release(range);
            reply
        }
        event => panic!("unexpected event {event:?}"),
    };
    assert_eq!(reply.stamp, request.stamp);
    assert_eq!(reply.body, Reply::Echo { value: request });
}

#[test]
fn kit_worker_app_executable_starts_an_installed_echo_without_a_window() {
    let root = Scratch::new("app-echo");
    fs::write(root.0.join("kit.toml"), CONTRACT).unwrap();
    let kits = root.0.join("installed");
    // Put the source and the destination beside one another.
    let source = root.0.join("source");
    fs::create_dir(&source).unwrap();
    fs::rename(root.0.join("kit.toml"), source.join("kit.toml")).unwrap();
    kit_folder::install(&source, &kits, false).unwrap();
    let mut worker = start(WorkerPackage::read(&kits.join("loom")).unwrap());
    expect_echo(&mut worker, 1, Some(b"fixture bytes"));
}

#[cfg(any(feature = "python", unix))]
fn lock_entry(path: &str, bytes: &[u8], version: &str) -> String {
    format!(
        "\n[[file]]\npath = {path:?}\nsha256 = {:?}\nversion = {version:?}\nlicence = \"GPL-3.0-or-later\"\n",
        sha256_hex(bytes)
    )
}

#[cfg(feature = "python")]
fn python_package(root: &std::path::Path, version: u32) -> WorkerPackage {
    let entry = format!(
        r#"import json
from pathlib import Path
import worker_number
import operandi_kit

assert worker_number.VERSION == {version}
assert operandi_kit.has_dependency('worker-number')
assert operandi_kit.capability('fixture.echo', 1) is not None
assert operandi_kit.capability('scene.raycast', 1) is None
assert 'site' not in __import__('sys').modules
with Path(__file__).with_name('fixture.json').open(encoding='utf-8') as file:
    replies = {{x['request']['target']['kind']: x['reply']['body'] for x in json.load(file)['exchanges']}}

def callback(request):
    kind = request['target']['kind']
    if kind == 'echo':
        return {{'kind': 'echo', 'value': request}}
    return replies[kind]

def callback_bulk(request, data):
    return callback(request), data
"#
    );
    let (wheel, bytes): (&str, &[u8]) = match version {
        1 => (
            "worker_number-1.0-py3-none-any.whl",
            include_bytes!("../../../fixtures/kit-worker/worker_number-1.0-py3-none-any.whl"),
        ),
        2 => (
            "worker_number-2.0-py3-none-any.whl",
            include_bytes!("../../../fixtures/kit-worker/worker_number-2.0-py3-none-any.whl"),
        ),
        _ => unreachable!("wheel version fixture"),
    };
    let version_num = operandi_python::version().expect("this build links Python");
    let minor = version_num.split('.').nth(1).unwrap();
    let mut lock = format!(
        "target = {:?}\npython_tag = \"cpython-3{minor}\"\n",
        this_platform()
    );
    lock.push_str(&lock_entry("entry.py", entry.as_bytes(), "1"));
    lock.push_str(&lock_entry(wheel, bytes, &format!("{version}.0")));
    lock.push_str(&lock_entry("fixture.json", RECORDING.as_bytes(), "1"));
    fs::create_dir_all(root).unwrap();
    fs::write(
        root.join("kit.toml"),
        format!("{CONTRACT}\n[runtime]\npython = \"entry.py\"\n"),
    )
    .unwrap();
    fs::write(root.join(LOCK_FILE), lock).unwrap();
    fs::write(root.join("entry.py"), entry).unwrap();
    fs::write(root.join("fixture.json"), RECORDING).unwrap();
    fs::write(root.join(wheel), bytes).unwrap();
    WorkerPackage::read(root).unwrap()
}

#[cfg(feature = "python")]
#[test]
fn kit_worker_python_children_keep_private_imports_and_run_the_same_fixture() {
    let root = Scratch::new("app-python");
    let mut first = start(python_package(&root.0.join("first"), 1));
    let mut second = start(python_package(&root.0.join("second"), 2));
    expect_echo(&mut first, 1, None);
    let recording: Recording = serde_json::from_str(RECORDING).unwrap();
    for exchange in recording.exchanges.into_iter().skip(1) {
        let mut request = exchange.request;
        request.stamp.generation = first.generation();
        first.submit(request.clone(), WAIT).unwrap();
        let Event::Reply(reply) = wait(&mut first, Some(request.basis)) else {
            panic!("expected a typed reply");
        };
        assert_eq!(reply.stamp, request.stamp);
        assert_eq!(reply.body, exchange.reply.body);
    }
    expect_echo(&mut second, 1, Some(b"copied Python bytes"));
    first.stop();
    expect_echo(&mut second, 2, None);
}

#[cfg(unix)]
#[test]
fn kit_worker_native_child_loads_lane_a_frozen_binary() {
    let root = Scratch::new("native");
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kit-api/v1");
    let library = format!("fixture{}", std::env::consts::DLL_SUFFIX);
    assert!(
        Command::new("cc")
            .args(["-shared", "-fPIC"])
            .arg(fixtures.join("old_kit.c"))
            .arg("-o")
            .arg(root.0.join(&library))
            .status()
            .unwrap()
            .success()
    );
    let bytes = fs::read(root.0.join(&library)).unwrap();
    let target = this_platform();
    fs::write(
        root.0.join("kit.toml"),
        format!("{CONTRACT}\n[runtime.native]\n{target} = {library:?}\n"),
    )
    .unwrap();
    fs::write(
        root.0.join(LOCK_FILE),
        format!(
            "target = {target:?}\n{}",
            lock_entry(&library, &bytes, "4.0")
        ),
    )
    .unwrap();
    expect_echo(&mut start(WorkerPackage::read(&root.0).unwrap()), 1, None);
}
