//! Kit Manager activation of one supervised API 4 process per kit.

mod approval;
mod callbacks;
mod driver_host;
mod evaluation;
pub(super) mod jobs;
#[cfg(test)]
mod jobs_tests;
mod live_tools;
mod mesh_positions;
mod surfaces;
mod tool;
mod tool_meshes;

use super::kit_tool_commands;
use super::kit_ui::KitMenu;
use crate::{Operandi, Result, command};
use eframe::egui;
pub(crate) use evaluation::EvaluationPort;
use operandi_core::kit_tool_background::Background;
use operandi_core::kits::kit_contract::KitContract;
use operandi_core::kits::kit_driver_package::{
    CAPABILITY as DRIVER_CAPABILITY, DriverContribution,
};
use operandi_core::kits::kit_folder::KitState;
use operandi_core::kits::kit_items::{KitItemKind, set_worker_item_kinds};
use operandi_core::kits::kit_manifest::check_id;
use operandi_core::kits::kit_meshop_bulk::{Effect, WorkerMeshOp};
use operandi_core::kits::kit_worker_package::{
    ECHO_CAPABILITY, EntryPoint, ITEM_DRAW_CAPABILITY, Interaction, MESH_CAPABILITY, WorkerPackage,
    WorkerStage, is_worker_folder,
};
use operandi_kit_worker::api::capability::{Capability, Catalog};
use operandi_kit_worker::api::fixture::{EvaluationKind, Reply, Request, Target};
use operandi_kit_worker::api::identity::{
    Document, KitGeneration, Revision, Sequence, Snapshot, SnapshotBasis,
};
use operandi_kit_worker::api::interaction::{Input, Modifiers};
use operandi_kit_worker::{Event, WORKER_ARG, Worker, echo, native::NativeKit, serve_kit};
use operandi_kit_worker::{Loaded, Outbox};
use operandi_python::kit_jobs;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, TryRecvError, sync_channel};
use std::time::Duration;
pub(super) use surfaces::widget_surfaces;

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
    surfaces: BTreeMap<String, surfaces::Attached>,
    tool: Option<tool::LiveTool>,
    document: Option<Document>,
    mesh_generations: BTreeSet<KitGeneration>,
    /// The previews its kits' `[[tool]]` tools still work on.
    previews: Background,
    /// Kits turned off whose `stop()` hasn't run yet.
    leaving: Vec<jobs::Leaving>,
}

struct Activation {
    name: String,
    digest: String,
    interaction: Interaction,
    writes_channels: bool,
    contract: Option<KitContract>,
    drivers: Vec<DriverContribution>,
    /// The installed files are checked against the approval, so the parts of the kit
    /// that need no worker (menus, panels, importers...) are on. They stay
    /// on when its worker fails.
    checked: bool,
    state: State,
}

enum State {
    /// Reading the installed files to compare them with the approval.
    Checking(Receiver<Result<WorkerPackage>>),
    /// The kit has no program of its own to run.
    NoWorker,
    Loading(Receiver<Result<WorkerStage>>),
    Starting(Worker),
    Probing(Worker),
    Running(evaluation::Running),
    Failed(String),
}

impl Activation {
    /// A kit with no worker yet, or none any more.
    fn idle(state: State) -> Self {
        Self {
            name: String::new(),
            digest: String::new(),
            interaction: Interaction::default(),
            writes_channels: false,
            contract: None,
            drivers: Vec::new(),
            checked: false,
            state,
        }
    }
}

impl Workers {
    /// Stop kit `id`'s worker and take its item kinds out.
    fn stop(&mut self, id: &str) {
        self.retire(id);
        set_worker_item_kinds(id, Vec::new());
    }

    /// Whether a kit's files are still being compared with its approval.
    #[cfg(test)]
    pub(super) fn checking(&self) -> bool {
        self.kits
            .values()
            .any(|kit| matches!(kit.state, State::Checking(_)))
    }

    /// The kits whose installed files may run (`KitState::checked`).
    pub(super) fn checked(&self) -> BTreeSet<String> {
        self.kits
            .iter()
            .filter(|(_, kit)| kit.checked)
            .map(|(id, _)| id.clone())
            .collect()
    }

    pub(super) fn tool_label(&self, id: &str) -> Option<&str> {
        let activation = self.kits.get(id)?;
        matches!(activation.state, State::Running(..)).then_some(())?;
        activation.interaction.tool.as_deref()
    }

    /// The Kits menu's entries for the running kits' tools that no entry
    /// of `written` starts.
    pub(super) fn tool_menus(&self, written: &[KitMenu]) -> Vec<KitMenu> {
        let running = self
            .kits
            .values()
            .filter(|kit| matches!(kit.state, State::Running(..)));
        running
            .filter_map(|kit| kit.contract.as_ref())
            .flat_map(|contract| kit_tool_commands::menu_entries(contract, written))
            .collect()
    }

    pub(super) fn has_widget(&self, id: &str) -> bool {
        self.surfaces.get(id).is_some_and(|surface| surface.widget)
    }

    pub(crate) fn evaluation(&self, id: &str) -> Option<EvaluationPort> {
        match &self.kits.get(id)?.state {
            State::Running(running) => Some(running.port()),
            _ => None,
        }
    }

    /// Every running kit's port, for item drawings.
    pub(crate) fn draw_ports(&self) -> crate::kits::kit_item_draw::Ports<'static> {
        self.kits
            .iter()
            .filter_map(|(id, kit)| match &kit.state {
                State::Running(running) => Some((
                    id.clone(),
                    Box::new(running.port()) as Box<dyn crate::kits::kit_item_draw::DrawPort>,
                )),
                _ => None,
            })
            .collect()
    }

    pub(crate) fn status(&mut self, id: &str) -> (bool, &str) {
        if self.evaluation(id).is_some() {
            return (true, "Worker on");
        }
        match self.kits.get(id).map(|kit| &kit.state) {
            Some(State::NoWorker) => (true, "On"),
            Some(State::Checking(_)) => (true, "Checking its files…"),
            Some(State::Starting(_) | State::Loading(_) | State::Probing(_)) => {
                (true, "Starting worker…")
            }
            Some(State::Failed(reason)) => (false, reason),
            _ => (false, "Worker off"),
        }
    }

    fn activate(&mut self, package: WorkerPackage) -> Result<String> {
        let id = package.manifest.kit.id.clone();
        let catalog = catalog(&package)?;
        let interaction = package.interaction.clone();
        check_interaction(&interaction, &catalog)?;
        let writes_channels = has(&catalog, "scene.channels.edit");
        if self.kits.get(&id).is_some_and(|kit| {
            kit.digest == package.digest && !matches!(kit.state, State::Failed(_))
        }) {
            return Ok(format!("Kit {id} worker is already enabled"));
        }
        self.retire(&id);
        let digest = package.digest.clone();
        let contract = package.contract().clone();
        let drivers = package.drivers().to_vec();
        // Item kinds join the table now, so items keep their Properties
        // while the worker starts; they draw as boxes until it answers.
        let name = package.manifest.kit.name.clone();
        set_worker_item_kinds(
            &id,
            package
                .items()
                .iter()
                .map(|decl| KitItemKind::new(&id, &name, decl))
                .collect(),
        );
        let (state, message) = if package.entry == EntryPoint::None {
            (State::NoWorker, format!("Kit {id} is on"))
        } else {
            let (send, receive) = sync_channel(1);
            std::thread::Builder::new()
                .name(format!("Kit {id} startup"))
                .spawn(move || {
                    let _ = send.send(package.stage());
                })
                .map_err(|e| e.to_string())?;
            let message = format!("Starting Kit {id} worker");
            (State::Loading(receive), message)
        };
        self.kits.insert(
            id.clone(),
            Activation {
                name,
                digest,
                interaction,
                writes_channels,
                contract: Some(contract),
                drivers,
                checked: true,
                state,
            },
        );
        Ok(message)
    }

    fn mesh_ops_changed(&mut self) -> bool {
        let running: BTreeSet<_> = self
            .kits
            .values()
            .filter_map(|kit| {
                if let State::Running(running) = &kit.state
                    && running.has_mesh_ops()
                {
                    return Some(running.generation);
                }
                None
            })
            .collect();
        let changed = running != self.mesh_generations;
        self.mesh_generations = running;
        changed
    }

    /// One frame of every kit. Returns the kits whose files were read, for
    /// `Operandi::start_checked_workers`.
    pub(crate) fn poll(&mut self, ctx: &egui::Context) -> Vec<(String, Result<WorkerPackage>)> {
        self.poll_leaving();
        let mut checked = Vec::new();
        for (id, kit) in &mut self.kits {
            let mut active = false;
            let next = match &mut kit.state {
                State::Checking(receiver) => {
                    match receiver.try_recv() {
                        Ok(package) => checked.push((id.clone(), package)),
                        Err(TryRecvError::Empty) => {}
                        Err(TryRecvError::Disconnected) => {
                            checked.push((id.clone(), Err("The file check stopped".into())));
                        }
                    }
                    None
                }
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
                    Ok(Some(Event::Reply(_))) => {
                        let contract = kit.contract.as_ref().expect("probed worker has a contract");
                        transition(&mut kit.state, |worker| {
                            match evaluation::Running::new(worker, contract) {
                                Ok(running) => {
                                    if running.abilities.start {
                                        kit_jobs::push(kit_jobs::start_own_job(id, &kit.name));
                                    }
                                    State::Running(running)
                                }
                                Err(error) => State::Failed(error),
                            }
                        })
                    }
                    Ok(Some(_)) => Some(State::Failed("Unexpected worker probe reply".into())),
                    Ok(None) => None,
                    Err(error) => Some(State::Failed(error.to_string())),
                },
                State::Running(running) => match running.poll() {
                    Ok((pending, notices)) => {
                        active = pending;
                        jobs::receive(id, notices);
                        None
                    }
                    Err(error) => Some(State::Failed(error)),
                },
                State::Failed(_) | State::NoWorker => None,
            };
            if let Some(next) = next {
                kit.state = next;
            }
            match kit.state {
                State::Failed(_) | State::NoWorker => {}
                State::Running(..) if active => ctx.request_repaint_after(POLL),
                State::Running(..) => ctx.request_repaint_after(IDLE_POLL),
                _ => ctx.request_repaint_after(POLL),
            }
        }
        checked
    }
}

fn transition(state: &mut State, next: impl FnOnce(Worker) -> State) -> Option<State> {
    match std::mem::replace(state, State::Failed(String::new())) {
        State::Starting(worker) | State::Probing(worker) => Some(next(worker)),
        other => Some(other),
    }
}

impl Operandi {
    /// A contribution becomes live only after the installed worker has passed its probe.
    pub(crate) fn kit_worker_frame(&mut self, ctx: &egui::Context) {
        let checked = self.kit_pythons.workers.poll(ctx);
        self.start_checked_workers(checked);
        if self.kit_pythons.workers.mesh_ops_changed() {
            self.editor.mesh_stack.forget_results();
            self.kit_manager.stale();
            ctx.request_repaint();
        }
        let mut attached = std::mem::take(&mut self.kit_pythons.workers.surfaces);
        let active: Vec<_> = self
            .kit_pythons
            .workers
            .kits
            .iter()
            .filter_map(|(id, activation)| {
                let State::Running(running) = &activation.state else {
                    return None;
                };
                Some((
                    id.clone(),
                    running.generation,
                    activation.interaction.clone(),
                    activation.writes_channels,
                    running.callbacks.port(),
                ))
            })
            .collect();
        let mut changed = false;
        if !active.is_empty()
            && self.editor.kit_callback_basis().document == Document(0)
            && let Err(problem) = self.editor.synchronize_identities()
        {
            self.status = problem;
        }
        let basis = self.editor.kit_callback_basis();
        let document = basis.document;
        let host = driver_host::DriverHost::active(&self.kit_pythons.workers, basis);
        self.editor.eval.set_driver_host(document, host);
        let document_changed = self
            .kit_pythons
            .workers
            .document
            .replace(document)
            .is_some_and(|previous| previous != document);
        if document_changed {
            self.cancel_kit_view_tool();
        }
        let retired: Vec<_> = attached
            .iter()
            .filter(|(id, registered)| {
                document_changed
                    || !active.iter().any(|(active_id, generation, ..)| {
                        active_id == *id && *generation == registered.generation
                    })
            })
            .map(|(id, _)| id.clone())
            .collect();
        for id in retired {
            if let Some(previous) = attached.remove(&id) {
                changed |= previous.widget;
                previous.detach(self, &id);
            }
        }
        for (id, generation, interaction, writes_channels, port) in active {
            if !attached.contains_key(&id) {
                match surfaces::Attached::new(
                    self,
                    &id,
                    &interaction,
                    generation,
                    port,
                    writes_channels,
                ) {
                    Ok(next) => {
                        changed |= next.widget;
                        attached.insert(id.clone(), next);
                    }
                    Err(error) => self.status = error,
                }
            }
        }
        if document_changed && !attached.is_empty() {
            self.editor.kit_scene_loaded();
        }
        for registered in attached.values_mut() {
            if let Err(error) = registered.tick(&mut self.editor) {
                self.status = error;
            }
        }
        self.kit_pythons.workers.surfaces = attached;
        if changed {
            self.sync_kit_palettes();
            self.kit_manager.stale();
        }
        self.kit_item_draw_frame(ctx);
        self.kit_tool_frame(ctx);
    }

    pub(super) fn enable_reviewed_worker(&mut self, id: String, digest: String) {
        let line = format!("operandi.kit.enable id:{id}");
        self.kit_pythons.workers.reviewed = Some((id, digest));
        self.execute(&line);
        self.kit_pythons.workers.reviewed = None;
    }

    /// API 4 grants are tied to the reviewed bytes and kept in `kits.toml`.
    /// The old command implementation retains API 1–3 behaviours.
    pub(super) fn worker_kit_command(&mut self, name: &str, rest: &str) -> Option<Result<String>> {
        if name == "operandi.kit.tool" {
            return Some(self.start_kit_view_tool(rest));
        }
        if name == "operandi.kit.itemDraw" {
            return Some(self.kit_item_draw_query(rest));
        }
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
            self.kit_pythons.workers.stop(id);
            return None;
        }
        if name == "operandi.kit.disable" {
            self.kit_pythons.workers.stop(id);
            let path = paths.kit_state();
            let mut state = KitState::read(&path);
            if state.approved.remove(id).is_some()
                && let Err(error) = state.write(&path)
            {
                return Some(Err(error));
            }
            self.reload_kits();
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
            state.approved.insert(id.into(), package.digest.clone());
            let message = self.kit_pythons.workers.activate(package)?;
            if let Err(error) = state.write(&path) {
                self.kit_pythons.workers.stop(id);
                return Err(error);
            }
            let problems = self.reload_kits();
            Ok(super::kit_commands::with_problems(message, &problems))
        });
        Some(result)
    }

    fn start_kit_view_tool(&mut self, rest: &str) -> Result<String> {
        let tokens = command::tokens(rest)?;
        let args = operandi_core::command_args::bind("operandi.kit.tool", &tokens, &["id"])?;
        let id = args[0].ok_or("Select a kit tool")?;
        let activation = self.kit_pythons.workers.kits.get(id).ok_or("Kit is off")?;
        let State::Running(running) = &activation.state else {
            return Err("Kit is off".into());
        };
        let label = activation
            .interaction
            .tool
            .as_ref()
            .ok_or("Kit has no viewport tool")?
            .clone();
        let port = running.callbacks.port();
        let grant = surfaces::grant(running.generation, activation.writes_channels);
        if self
            .kit_pythons
            .workers
            .tool
            .as_ref()
            .is_some_and(|tool| tool.belongs_to(id))
        {
            self.cancel_kit_view_tool();
            return Ok(format!("{label} dropped"));
        }
        if self.editor.session.has_active_task() {
            return Err("Drop the active tool before opening a kit tool".into());
        }
        self.cancel_kit_view_tool();
        self.editor.synchronize_identities()?;
        self.kit_pythons.workers.tool =
            Some(tool::LiveTool::new(self, id.to_owned(), port, grant)?);
        Ok(format!("{label}: click or drag on an editable mesh"))
    }

    /// Reload: start every worker again with the files the kit has now, if
    /// they are allowed.
    fn restart_worker_kits(&mut self) {
        let kits = self.environment.paths().kits();
        let state = KitState::read(&self.environment.paths().kit_state());
        let ids: Vec<String> = self.kit_pythons.workers.kits.keys().cloned().collect();
        for id in ids {
            let package = approval::read_allowed(&kits, &id, &state);
            self.start_worker_or_say_why(&id, package);
        }
    }
}

fn start(stage: WorkerStage) -> Result<Worker> {
    let exe = worker_program().map_err(|e| e.to_string())?;
    let mut command = Command::new(exe);
    command.arg(WORKER_ARG).arg(stage.directory());
    let mut worker =
        Worker::spawn_waking(&mut command, STARTUP, kit_jobs::wake).map_err(|e| e.to_string())?;
    worker.keep_alive(stage);
    Ok(worker)
}

/// Operandi itself is every kit's program (`run_child_if_requested`).
fn worker_program() -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    // A test program isn't Operandi: `target/debug/deps/..` beside the app.
    #[cfg(test)]
    if let Some(app) = jobs_tests::app_program(&exe) {
        return Ok(app);
    }
    Ok(exe)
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
    let result = serve_kit(io::stdin().lock(), io::stdout(), |outbox| {
        let folder = std::env::args_os()
            .nth(2)
            .ok_or("Worker needs its staged kit folder")?;
        initialize(&PathBuf::from(folder), outbox)
    });
    std::process::exit(i32::from(result.is_err()));
}

fn initialize(stage: &Path, outbox: &Outbox) -> Result<Loaded> {
    let root = stage.join("kit");
    let package = WorkerPackage::read(&root)?;
    let catalog = catalog(&package)?;
    let evaluations: Vec<_> = package
        .contract()
        .meshops
        .iter()
        .map(|op| (evaluation_of(op), op.callback()))
        .chain(
            package
                .contract()
                .tools
                .iter()
                .map(|tool| (EvaluationKind::Mesh, tool.evaluate.as_str())),
        )
        .chain(
            package
                .drivers()
                .iter()
                .map(|driver| (EvaluationKind::ChannelDriver, driver.callback.as_str())),
        )
        .chain(
            package
                .items()
                .iter()
                .filter_map(|item| Some((EvaluationKind::ItemDraw, item.draw.as_deref()?))),
        )
        .collect();
    let commands: Vec<_> = package
        .manifest
        .commands
        .iter()
        .filter_map(|command| command.callback.as_deref())
        .collect();
    match &package.entry {
        EntryPoint::None => Err("This kit has no worker".into()),
        EntryPoint::Echo => Ok(callbacks_only(|request, packet| {
            echo(request).map(|reply| (reply, packet))
        })),
        EntryPoint::Python { path, tag } => {
            let source = package.bytes(path).ok_or("Missing Python entry")?;
            let binding = operandi_python::kit_worker::Binding {
                id: &package.manifest.kit.id,
                name: &package.manifest.kit.name,
                root: &root,
                dependencies: &stage.join("deps"),
                path,
                tag,
                source,
                catalog: &catalog,
                evaluations: &evaluations,
                commands: &commands,
                wheels: &package.dependencies().collect::<Vec<_>>(),
            };
            operandi_python::kit_worker::load(binding, outbox)
        }
        EntryPoint::Native { path } => {
            // SAFETY: this child loads the reviewed local kit with the published API 4 ABI.
            let mut library = unsafe { NativeKit::open(&root.join(path), catalog) }?;
            library.position_callbacks(evaluations.iter().map(|(_, name)| *name))?;
            Ok(callbacks_only(move |request, packet| {
                if matches!(request.target, Target::Evaluate { .. }) {
                    return library.mesh_positions(request, packet);
                }
                echo(request).map(|reply| (reply, packet))
            }))
        }
    }
}

fn evaluation_of(op: &WorkerMeshOp) -> EvaluationKind {
    match op.effect() {
        Effect::Positions => EvaluationKind::MeshPositions,
        Effect::Mesh => EvaluationKind::Mesh,
    }
}

/// A kit whose program only answers callbacks.
fn callbacks_only(
    callback: impl FnMut(Request, Vec<u8>) -> Result<(Reply, Vec<u8>)> + 'static,
) -> Loaded {
    Loaded {
        callback: Box::new(callback),
        jobs: None,
        start: false,
        stop: false,
    }
}

fn catalog(package: &WorkerPackage) -> Result<Catalog> {
    let mut offered = Catalog::new();
    let mut offer = |name: &str| {
        offered.insert(
            name.parse().expect("built-in capability"),
            Capability::default(),
        );
    };
    offer(ECHO_CAPABILITY);
    if !matches!(package.entry, EntryPoint::None | EntryPoint::Echo) {
        offer("mesh.positions@1");
    }
    if matches!(package.entry, EntryPoint::Python { .. }) {
        for name in [
            "tool.input@1",
            "ui.widget@1",
            "scene.events@1",
            "scene.channels.edit@1",
            DRIVER_CAPABILITY,
            ITEM_DRAW_CAPABILITY,
            MESH_CAPABILITY,
        ] {
            offer(name);
        }
    }
    let catalog = package.negotiate(&offered)?;
    let effects = || package.contract().meshops.iter().map(WorkerMeshOp::effect);
    if effects().any(|e| e == Effect::Positions) && !has(&catalog, "mesh.positions") {
        return Err("Mesh Stack contributions need mesh.positions@1".into());
    }
    // The table says it all; only a program that can't do it is refused.
    if effects().any(|e| e == Effect::Mesh) && !matches!(package.entry, EntryPoint::Python { .. }) {
        return Err("Mesh operations with effect = \"mesh\" need a Python entry".into());
    }
    if !package.drivers().is_empty() && !has(&catalog, "scene.channels.driver") {
        return Err(format!(
            "Channel driver declarations need {DRIVER_CAPABILITY}"
        ));
    }
    if package.items().iter().any(|item| item.draw.is_some()) && !has(&catalog, "item.draw") {
        return Err(format!("Item drawings need {ITEM_DRAW_CAPABILITY}"));
    }
    Ok(catalog)
}

fn has(catalog: &Catalog, name: &str) -> bool {
    operandi_kit_worker::api::capability::query(catalog, name, 1).is_some()
}

pub(super) fn interaction_review(package: &WorkerPackage) -> Result<Vec<String>> {
    let catalog = catalog(package)?;
    let declared = &package.interaction;
    check_interaction(declared, &catalog)?;
    let mut details = Vec::new();
    if let Some(tool) = &declared.tool {
        details.push(format!("Viewport tool: {tool}"));
    }
    if let Some(widget) = &declared.widget {
        details.push(format!("Panel and layout view: {widget}"));
    }
    if declared.events {
        details.push("Receives document events while enabled.".into());
    }
    if has(&catalog, "scene.channels.edit") {
        details.push("Can propose built-in item channel edits through its callbacks.".into());
    }
    for driver in package.drivers() {
        details.push(format!("Channel driver: {}", driver.label));
    }
    for op in &package.contract().meshops {
        let returns = match op.effect() {
            Effect::Positions => "position",
            Effect::Mesh => "whole mesh",
        };
        details.push(format!("Mesh Stack {returns} callback: {}", op.callback()));
    }
    for tool in &package.contract().tools {
        details.push(format!("Modeling tool: {}", tool.label));
    }
    for item in package.items() {
        details.push(match &item.draw {
            Some(callback) => format!("Item kind: {} (draws itself: {callback})", item.label),
            None => format!("Item kind: {}", item.label),
        });
    }
    Ok(details)
}

fn check_interaction(interaction: &Interaction, catalog: &Catalog) -> Result<()> {
    for (declared, name) in [
        (interaction.tool.is_some(), "tool.input"),
        (interaction.widget.is_some(), "ui.widget"),
        (interaction.events, "scene.events"),
    ] {
        if declared && !has(catalog, name) {
            return Err(format!("Kit interaction needs the {name}@1 capability"));
        }
    }
    Ok(())
}
