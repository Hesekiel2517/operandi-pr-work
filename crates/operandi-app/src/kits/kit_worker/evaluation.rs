//! Evaluation calls share the supervised process and ordering of kit UI callbacks.
use super::callbacks::{CALLBACK_DEADLINE, CallbackHost, CallbackPort};
use operandi_core::kits::{
    kit_contract::KitContract,
    kit_meshop_bulk::{MeshCall, Runners, WorkerMeshOps},
};
use operandi_kit_api::{
    fixture::{EvaluationKind, Reply, Request, Target},
    identity::{Document, KitGeneration, RequestStamp, Revision, Snapshot, SnapshotBasis},
    interaction::{Input, Modifiers},
    value::Value,
};
use operandi_kit_worker::{Abilities, Jobs, Notice, Worker, pages::PageRead};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, TryLockError, Weak};
use std::time::Duration;

pub(super) struct Running {
    // Unregister operations before the worker connection is released.
    mesh_ops: Option<WorkerMeshOps>,
    worker: Arc<Mutex<Worker>>,
    pub(super) callbacks: CallbackHost,
    pub(super) generation: KitGeneration,
    active: Arc<AtomicBool>,
    jobs: Jobs,
    pub(super) abilities: Abilities,
}

#[derive(Clone)]
pub(crate) struct EvaluationPort {
    worker: Weak<Mutex<Worker>>,
    callbacks: CallbackPort,
    generation: KitGeneration,
    active: Arc<AtomicBool>,
}

impl Running {
    pub(super) fn new(worker: Worker, contract: &KitContract) -> Result<Self, String> {
        let generation = worker.generation();
        let mut running = Self {
            mesh_ops: None,
            jobs: worker.jobs(),
            abilities: worker.abilities(),
            worker: Arc::new(Mutex::new(worker)),
            callbacks: CallbackHost::default(),
            generation,
            active: Arc::new(AtomicBool::new(true)),
        };
        if !contract.meshops.is_empty() {
            let (positions, mesh) = (running.port(), running.port());
            let runners = Runners {
                positions: Box::new(move |call| super::mesh_positions::run(&positions, call)),
                mesh: Box::new(move |call| whole_mesh(&mesh, call)),
            };
            running.mesh_ops = Some(WorkerMeshOps::register_all(contract, runners)?);
        }
        Ok(running)
    }

    pub(super) fn port(&self) -> EvaluationPort {
        EvaluationPort {
            worker: Arc::downgrade(&self.worker),
            callbacks: self.callbacks.port(),
            generation: self.generation,
            active: self.active.clone(),
        }
    }

    pub(super) fn has_mesh_ops(&self) -> bool {
        self.mesh_ops.is_some()
    }

    pub(super) fn jobs(&self) -> Jobs {
        self.jobs.clone()
    }

    /// The process alone, for a kit that is going (jobs.rs).
    pub(super) fn worker(&self) -> Arc<Mutex<Worker>> {
        self.worker.clone()
    }

    /// Whether callbacks wait, and what the kit sent by itself.
    pub(super) fn poll(&self) -> Result<(bool, Vec<Notice>), String> {
        match self.worker.try_lock() {
            Ok(mut worker) => {
                let waiting = self.callbacks.poll(&mut worker)?;
                Ok((waiting, worker.take_notices()))
            }
            Err(TryLockError::WouldBlock) => Ok((true, Vec::new())),
            Err(TryLockError::Poisoned(_)) => Err("Kit worker is unavailable".into()),
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.active.store(false, Ordering::Release);
    }
}

impl EvaluationPort {
    pub(crate) fn is_live(&self) -> bool {
        self.active.load(Ordering::Acquire) && self.worker.strong_count() != 0
    }

    pub(crate) fn generation(&self) -> KitGeneration {
        self.generation
    }

    pub(crate) fn run(
        &self,
        kind: EvaluationKind,
        callback: &str,
        basis: Option<SnapshotBasis>,
        arguments: serde_json::Value,
        bytes: Vec<u8>,
    ) -> Result<(Vec<Value>, Option<PageRead>), String> {
        let (reply, bytes) = self.run_reply(kind, callback, basis, arguments, bytes)?;
        let Reply::Evaluated { values, .. } = reply else {
            return Err("Unexpected kit evaluation reply".into());
        };
        Ok((values, bytes))
    }

    /// `run` for any evaluation kind: the whole reply. Waits for it, so
    /// never call it while painting (item drawings use `submit`).
    pub(crate) fn run_reply(
        &self,
        kind: EvaluationKind,
        callback: &str,
        basis: Option<SnapshotBasis>,
        arguments: serde_json::Value,
        bytes: Vec<u8>,
    ) -> Result<(Reply, Option<PageRead>), String> {
        let worker = self.worker.upgrade().ok_or("Kit worker is off")?;
        let stamp = self.submit(kind, callback, basis, arguments, bytes)?;
        let host = self.callbacks.host()?;
        let result = wait_for_reply(&worker, &host, &self.callbacks, stamp);
        if result.is_err() {
            self.callbacks.cancel_stamp(stamp);
        }
        if !self.active.load(Ordering::Acquire) {
            return Err("Kit worker stopped during evaluation".into());
        }
        result
    }

    /// Queue an evaluation without waiting. The app's worker poll sends it;
    /// [`Self::reply`] collects the answer on a later frame.
    pub(crate) fn submit(
        &self,
        kind: EvaluationKind,
        callback: &str,
        basis: Option<SnapshotBasis>,
        arguments: serde_json::Value,
        bytes: Vec<u8>,
    ) -> Result<RequestStamp, String> {
        if !self.active.load(Ordering::Acquire) || self.worker.strong_count() == 0 {
            return Err("Kit worker is off".into());
        }
        let sequence = self.callbacks.sequence()?;
        let basis = basis.unwrap_or(SnapshotBasis {
            document: Document(0),
            snapshot: Snapshot(sequence.0),
            revision: Revision(0),
        });
        let stamp = RequestStamp {
            generation: self.generation(),
            document: basis.document,
            sequence,
        };
        let patience = patience(kind, bytes.len());
        self.callbacks.send_bulk(
            Request {
                stamp,
                basis,
                target: Target::Evaluate {
                    callback: callback.to_owned(),
                    kind,
                },
                input: Input::Evaluate { arguments },
                modifiers: Modifiers::default(),
            },
            bytes,
            patience,
        )?;
        Ok(stamp)
    }

    /// The answer to a submitted evaluation, once it has come.
    pub(crate) fn reply(&self, stamp: RequestStamp) -> Result<Option<Reply>, String> {
        Ok(self
            .callbacks
            .reply_packet(stamp)?
            .map(|(response, _)| response.body))
    }

    /// Drop a submitted evaluation whose answer is no longer wanted.
    pub(crate) fn cancel(&self, stamp: RequestStamp) {
        self.callbacks.cancel_stamp(stamp);
    }
}

/// How long an evaluation may take. A whole mesh gets what a Python Mesh Op
/// gets, and more for a big one: a step that is slow for its size is stopped,
/// a big scene isn't.
fn patience(kind: EvaluationKind, bytes: usize) -> Duration {
    const MESH: Duration = Duration::from_secs(10);
    const BYTES_PER_SECOND: usize = 4 * 1024 * 1024;
    if kind == EvaluationKind::Mesh {
        MESH + Duration::from_secs((bytes / BYTES_PER_SECOND) as u64)
    } else {
        CALLBACK_DEADLINE
    }
}

/// Runs a step that returns a whole mesh.
fn whole_mesh(port: &EvaluationPort, call: MeshCall<'_>) -> Result<Box<dyn AsRef<[u8]>>, String> {
    let arguments = serde_json::json!({ "values": call.values, "seconds": call.time });
    let (values, bytes) = port.run(
        EvaluationKind::Mesh,
        call.callback,
        None,
        arguments,
        call.packet,
    )?;
    if !values.is_empty() {
        return Err("A Mesh Stack callback returned channel values".into());
    }
    let bytes = bytes.ok_or("The Mesh Stack callback returned no mesh")?;
    Ok(Box::new(bytes))
}

fn wait_for_reply(
    worker: &Mutex<Worker>,
    host: &CallbackHost,
    port: &CallbackPort,
    stamp: RequestStamp,
) -> Result<(Reply, Option<PageRead>), String> {
    // The worker reader owns waiting on the pipe. Poll only while this
    // synchronous evaluation needs its batch and yield between polls.
    const POLL: Duration = Duration::from_millis(1);
    loop {
        if let Some((reply, bytes)) = port.reply_packet(stamp)? {
            return Ok((reply.body, bytes));
        }
        if port.expired(stamp)? {
            return Err("Kit evaluation timed out".into());
        }
        {
            let mut worker = worker.lock().map_err(|_| "Kit worker is unavailable")?;
            host.poll(&mut worker)?;
        }
        std::thread::sleep(POLL);
    }
}
