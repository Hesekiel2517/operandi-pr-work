//! Kit Manager activation of one supervised API 4 process per kit.

use crate::{Operandi, Result, command};
use eframe::egui;
use operandi_core::kits::kit_folder::KitState;
use operandi_core::kits::kit_manifest::check_id;
use operandi_core::kits::kit_worker_package::{
    ECHO_CAPABILITY, EntryPoint, WorkerPackage, WorkerStage, is_worker_folder,
};
use operandi_kit_worker::api::capability::{Capability, Catalog};
use operandi_kit_worker::api::fixture::{Request, Target};
use operandi_kit_worker::api::identity::{Document, Revision, Sequence, Snapshot, SnapshotBasis};
use operandi_kit_worker::api::interaction::{Input, Modifiers};
use operandi_kit_worker::{Event, WORKER_ARG, Worker, echo, native::NativeKit, serve_bulk};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, TryRecvError, sync_channel};
use std::time::Duration;

/// Startup includes the runtime and the kit's top-level imports.
const STARTUP: Duration = Duration::from_secs(5);
/// The enable probe uses the brief's final interactive reply deadline.
const PROBE: Duration = Duration::from_millis(250);
/// Poll while there is a startup or probe to display in Kit Manager.
const POLL: Duration = Duration::from_millis(16);
const IDLE_POLL: Duration = Duration::from_millis(100);

#[derive(Default)]
pub(crate) struct Workers {
    kits: BTreeMap<String, Activation>,
    reviewed: Option<(String, String)>,
}

struct Activation {
    digest: String,
    state: State,
}

enum State {
    Loading(Receiver<Result<WorkerStage>>),
    Starting(Worker),
    Probing(Worker),
    Running(Worker),
    Failed(String),
}

impl Workers {
    /// The callback adapter owns submission and polling for this worker.
    /// Kit Manager only checks the connection while no request is in flight.
    pub(crate) fn running(&mut self, id: &str) -> Option<&mut Worker> {
        match &mut self.kits.get_mut(id)?.state {
            State::Running(worker) => Some(worker),
            _ => None,
        }
    }

    pub(crate) fn status(&mut self, id: &str) -> (bool, &str) {
        if self.running(id).is_some() {
            return (true, "Worker on");
        }
        match self.kits.get(id).map(|kit| &kit.state) {
            Some(State::Starting(_) | State::Loading(_) | State::Probing(_)) => {
                (true, "Starting worker…")
            }
            Some(State::Failed(reason)) => (false, reason),
            _ => (false, "Worker off"),
        }
    }

    fn activate(&mut self, package: WorkerPackage) -> Result<String> {
        let id = package.manifest.kit.id.clone();
        if self.kits.get(&id).is_some_and(|kit| {
            kit.digest == package.digest && !matches!(kit.state, State::Failed(_))
        }) {
            return Ok(format!("Kit {id} worker is already enabled"));
        }
        let digest = package.digest.clone();
        let (send, receive) = sync_channel(1);
        std::thread::Builder::new()
            .name(format!("Kit {id} startup"))
            .spawn(move || {
                let _ = send.send(package.stage());
            })
            .map_err(|e| e.to_string())?;
        self.kits.insert(
            id.clone(),
            Activation {
                digest,
                state: State::Loading(receive),
            },
        );
        Ok(format!("Starting Kit {id} worker"))
    }

    pub(crate) fn poll(&mut self, ctx: &egui::Context) {
        for kit in self.kits.values_mut() {
            let next = match &mut kit.state {
                State::Loading(receiver) => match receiver.try_recv() {
                    Ok(Ok(stage)) => Some(match start(stage) {
                        Ok(worker) => State::Starting(worker),
                        Err(error) => State::Failed(error),
                    }),
                    Ok(Err(error)) => Some(State::Failed(error)),
                    Err(TryRecvError::Empty) => None,
                    Err(TryRecvError::Disconnected) => {
                        Some(State::Failed("Worker startup stopped".into()))
                    }
                },
                State::Starting(worker) => match worker.poll(None) {
                    Ok(Some(Event::Ready)) => {
                        let probe = probe(worker);
                        match worker.submit(probe, PROBE) {
                            Ok(()) => transition(&mut kit.state, State::Probing),
                            Err(error) => Some(State::Failed(error.to_string())),
                        }
                    }
                    Ok(_) => None,
                    Err(error) => Some(State::Failed(error.to_string())),
                },
                State::Probing(worker) => match worker.poll(Some(probe_basis())) {
                    Ok(Some(Event::Reply(_))) => transition(&mut kit.state, State::Running),
                    Ok(Some(_)) => Some(State::Failed("Unexpected worker probe reply".into())),
                    Ok(None) => None,
                    Err(error) => Some(State::Failed(error.to_string())),
                },
                State::Running(worker) => worker
                    .poll_idle()
                    .err()
                    .map(|error| State::Failed(error.to_string())),
                State::Failed(_) => None,
            };
            if let Some(next) = next {
                kit.state = next;
            }
            match kit.state {
                State::Failed(_) => {}
                State::Running(_) => ctx.request_repaint_after(IDLE_POLL),
                _ => ctx.request_repaint_after(POLL),
            }
        }
    }
}

fn transition(state: &mut State, next: fn(Worker) -> State) -> Option<State> {
    match std::mem::replace(state, State::Failed(String::new())) {
        State::Starting(worker) | State::Probing(worker) => Some(next(worker)),
        other => Some(other),
    }
}

impl Operandi {
    pub(super) fn enable_reviewed_worker(&mut self, id: String, digest: String) {
        let line = format!("operandi.kit.enable id:{id}");
        self.kit_pythons.workers.reviewed = Some((id, digest));
        self.execute(&line);
        self.kit_pythons.workers.reviewed = None;
    }

    /// API 4 grants are tied to the reviewed bytes and live in this session.
    /// The old command implementation retains API 1–3 behaviours.
    pub(super) fn worker_kit_command(&mut self, name: &str, rest: &str) -> Option<Result<String>> {
        if name == "operandi.kit.reload" {
            self.restart_worker_kits();
            return None;
        }
        if !matches!(
            name,
            "operandi.kit.enable" | "operandi.kit.disable" | "operandi.kit.remove"
        ) {
            return None;
        }
        let tokens = command::tokens(rest).ok()?;
        let args = operandi_core::command_args::bind(name, &tokens, &["id"]).ok()?;
        let id = args[0]?;
        check_id(id).ok()?;
        let paths = self.environment.paths();
        let folder = paths.kits().join(id);
        let known = self.kit_pythons.workers.kits.contains_key(id);
        if !known && !is_worker_folder(&folder) {
            return None;
        }
        if name == "operandi.kit.remove" {
            self.kit_pythons.workers.kits.remove(id);
            return None;
        }
        if name == "operandi.kit.disable" {
            self.kit_pythons.workers.kits.remove(id);
            return Some(Ok(format!("Kit {id} worker is off")));
        }
        let grant = self.kit_pythons.workers.reviewed.take();
        let result = WorkerPackage::read(&folder).and_then(|package| {
            if package.manifest.kit.id != id {
                return Err(format!(
                    "Kit folder must be named {}",
                    package.manifest.kit.id
                ));
            }
            if !grant.is_some_and(|(kit, digest)| kit == id && digest == package.digest) {
                return Err(format!(
                    "Review Kit {id} in Kit Manager and confirm its installed digest"
                ));
            }
            // Remove a legacy grant for the same ID. Legacy code is never started by this grant.
            let path = self.environment.paths().kit_state();
            let mut state = KitState::read(&path);
            state.enabled.remove(id);
            state.known.insert(id.into());
            state.write(&path)?;
            self.reload_kits();
            self.kit_pythons.workers.activate(package)
        });
        Some(result)
    }

    pub(super) fn reconcile_worker_kits(&mut self) {
        let kits = self.environment.paths().kits();
        for (id, activation) in &mut self.kit_pythons.workers.kits {
            if !WorkerPackage::read(&kits.join(id))
                .is_ok_and(|package| package.digest == activation.digest)
            {
                activation.state = State::Failed(
                    "Kit files changed. Review the kit before enabling it again".into(),
                );
            }
        }
    }

    fn restart_worker_kits(&mut self) {
        let mut old = std::mem::take(&mut self.kit_pythons.workers.kits);
        for (id, kit) in &mut old {
            kit.state = State::Failed("Reloading worker".into());
            let result = WorkerPackage::read(&self.environment.paths().kits().join(id)).and_then(
                |package| {
                    if package.digest != kit.digest || package.manifest.kit.id != *id {
                        return Err(
                            "Kit files changed. Review the kit before enabling it again".into()
                        );
                    }
                    self.kit_pythons.workers.activate(package)
                },
            );
            if let Err(error) = result {
                self.kit_pythons.workers.kits.insert(
                    id.clone(),
                    Activation {
                        digest: kit.digest.clone(),
                        state: State::Failed(error),
                    },
                );
            }
        }
    }
}

fn start(stage: WorkerStage) -> Result<Worker> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut command = Command::new(exe);
    command.arg(WORKER_ARG).arg(stage.directory());
    let mut worker = Worker::spawn(&mut command, STARTUP).map_err(|e| e.to_string())?;
    worker.keep_alive(stage);
    Ok(worker)
}

fn probe_basis() -> SnapshotBasis {
    SnapshotBasis {
        document: Document(0),
        snapshot: Snapshot(0),
        revision: Revision(0),
    }
}

fn probe(worker: &Worker) -> Request {
    Request {
        stamp: operandi_kit_worker::api::identity::RequestStamp {
            generation: worker.generation(),
            document: Document(0),
            sequence: Sequence(0),
        },
        basis: probe_basis(),
        target: Target::Echo,
        modifiers: Modifiers::default(),
        input: Input::Text {
            text: "Operandi".into(),
        },
    }
}

pub(crate) fn run_child_if_requested(args: &[String]) {
    if args.first().map(String::as_str) != Some(WORKER_ARG) {
        return;
    }
    let result = serve_bulk(io::stdin().lock(), io::stdout().lock(), || {
        let folder = std::env::args_os()
            .nth(2)
            .ok_or("Worker needs its staged kit folder")?;
        initialize(&PathBuf::from(folder))
    });
    std::process::exit(i32::from(result.is_err()));
}

fn initialize(stage: &Path) -> Result<operandi_python::kit_worker::Callback> {
    let root = stage.join("kit");
    let package = WorkerPackage::read(&root)?;
    let offered: Catalog = [(
        ECHO_CAPABILITY.parse().expect("valid echo capability"),
        Capability::default(),
    )]
    .into();
    let catalog = package.negotiate(&offered)?;
    match &package.entry {
        EntryPoint::Echo => Ok(Box::new(|request, packet| {
            echo(request).map(|reply| (reply, packet))
        })),
        EntryPoint::Python { path, tag } => {
            let source = package.bytes(path).ok_or("Missing Python entry")?;
            operandi_python::kit_worker::load(operandi_python::kit_worker::Binding {
                root: &root,
                dependencies: &stage.join("deps"),
                path,
                tag,
                source,
                catalog: &catalog,
                wheels: &package.dependencies().collect::<Vec<_>>(),
            })
        }
        EntryPoint::Native { path } => {
            // SAFETY: this child loads the reviewed local kit with the published API 4 ABI.
            let library = unsafe { NativeKit::open(&root.join(path), catalog) }?;
            Ok(Box::new(move |request, packet| {
                let _keep_open = &library;
                echo(request).map(|reply| (reply, packet))
            }))
        }
    }
}
