//! The Python Expression's engine (operandi-core `rig_python.rs`): runs a
//! rig modifier's script on the Python Mesh Op's thread (meshop.rs), with
//! its sandbox, time limit and runtime module (`run_expression` in
//! meshop_runtime.py).
//!
//! `state` snapshots are kept here, apart from the mesh ops' (a piece id
//! and a mesh op id on the same item could be equal), in a
//! `FrameStore` of live Python objects like theirs.
use crate::meshop::{Job, ask, check_in};
use operandi_core::frame_state::{FrameSlot, FrameStore};
use operandi_core::meshop_python::CheckReport;
use operandi_core::rig_python::{ExpressionEngine, ExpressionInput, ExpressionRun};
use pyo3::prelude::*;
use std::sync::{LazyLock, Mutex};

/// About how much memory the kept `state` of every Python Expression may
/// take together (a channel's state is small; a sim can be bigger).
pub(crate) const STATE_BUDGET: usize = 64 * 1024 * 1024;

/// Every Python Expression's `state` after each frame. Only the script
/// thread touches it, with the interpreter held.
static STATES: LazyLock<Mutex<FrameStore<Py<PyAny>>>> =
    LazyLock::new(|| Mutex::new(FrameStore::new(STATE_BUDGET)));

/// (snapshots, estimated bytes) kept now, for tests.
#[cfg(test)]
pub(crate) fn state_stats() -> (usize, usize) {
    STATES.lock().unwrap_or_else(|e| e.into_inner()).stats()
}

type Answer = (
    bool,
    Option<f64>,
    String,
    Option<String>,
    Option<Py<PyAny>>,
    usize,
);

fn run_in(m: &Bound<'_, PyModule>, code: &str, input: &ExpressionInput) -> ExpressionRun {
    let py = m.py();
    let slot = FrameSlot::from_json(&input.state);
    let start: Option<Py<PyAny>> = slot.as_ref().and_then(|slot| {
        let mut states = STATES.lock().unwrap_or_else(|e| e.into_inner());
        states.start(slot).map(|s| s.clone_ref(py))
    });
    let continued = start.is_some();
    let history = (!input.history.is_null()).then(|| input.history.to_string());
    let answer = m
        .call_method1(
            "run_expression",
            (
                code,
                serde_json::Value::Object(input.inputs.clone()).to_string(),
                input.time,
                input.frame,
                input.fps,
                history,
                slot.is_some(),
                start,
            ),
        )
        .and_then(|r| r.extract::<Answer>());
    match answer {
        Ok((true, value, printed, _, kept, bytes)) => {
            if let (Some(slot), Some(kept), true) = (slot, kept, input.keep_state) {
                STATES
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .keep(&slot, kept, bytes);
            }
            ExpressionRun {
                result: Ok(value),
                printed,
                continued,
            }
        }
        Ok((_, _, printed, error, _, _)) => ExpressionRun {
            result: Err(error.unwrap_or_else(|| "the script failed".into())),
            printed,
            continued,
        },
        Err(e) => ExpressionRun {
            result: Err(format!("the Python Expression runtime failed: {e}")),
            printed: String::new(),
            continued,
        },
    }
}

/// The engine core's Python Expressions run on.
pub struct Engine;

impl ExpressionEngine for Engine {
    fn run(&self, code: &str, input: &ExpressionInput) -> ExpressionRun {
        let code = code.to_owned();
        let input = input.clone();
        let asked = ask(|id, reply| Job::Call {
            id,
            work: Box::new(move |m| {
                let _ = reply.send(run_in(m, &code, &input));
            }),
        });
        asked.unwrap_or_else(|e| ExpressionRun {
            result: Err(e),
            printed: String::new(),
            continued: false,
        })
    }
    fn check(&self, code: &str) -> Result<CheckReport, String> {
        let code = code.to_owned();
        ask(|id, reply| Job::Call {
            id,
            work: Box::new(move |m| {
                let _ = reply.send(check_in(m, &code, "expression"));
            }),
        })?
    }
}
