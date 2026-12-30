//! Kits in the headless session: `operandi-mcp --kits [FOLDER]` turns on the
//! kits that are on in Operandi's data folder. It reads the person's approvals
//! and never writes them, so nothing here can turn a kit on.
//!
//! Kits of API 3 run their Python inside the program, not in one of their
//! own. The ones that render by a command get it started here, for `render`
//! (render_by_command.rs); the other ones' stays off.
use crate::script_host::BridgeHost;
use crate::{Bridge, render_by_command};
use operandi_core::kit_render::KitRenderer;
use operandi_core::kits::kit_commands::{self, KitCommand};
use operandi_core::kits::kit_folder::{self, KitState};
use operandi_core::kits::{kit_import, kit_items, kit_materials};
use operandi_kit_host::Workers;
use operandi_python::kit_jobs;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Between looks at kits that are starting or stopping.
const STEP: Duration = Duration::from_millis(5);
/// Between turns of the kits' Python in this process while nothing else runs.
const PYTHON_TURN: Duration = Duration::from_millis(50);

/// The kits of one data folder, on for one [`Bridge`].
pub struct HeadlessKits {
    workers: Workers,
    data: PathBuf,
    commands: Vec<KitCommand>,
    /// The kits whose Python runs in this process: id and name.
    python: Vec<(String, String)>,
    /// For the person at the terminal: stdout is the protocol's.
    say: Box<dyn FnMut(&str)>,
}

/// The data folder of the Operandi installed for this person, or
/// `OPERANDI_DEV_DATA`.
pub fn default_folder() -> PathBuf {
    let set = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    if let Some(data) = set("OPERANDI_DEV_DATA") {
        return data.into();
    }
    let windows = cfg!(windows);
    let home = set(if windows { "USERPROFILE" } else { "HOME" });
    let home = PathBuf::from(home.unwrap_or_else(|| ".".into()));
    operandi_files::data_folder(&home, set("LOCALAPPDATA").map(PathBuf::from), windows)
}

/// Why `renderer`, which renders by a command, can't render now.
pub(crate) fn not_running(renderer: &KitRenderer) -> String {
    format!(
        "{} needs its kit's Python running: start operandi-mcp with --kits, with the kit on in \
         Operandi (what went wrong is on stderr)",
        renderer.label
    )
}

impl HeadlessKits {
    /// Starts the kits and waits until each runs or has failed. `say` gets
    /// what they print and what went wrong, line by line.
    pub fn start(bridge: &mut Bridge, data: &Path, say: impl FnMut(&str) + 'static) -> Self {
        let mut kits = Self {
            workers: Workers::default(),
            data: data.to_owned(),
            commands: Vec::new(),
            python: Vec::new(),
            say: Box::new(say),
        };
        let state = kits.state();
        kits.workers.check_approved(&kits.folder(), &state);
        kits.load();
        while !kits.workers.settled() {
            kits.turn(bridge);
            std::thread::sleep(STEP);
        }
        kits.turn(bridge);
        for (id, why) in kits.workers.failures() {
            (kits.say)(&format!("Kit {id}: {why}"));
        }
        kits.start_renderers(bridge);
        kits
    }

    /// The renderers of the kits that are on, and the Python of those that
    /// render by a command.
    fn start_renderers(&mut self, bridge: &mut Bridge) {
        let state = self.state();
        crate::render::use_own_kits(self.folder(), state.clone());
        for found in kit_folder::discover(&self.folder()) {
            let Ok(kit) = &found.manifest else {
                continue;
            };
            let python = kit.python.as_ref();
            let by_command = kit.renderers.iter().any(|r| r.command.is_some());
            let Some(python) = python.filter(|_| by_command && state.is_on(&found)) else {
                continue;
            };
            // Its start() may ask for its renderer's settings.
            crate::render::load_kit_renderers();
            let id = &kit.kit.id;
            let own_code = found.dir.join(&python.path);
            operandi_core::kit_write_folders::set(id, &kit.permissions.folders);
            let job = kit_jobs::start_job(
                id,
                &kit.kit.name,
                &found.dir.to_string_lossy(),
                &own_code.to_string_lossy(),
            );
            match render_by_command::run(&mut bridge.editor, &bridge.kits, &job) {
                Ok(()) => {
                    bridge.rendering_kits.insert(id.clone());
                    self.python.push((id.clone(), kit.kit.name.clone()));
                }
                Err(why) => (self.say)(&format!("Kit {id}: {why}")),
            }
        }
    }

    fn folder(&self) -> PathBuf {
        self.data.join("Kits")
    }

    fn state(&self) -> KitState {
        KitState::read(&self.data.join("kits.toml"))
    }

    /// What the kits that are on add to every scene.
    fn load(&mut self) {
        let found = kit_folder::discover(&self.folder());
        let mut state = self.state();
        state.checked = self.workers.checked();
        let importers = kit_import::load(&found, &state);
        kit_import::replace_kit_importers(&self.folder(), importers.importers);
        kit_items::set_kit_item_kinds(kit_items::load(&found, &state));
        kit_materials::set_kit_material_kinds(kit_materials::load(&found, &state));
        let commands = kit_commands::load(&found, &state);
        for (id, problem) in commands.problems {
            (self.say)(&format!("Kit {id}: {problem}"));
        }
        for problem in importers.problems {
            (self.say)(&problem);
        }
        self.commands = commands.commands;
    }

    /// One turn, before and after every request and while none comes: looks
    /// after the kits' programs and runs the work they asked for. Answers when
    /// to take the next one.
    pub fn turn(&mut self, bridge: &mut Bridge) -> Option<Duration> {
        let polled = self.workers.poll();
        if polled.kits_changed {
            self.load();
        }
        if polled.mesh_ops_changed {
            bridge.editor.mesh_stack.forget_results();
        }
        self.share(bridge);
        // Work that asks for more work gets its next turn later.
        for _ in 0..kit_jobs::waiting_count().max(1) {
            let Some((job, started)) = self.workers.start_next_job() else {
                break;
            };
            let mut host = BridgeHost {
                editor: &mut bridge.editor,
                project_paths_answer: bridge.project_paths_answer.as_deref(),
                kits: &bridge.kits,
            };
            let error = match started {
                Ok(script) => {
                    let outcome = operandi_python::run_to_end(&mut host, script);
                    self.print(&outcome.output);
                    outcome.error
                }
                Err(error) => Some(error),
            };
            if let Some(error) = error {
                (self.say)(&format!("Kit {} ({}): {error}", job.kit, job.label));
            }
        }
        for printed in kit_jobs::take_printed() {
            self.print(&printed.text);
        }
        // Threads and timers of the Python in this process ask at any time.
        let idle = (!self.python.is_empty()).then_some(PYTHON_TURN);
        polled.again.or(idle)
    }

    fn print(&mut self, text: &str) {
        for line in text.lines() {
            (self.say)(line);
        }
    }

    /// Gives the scene, which a request may have replaced, what kits add.
    fn share(&mut self, bridge: &mut Bridge) {
        kit_commands::set_kit_commands(&mut bridge.editor, self.commands.clone());
        bridge.kits = self.workers.calls();
        let e = &mut bridge.editor;
        if self.workers.running().next().is_some()
            && e.kit_callback_basis().document.0 == 0
            && let Err(problem) = e.synchronize_identities()
        {
            (self.say)(&problem);
        }
        let basis = e.kit_callback_basis();
        let host = self.workers.driver_host(basis);
        e.eval.set_driver_host(basis.document, host);
    }

    /// Turns the kits off, giving each the time to run its `stop()`.
    pub fn stop(mut self, bridge: &mut Bridge) {
        for (id, name) in std::mem::take(&mut self.python) {
            kit_jobs::forget(&id);
            bridge.rendering_kits.remove(&id);
            let job = kit_jobs::stop_job(&id, &name);
            if let Err(why) = render_by_command::run(&mut bridge.editor, &bridge.kits, &job) {
                (self.say)(&format!("Kit {id}: {why}"));
            }
        }
        self.workers.stop_all();
        while !self.workers.all_left() {
            self.turn(bridge);
            std::thread::sleep(STEP);
        }
    }
}
