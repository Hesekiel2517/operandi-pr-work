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
        assert!(installed.is_dir(), "{}", self.app.status);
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

const MESH_TABLES: &str = r#"
[[meshop]]
name = "tent"
label = "Tent"
callback = "tent"
effect = "mesh"
time = true

[[meshop.field]]
key = "height"
label = "Height"
kind = "distance"
default = 2.0

[[command]]
name = "jobsMesh.raise"
help = "Lifts the mesh."
label = "Raise"
callback = "raise_it"
"#;

const MESH_ENTRY: &str = r#"
import operandi

def tent(mesh, values, context):
    assert context.time == 0.0
    top = mesh.add_point((0.5, values['height'], 0.5))
    corners = mesh.polygons[0]
    del mesh.polygons[0]
    for a, b in zip(corners, corners[1:] + corners[:1]):
        mesh.add_polygon((a, b, top), material='Canvas')

def raise_it():
    mesh = operandi.mesh_read()
    mesh.points = [(x, y + 1, z) for x, y, z in mesh.points]
    mesh.weights['Lift'] = {0: 1.0}
    print('notes ' + str(operandi.mesh_write(mesh)))
    print('polygons ' + str(len(operandi.mesh_read(evaluated=True).polygons)))
"#;

#[test]
#[ignore = "needs the app program: scripts/kit-compat.sh"]
fn a_kits_whole_mesh_step_and_command_with_the_app_program() {
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut bench = Bench::new("mesh");
    bench.turn_on("jobs_mesh", MESH_TABLES, MESH_ENTRY);
    bench.app.execute("mesh.new");
    let editor = &mut bench.app.editor;
    let id = editor.scene.selection.item.unwrap();
    let square = vec![[0., 0., 0.], [0., 0., 1.], [1., 0., 1.], [1., 0., 0.]];
    editor
        .set_mesh_data(None, square, Some(vec![vec![0, 1, 2, 3]]))
        .unwrap();
    editor
        .scene
        .item_mut(id)
        .unwrap()
        .mesh
        .attributes
        .vertex_sets = [("Pegs".into(), [0, 1].into())].into();
    bench.app.execute("meshop.create type:jobs_mesh.tent.item");
    let shown = |app: &Operandi| {
        let shown = app
            .editor
            .evaluated(operandi_core::evaluate::Purpose::Final);
        shown.item(id).unwrap().mesh.open().clone()
    };
    let tent = shown(&bench.app);
    assert_eq!((tent.vertices.len(), tent.faces.len()), (5, 4));
    assert_eq!(tent.vertices[4].y, 2.0);
    assert!(
        tent.faces
            .iter()
            .all(|f| f.material.to_string() == "Canvas")
    );
    assert_eq!(tent.attributes.vertex_sets["Pegs"], [0, 1].into());

    // Its command reads and writes the item from its own program.
    let before = bench.labels().len();
    bench.app.execute("jobsMesh.raise");
    bench.until("raised", |app| {
        printed(app, "polygons 4") && !app.python.running()
    });
    assert!(printed(&bench.app, "notes []"));
    assert_eq!(bench.labels()[before..], ["Raise"]);
    let mesh = bench.app.editor.scene.item(id).unwrap().mesh.open();
    assert_eq!(mesh.vertices[2].y, 1.0);
    assert_eq!(mesh.attributes.point_weights["Lift"], [(0, 1.0)].into());
    assert_eq!(mesh.attributes.vertex_sets["Pegs"], [0, 1].into());

    // Off: the step passes its input through.
    bench.app.kit_pythons.workers.retire("jobs_mesh");
    assert_eq!(shown(&bench.app).faces.len(), 1);
}
