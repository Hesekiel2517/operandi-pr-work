//! Evaluation calls share the supervised process and ordering of kit UI callbacks.
use super::callbacks::{CALLBACK_DEADLINE, CallbackHost, CallbackPort};
use operandi_core::kits::{kit_contract::KitContract, kit_meshop_bulk::WorkerMeshOps};
use operandi_kit_api::{
    fixture::{EvaluationKind, Reply, Request, Target},
    identity::{Document, KitGeneration, RequestStamp, Revision, Snapshot, SnapshotBasis},
    interaction::{Input, Modifiers},
    value::Value,
};
use operandi_kit_worker::{Worker, pages::PageRead};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

pub(super) struct Running {
    // Unregister operations before the worker connection is released.
    mesh_ops: Option<WorkerMeshOps>,
    worker: Arc<Mutex<Worker>>,
    pub(super) callbacks: CallbackHost,
    pub(super) generation: KitGeneration,
}

#[derive(Clone)]
pub(crate) struct EvaluationPort {
    worker: Weak<Mutex<Worker>>,
    callbacks: CallbackPort,
    generation: KitGeneration,
}

impl Running {
    pub(super) fn new(worker: Worker, contract: &KitContract) -> Result<Self, String> {
        let generation = worker.generation();
        let mut running = Self {
            mesh_ops: None,
            worker: Arc::new(Mutex::new(worker)),
            callbacks: CallbackHost::default(),
            generation,
        };
        if !contract.meshops.is_empty() {
            let port = running.port();
            running.mesh_ops = Some(WorkerMeshOps::register(
                contract,
                Box::new(move |call| super::mesh_positions::run(&port, call)),
            )?);
        }
        Ok(running)
    }

    pub(super) fn port(&self) -> EvaluationPort {
        EvaluationPort {
            worker: Arc::downgrade(&self.worker),
            callbacks: self.callbacks.port(),
            generation: self.generation,
        }
    }

    pub(super) fn poll(&self) -> Result<bool, String> {
        let mut worker = self
            .worker
            .lock()
            .map_err(|_| "Kit worker is unavailable")?;
        self.callbacks.poll(&mut worker)
    }
}

impl EvaluationPort {
    pub(super) fn is_live(&self) -> bool {
        self.worker.strong_count() != 0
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
        let worker = self.worker.upgrade().ok_or("Kit worker is off")?;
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
        let expires = Instant::now() + CALLBACK_DEADLINE;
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
            expires,
        )?;
        let host = self.callbacks.host()?;
        let result = wait_for_reply(&worker, &host, &self.callbacks, stamp, expires);
        if result.is_err() {
            self.callbacks.cancel_stamp(stamp);
        }
        result
    }
}

fn wait_for_reply(
    worker: &Mutex<Worker>,
    host: &CallbackHost,
    port: &CallbackPort,
    stamp: RequestStamp,
    expires: Instant,
) -> Result<(Vec<Value>, Option<PageRead>), String> {
    // The worker reader owns waiting on the pipe. Poll only while this
    // synchronous evaluation needs its batch and yield between polls.
    const POLL: Duration = Duration::from_millis(1);
    loop {
        if let Some((reply, bytes)) = port.reply_packet(stamp)? {
            let Reply::Evaluated { values, .. } = reply.body else {
                return Err("Unexpected kit evaluation reply".into());
            };
            return Ok((values, bytes));
        }
        if Instant::now() >= expires {
            return Err("Kit evaluation timed out".into());
        }
        {
            let mut worker = worker.lock().map_err(|_| "Kit worker is unavailable")?;
            host.poll(&mut worker)?;
        }
        std::thread::sleep(POLL);
    }
}
