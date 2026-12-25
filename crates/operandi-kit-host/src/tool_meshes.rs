//! The meshes a kit's tools work on, as its worker has them.
//!
//! While a live tool's values change its mesh doesn't, so the worker gets
//! it once and keeps it until Operandi says it is done with it.
use crate::evaluation::EvaluationPort;
use operandi_core::kit_tools::{Call, Input};
use serde_json::json;
use std::sync::{Mutex, MutexGuard, PoisonError, Weak};

pub(crate) struct ToolMeshes {
    port: EvaluationPort,
    sent: Mutex<Vec<Sent>>,
}

/// A mesh the worker has.
struct Sent {
    basis: u64,
    /// Gone once no preview needs it any more.
    input: Weak<Input>,
    /// Its packet's size, which says how long the kit may take.
    size: usize,
    /// Any function of the kit, to say that the mesh can go.
    callback: String,
}

impl ToolMeshes {
    pub(crate) fn new(port: EvaluationPort) -> Self {
        Self {
            port,
            sent: Mutex::default(),
        }
    }

    fn sent(&self) -> MutexGuard<'_, Vec<Sent>> {
        self.sent.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Runs the tool's function and waits for its mesh.
    pub(crate) fn run(&self, call: &Call) -> Result<Box<dyn AsRef<[u8]>>, String> {
        let basis = call.input.basis;
        let known = self
            .sent()
            .iter()
            .find(|sent| sent.basis == basis)
            .map(|sent| sent.size);
        let (packet, size) = match known {
            Some(size) => (Vec::new(), size),
            None => {
                let packet = call.input.packet()?;
                let size = packet.len();
                (packet, size)
            }
        };
        let arguments = json!({
            "values": call.values,
            "seconds": call.time,
            "tool": { "input": basis, "context": call.context },
        });
        let made = self
            .port
            .run_mesh(&call.callback, arguments, packet, size)?;
        if known.is_none() {
            self.sent().push(Sent {
                basis,
                input: std::sync::Arc::downgrade(&call.input),
                size,
                callback: call.callback.clone(),
            });
        }
        Ok(Box::new(made))
    }

    /// Lets the worker drop what no preview needs. Never waits.
    pub(crate) fn release(&self) {
        let mut sent = self.sent();
        let done: Vec<Sent> = sent
            .extract_if(.., |sent| sent.input.strong_count() == 0)
            .collect();
        drop(sent);
        if let Some(any) = done.first() {
            let numbers: Vec<u64> = done.iter().map(|sent| sent.basis).collect();
            self.port
                .tell(&any.callback, json!({ "tool": { "forget": numbers } }));
        }
    }
}
