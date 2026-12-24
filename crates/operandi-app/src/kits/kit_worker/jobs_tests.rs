//! A kit with a program of its own, in a whole app without a window. Its
//! process is the real app program, so these tests need it built:
//! `scripts/kit-compat.sh` builds it and runs them.
use crate::commands::python_ui::Line;
use crate::*;
use operandi_core::kits::kit_get::sha256_hex;
use operandi_core::kits::kit_manifest::this_platform;
use operandi_core::kits::kit_worker_package::{LOCK_FILE, WorkerPackage};
use operandi_python::kit_jobs;
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(60);

thread_local! {
    static USE_APP: Cell<bool> = const { Cell::new(false) };
}

/// The app program beside the test program `test`, for the tests here. Other
/// tests rely on the test program failing as a kit's.
pub(super) fn app_program(test: &Path) -> Option<PathBuf> {
    USE_APP.get().then(|| {
        test.parent()
            .and_then(Path::parent)
            .expect("a test program is in target/<profile>/deps")
            .join(format!("operandi-app{}", std::env::consts::EXE_SUFFIX))
    })
}

struct Bench {
    app: Operandi,
    root: PathBuf,
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl Bench {
    fn new(tag: &str) -> Self {
        USE_APP.set(true);
        kit_jobs::own_queue_on_this_thread();
        let root = std::env::temp_dir().join(format!("operandi-jobs-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let data = root.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let mut app = Operandi::empty_at(data);
        app.load_palettes();
        Self { app, root }
    }

    /// Installs a kit with `entry` as its program and `tables` in its
    /// `kit.toml`, and turns it on as the Kit Manager's dialog does.
    fn turn_on(&mut self, id: &str, tables: &str, entry: &str) {
        let source = self.root.join(id);
        std::fs::create_dir_all(&source).unwrap();
        let manifest = format!(
            "[kit]\nid = \"{id}\"\nname = \"Jobs\"\nversion = \"1.0.0\"\napi_version = 4\nlicence = \"MIT\"\n\n[runtime]\npython = \"entry.py\"\n{tables}"
        );
        let version = operandi_python::version().unwrap();
        let minor = version.split('.').nth(1).unwrap();
        let lock = format!(
            "target = {:?}\npython_tag = \"cpython-3{minor}\"\n\n[[file]]\npath = \"entry.py\"\nsha256 = {:?}\nversion = \"1\"\nlicence = \"MIT\"\n",
            this_platform(),
            sha256_hex(entry.as_bytes())
        );
        std::fs::write(source.join("kit.toml"), manifest).unwrap();
        std::fs::write(source.join(LOCK_FILE), lock).unwrap();
        std::fs::write(source.join("entry.py"), entry).unwrap();
        self.app.execute(&format!(
            "operandi.kit.install path:{{{}}}",
            source.display()
        ));
        let installed = self.app.environment.paths().kits().join(id);
        let digest = WorkerPackage::read(&installed).unwrap().digest;
        self.app.enable_reviewed_worker(id.into(), digest);
        self.until("the kit runs", |app| {
            app.kit_pythons.workers.status(id) == (true, "Worker on")
        });
    }

    /// Draws frames until `done`.
    fn until(&mut self, what: &str, done: impl Fn(&mut Operandi) -> bool) {
        let ctx = Context::default();
        let end = Instant::now() + WAIT;
        while !done(&mut self.app) {
            assert!(
                Instant::now() < end,
                "never: {what}; {}; {:?}",
                self.app.status,
                self.app.python.log
            );
            self.app.kit_worker_frame(&ctx);
            self.app.python_frame(&ctx);
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn labels(&self) -> Vec<String> {
        let steps = self.app.editor.history.undo.iter();
        steps.map(|step| step.label.clone()).collect()
    }
}

fn printed(app: &Operandi, text: &str) -> bool {
    let line = Line::Output(text.into());
    app.python.log.contains(&line)
}

const TURNS: &str = r#"
import operandi

def callback(request):
    return {'kind': 'echo', 'value': request}

ticks = 0

def tick():
    global ticks
    ticks += 1
    if ticks == 2:
        operandi.run('mesh.new')
        timer.stop()

def start(kit):
    global timer
    print('started ' + kit.id)
    operandi.run('mesh.new')
    operandi.post(lambda: operandi.run('mesh.new'), 'Handed Over')
    timer = operandi.every(0.05, tick, 'Tick')

def stop():
    operandi.run('mesh.new')
    print('stopped')
"#;

#[test]
#[ignore = "needs the app program: scripts/kit-compat.sh"]
fn a_kits_start_timers_and_stop_take_the_apps_turns_with_the_app_program() {
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut bench = Bench::new("turns");
    let before = bench.labels();
    bench.turn_on("jobs_turns", "", TURNS);
    bench.until("the timer ticked twice", |app| {
        let steps = app.editor.history.undo.iter();
        steps.filter(|step| step.label == "Tick").count() == 1
    });
    assert!(printed(&bench.app, "started jobs_turns"));
    let made = bench.labels()[before.len()..].to_vec();
    assert_eq!(made, ["Start Jobs", "Handed Over", "Tick"]);

    // Off at once for the person; its own stop() still gets its turn.
    bench.app.execute("operandi.kit.disable id:jobs_turns");
    assert!(!bench.app.kit_pythons.workers.status("jobs_turns").0);
    bench.until("the kit stopped", |app| printed(app, "stopped"));
    assert_eq!(bench.labels().last().unwrap(), "Stop Jobs");
    bench.until("its process ended", |app| {
        app.kit_pythons.workers.leaving.is_empty()
    });
}

const COMMANDS: &str = r#"
import operandi

def grow(amount, size, turn, both, kind, name):
    operandi.run('mesh.new')
    operandi.run('mesh.new')
    print(repr((amount, size, turn, both, kind, name)))

def count(of):
    return {'of': of, 'items': len(operandi.items())}

def twice():
    first = operandi.run('jobsKit.count', of='x', check=False)
    print('own: ' + str(first))
"#;

const TABLES: &str = r#"
[[command]]
name = "jobsKit.grow"
help = "Adds two meshes."
label = "Grow"
callback = "grow"
[[command.arg]]
name = "amount"
type = "percent"
default = "50%"
[[command.arg]]
name = "size"
type = "distance"
default = "10cm"
[[command.arg]]
name = "turn"
type = "angle"
default = "30"
[[command.arg]]
name = "both"
type = "boolean"
default = "on"
[[command.arg]]
name = "kind"
type = "choice"
choices = ["Soft", "Hard"]
default = "Soft"
[[command.arg]]
name = "name"
type = "text"
default = ""

[[command]]
name = "jobsKit.count"
help = "Counts the items."
callback = "count"
effect = "query"
[[command.arg]]
name = "of"
type = "text"

[[command]]
name = "jobsKit.twice"
help = "Calls its own command."
callback = "twice"
effect = "side_effect"

[[menu]]
path = "Jobs/Grow"
command = "jobsKit.grow"
"#;

#[test]
#[ignore = "needs the app program: scripts/kit-compat.sh"]
fn a_kits_function_runs_as_a_command_with_the_app_program() {
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut bench = Bench::new("commands");
    bench.turn_on("jobs_commands", TABLES, COMMANDS);
    let before = bench.labels().len();
    let why = |app: &Operandi| app.line_state("jobsKit.grow").unwrap().unavailable;
    assert_eq!(why(&bench.app), None);

    // Typed or from a menu: one undo step, plain values.
    bench
        .app
        .execute("jobsKit.grow size:2m kind:hard name:{a b}");
    let said = "(0.5, 2.0, 30.0, True, 'Hard', 'a b')";
    bench.until("grown", |app| printed(app, said) && !app.python.running());
    assert_eq!(bench.labels()[before..], ["Grow"]);
    bench.app.execute("jobsKit.grow size:2parsecs");
    assert!(bench.app.status.contains("size"), "{}", bench.app.status);
    bench.app.execute("jobsKit.count of:them");
    bench.until("answered", |app| app.status.contains("\"of\""));

    // A script waits for it, gets its value, and stays one undo step.
    let items = bench.app.editor.scene.items.len();
    let code = "operandi.run('mesh.new')\na = operandi.run('jobsKit.grow')\nb = operandi.run('jobsKit.count', of='me')\nprint(str(a) + str(b))\n";
    let script = operandi_python::Source::file_text(format!("import operandi\n{code}"), "s.py");
    bench.app.python_start(script);
    let answer = format!("None{{'of': 'me', 'items': {}}}", items + 3);
    bench.until("the script has its answers", |app| printed(app, &answer));
    bench.until("the script ended", |app| !app.python.running());
    assert_eq!(bench.labels()[before..], ["Grow", "Script s.py"]);

    // Its own command while it runs one: refused, not stuck.
    bench.app.execute("jobsKit.twice");
    bench.until("refused", |app| printed(app, "own: False"));

    bench.app.kit_pythons.workers.retire("jobs_commands");
    assert_eq!(why(&bench.app).as_deref(), Some("Kit jobs_commands is off"));
    bench.app.execute("jobsKit.grow");
    assert!(bench.app.status.contains("is off"), "{}", bench.app.status);
}

const ASKS: &str = r#"
import operandi

def pick():
    return operandi.ask('Which one?', ('First', 'Second', 'Cancel'))

def give_up():
    operandi.run('mesh.new')
    operandi.run('mesh.new')
    raise operandi.Cancelled()
"#;

const ASKS_TABLES: &str = r#"
[[command]]
name = "jobsKit.pick"
help = "Asks which one."
callback = "pick"
effect = "side_effect"

[[command]]
name = "jobsKit.giveUp"
help = "Adds two meshes, then cancels."
label = "Give Up"
callback = "give_up"
"#;

/// A question from a kit's own process waits as one from a script here does,
/// also when a script called the kit's command.
#[test]
#[ignore = "needs the app program: scripts/kit-compat.sh"]
fn a_kit_in_its_own_process_asks_the_person_with_the_app_program() {
    use eframe::egui::{Event, Key, Modifiers};
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut bench = Bench::new("asks");
    bench.turn_on("jobs_asks", ASKS_TABLES, ASKS);
    let code = "import operandi\nprint('picked ' + str(operandi.run('jobsKit.pick')))\n";
    let script = operandi_python::Source::file_text(code, "s.py");
    bench.app.python_start(script);
    let ctx = Context::default();
    let frame = |app: &mut Operandi, events: Vec<Event>| {
        let _ = crate::tests::draw(app, &ctx, egui::vec2(1400., 900.), events);
    };
    bench.until("the question is up", |app| app.python.ask.needs_frame());
    // The first frame of a dialog ignores Return (UIC-85).
    for _ in 0..2 {
        frame(&mut bench.app, vec![]);
    }
    assert_eq!(bench.app.open_dialog(), Some("script's question"));
    let enter = Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    frame(&mut bench.app, vec![enter]);
    bench.until("the script has the answer", |app| printed(app, "picked 0"));
    assert_eq!(bench.app.open_dialog(), None);

    // One that ends itself by canceling takes back what it did.
    let before = (bench.labels(), bench.app.editor.scene.items.len());
    bench.app.execute("jobsKit.giveUp");
    bench.until("it gave up", |app| app.status.contains("canceled"));
    assert_eq!(bench.app.status, "Give Up canceled; nothing changed");
    let after = (bench.labels(), bench.app.editor.scene.items.len());
    assert_eq!(after, before);
}

const HEARS: &str = r#"
import operandi

def callback(request):
    return {'kind': 'echo', 'value': request}

def heard(event):
    print('heard ' + event['kind'] + ' ' + event['cause'])
    try:
        operandi.run('mesh.new')
    except operandi.CommandError as e:
        print('refused: ' + str('operandi.post' in str(e)))

def start(kit):
    operandi.on('item_added', heard)
"#;

/// A kit in its own process hears of changes, can't edit while it does, and
/// is forgotten once it is off.
#[test]
#[ignore = "needs the app program: scripts/kit-compat.sh"]
fn a_kit_in_its_own_process_hears_of_changes_with_the_app_program() {
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut bench = Bench::new("hears");
    bench.turn_on("jobs_hears", "", HEARS);
    bench.until("it listens", |app| {
        app.kit_pythons.changes.listens("jobs_hears")
    });
    let before = bench.app.editor.scene.items.len();
    bench.app.execute("mesh.new");
    bench.until("it heard", |app| printed(app, "heard item_added edit"));
    bench.until("its edit was refused", |app| printed(app, "refused: True"));
    assert_eq!(bench.app.editor.scene.items.len(), before + 1);
    bench.app.execute("operandi.kit.disable id:jobs_hears");
    bench.until("it is forgotten", |app| {
        !app.kit_pythons.changes.listens("jobs_hears")
    });
}
