//! Python Expression (`mod.python`): a rig modifier whose output a Python
//! script computes from its inputs and the time, and that can look back
//! over earlier frames (`history`) and carry values from one frame to the
//! next (`state`), so a channel can spring, lag or settle.
//!
//! The idea comes from PyExpress, the Python channel modifier in pyMop's
//! `py_nodes/py_express` (Copyright (c) 2020 ShawnFrueh, MIT; see
//! docs/DEPENDENCIES.md): a script reads channels and writes channels.
//! It is rebuilt here on Operandi's own rig: the piece is a modifier like
//! the Expression one (wired inputs `in.<name>` = item:channel, its output
//! `driven` on its item, evaluated in the rig's channel stage in
//! dependency order), and its script runs on the Python Mesh Op's engine,
//! sandbox and approval gate (meshop_python.rs). No Modo code is used.
//!
//! The script, in the piece's `code` name:
//!
//! ```text
//! # inputs: drive, gain        input ports (wired ones are added too)
//! # history: 0.5               optional, as for a Python Mesh Op
//! # watch:
//! #   base: item = "Base"
//!
//! def run(inputs):
//!     return inputs["drive"] * inputs["gain"]
//! ```
//!
//! `run(inputs)` returns the output value (a number; `None` leaves the
//! channel as it is). It also sees `scene_time`, `frame`, `fps`,
//! `history`, `state` and `state_reset`, and `remap`.
//!
//! The seam: nothing here is Python's but the engine call. Looking back
//! goes through history_window.rs (the posed-window memo every step
//! shares) and the state rules are frame_state.rs's, so another language
//! could run the same piece.
//!
//! Approval: the piece's `trust` name holds the token for its code
//! ([`crate::meshop_python::trust_token`]); a script without a matching
//! one doesn't run and its output channel keeps its own value.
//!
//! Looking back from inside a look back: when another step poses the
//! scene at earlier times (`Rig::looking_back`), the piece runs there
//! with a window of now alone and reads `state` without keeping it, so
//! posing never recurses and a pose never overwrites what playing kept.
use crate::animation::ChannelKey;
use crate::frame_state::{FrameSlot, OpKey};
use crate::history_window as window;
use crate::meshop_python::{CheckReport, Issue, NO_PYTHON, trust_token};
use crate::meshop_python_history as history;
use crate::rig::Piece;
use crate::{Result, Scene};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, RwLock};

/// The piece kind.
pub const KIND: &str = "mod.python";
/// Its display name.
pub const LABEL: &str = "Python Expression";
/// What the Add menu says it does.
pub const ABOUT: &str = "Out is what a Python script computes from its inputs and the time; it can look back over earlier frames and keep state between them.";
/// The script a new one starts with.
pub const DEFAULT_CODE: &str = "# inputs: A\n\ndef run(inputs):\n    return inputs[\"A\"]\n";
/// Longest script (as for a Python Mesh Op).
pub const MAX_CODE: usize = 1 << 20;
/// Most input ports.
pub const MAX_INPUTS: usize = 16;
/// Most printed text kept per piece.
const MAX_PRINTED: usize = 4000;
/// Results kept before the memo starts over.
const MAX_MEMO: usize = 4096;

// ---- the script ----

/// The piece's script ("" when it has none).
pub fn code(p: &Piece) -> &str {
    p.names.get("code").map_or("", String::as_str)
}

/// Whether the piece's script is approved on this computer.
pub fn approved(p: &Piece) -> bool {
    p.names
        .get("trust")
        .is_some_and(|t| !t.is_empty() && *t == trust_token(code(p)))
}

/// The input names `code` declares on its `# inputs: a, b` lines, and
/// warnings for names that aren't letters, digits and `_`.
pub fn declared_inputs(code: &str) -> (Vec<String>, Vec<Issue>) {
    let mut names: Vec<String> = Vec::new();
    let mut issues = Vec::new();
    for (n, line) in code.lines().enumerate() {
        let Some(body) = line.trim_start().strip_prefix('#') else {
            continue;
        };
        let Some((word, rest)) = body.split_once(':') else {
            continue;
        };
        if !word.trim().eq_ignore_ascii_case("inputs") {
            continue;
        }
        for name in rest.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            let ok = name.chars().all(|c| c.is_alphanumeric() || c == '_')
                && !name.starts_with(|c: char| c.is_ascii_digit());
            if !ok {
                issues.push(Issue::warning(
                    Some(n as u32 + 1),
                    format!("input names are letters, digits and _, not “{name}”"),
                ));
            } else if !names.iter().any(|x| x == name) {
                names.push(name.to_owned());
            }
        }
    }
    if names.len() > MAX_INPUTS {
        issues.push(Issue::warning(
            None,
            format!("a Python Expression takes up to {MAX_INPUTS} inputs"),
        ));
        names.truncate(MAX_INPUTS);
    }
    (names, issues)
}

/// The piece's input ports: the declared ones, then any other wired one,
/// sorted.
pub fn input_names(p: &Piece) -> Vec<String> {
    let mut names = declared_inputs(code(p)).0;
    for (n, _) in crate::rig::modifier_inputs(p) {
        if !names.contains(&n) {
            names.push(n);
        }
    }
    names.sort();
    names
}

// ---- the engine ----

/// What a script run gets.
#[derive(Clone, Debug, Default)]
pub struct ExpressionInput {
    /// Input name → number (unwired inputs read 0).
    pub inputs: Map<String, Value>,
    /// The scene time in seconds, the frame (fractional) and frames a second.
    pub time: f64,
    pub frame: f64,
    pub fps: f64,
    /// The `history` JSON (meshop_python_history.rs), or `Null`.
    pub history: Value,
    /// The run's [`FrameSlot`] as JSON, or `Null` when it keeps no state.
    pub state: Value,
    /// Whether the state the run leaves is kept (not inside a look back).
    pub keep_state: bool,
}

/// A run's output or error, and what it printed.
#[derive(Clone, Debug)]
pub struct ExpressionRun {
    /// The value, `None` when the script returned `None`.
    pub result: std::result::Result<Option<f64>, String>,
    pub printed: String,
    /// Whether it carried on from the frame before's state (a run that
    /// started over can't be kept as this frame's final answer).
    pub continued: bool,
}

/// Runs Python Expression scripts (operandi-python's interpreter).
pub trait ExpressionEngine: Send + Sync {
    fn run(&self, code: &str, input: &ExpressionInput) -> ExpressionRun;
    /// Syntax and sandbox rules, without running anything.
    fn check(&self, code: &str) -> Result<CheckReport>;
}

static ENGINE: LazyLock<RwLock<Option<Arc<dyn ExpressionEngine>>>> =
    LazyLock::new(|| RwLock::new(None));

/// Makes `engine` the one Python Expressions run on.
pub fn install_engine(engine: Arc<dyn ExpressionEngine>) {
    *ENGINE.write().unwrap_or_else(|e| e.into_inner()) = Some(engine);
}

fn engine() -> Option<Arc<dyn ExpressionEngine>> {
    ENGINE.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Checks `code` without running it: its headers here, syntax and sandbox
/// in the engine. Fails only without an engine.
pub fn check(code: &str) -> Result<CheckReport> {
    let (_, mut issues) = declared_inputs(code);
    issues.extend(history::spec(code).1);
    let mut report = engine().ok_or(NO_PYTHON)?.check(code)?;
    issues.append(&mut report.issues);
    report.issues = issues;
    Ok(report)
}

// ---- the last run, for the script window and the bridge ----

/// How a piece's last run (at the scene's own time) went.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    pub value: Option<f64>,
    pub error: Option<String>,
    pub printed: String,
}

static OUTCOMES: LazyLock<Mutex<HashMap<u64, Outcome>>> = LazyLock::new(Default::default);

/// Piece `piece`'s last run, if it ran.
pub fn outcome(piece: u64) -> Option<Outcome> {
    OUTCOMES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&piece)
        .cloned()
}

/// [`outcome`] as JSON for queries (`Null` when it hasn't run).
pub fn outcome_json(piece: u64) -> Value {
    match outcome(piece) {
        Some(o) => json!({"value": o.value, "error": o.error, "printed": o.printed}),
        None => Value::Null,
    }
}

fn record(piece: u64, value: Option<f64>, error: Option<String>, printed: String) {
    let mut printed = printed;
    if printed.len() > MAX_PRINTED {
        let mut cut = MAX_PRINTED;
        while !printed.is_char_boundary(cut) {
            cut -= 1;
        }
        printed.truncate(cut);
    }
    OUTCOMES.lock().unwrap_or_else(|e| e.into_inner()).insert(
        piece,
        Outcome {
            value,
            error,
            printed,
        },
    );
}

// ---- evaluation ----

/// Results that can't change: same piece, time, inputs and window. The
/// printed text is kept too, so a remembered frame reports like a run.
type Remembered = (Option<f64>, String);
static MEMO: LazyLock<Mutex<HashMap<u64, Remembered>>> = LazyLock::new(Default::default);

fn hash_of(parts: impl FnOnce(&mut std::hash::DefaultHasher)) -> u64 {
    use std::hash::Hasher;
    let mut h = std::hash::DefaultHasher::new();
    parts(&mut h);
    h.finish()
}

/// What the state is built from: the code, the input names and where the
/// output goes. Input values aren't in it: they change every frame.
fn fingerprint(p: &Piece) -> u64 {
    use std::hash::Hash;
    hash_of(|h| {
        code(p).hash(h);
        input_names(p).hash(h);
        p.item.hash(h);
        p.names.get("driven").hash(h);
    })
}

/// The piece's output in `now` (the rig's working scene, earlier
/// modifiers' outputs written), earlier times posed from `doc`; `None`
/// leaves the output channel as it is (no script, not approved, an
/// error, or the script returned `None`).
pub(crate) fn value(doc: &Scene, now: &Scene, p: &Piece) -> Option<f64> {
    let looking_back = doc.animation.rig.looking_back;
    let fail = |why: String| {
        if !looking_back {
            record(p.id, None, Some(why), String::new());
        }
        None
    };
    let source = code(p);
    if source.trim().is_empty() {
        return fail("the script is empty".into());
    }
    if source.len() > MAX_CODE {
        return fail("a Python Expression's script is at most 1 MB".into());
    }
    if !approved(p) {
        return fail("not approved on this computer: read the script, then approve it".into());
    }
    let Some(engine) = engine() else {
        return fail(NO_PYTHON.into());
    };
    let input = match input(doc, now, p, looking_back) {
        Ok(i) => i,
        Err(e) => return fail(e),
    };
    let key = memo_key(p, now, &input, looking_back);
    let remembered = MEMO
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&key)
        .cloned();
    if let Some((v, printed)) = remembered {
        // Going back to a played frame: the same value, and the script
        // window and the bridge show that frame's result, not the last run.
        if !looking_back {
            record(p.id, v, None, printed);
        }
        return v;
    }
    let run = engine.run(source, &input);
    match run.result {
        Ok(v) => {
            let v = v.filter(|v| v.is_finite());
            if input.state.is_null() || run.continued {
                let mut memo = MEMO.lock().unwrap_or_else(|e| e.into_inner());
                if memo.len() > MAX_MEMO {
                    memo.clear();
                }
                memo.insert(key, (v, run.printed.clone()));
            }
            if !looking_back {
                record(p.id, v, None, run.printed);
            }
            v
        }
        Err(e) => {
            if !looking_back {
                record(p.id, None, Some(e), run.printed);
            }
            None
        }
    }
}

fn memo_key(p: &Piece, now: &Scene, input: &ExpressionInput, looking_back: bool) -> u64 {
    use std::hash::Hash;
    hash_of(|h| {
        p.id.hash(h);
        fingerprint(p).hash(h);
        trust_token(code(p)).hash(h);
        now.time.current.0.hash(h);
        looking_back.hash(h);
        Value::Object(input.inputs.clone()).to_string().hash(h);
        input.history.to_string().hash(h);
        input.state.to_string().hash(h);
    })
}

/// What the run gets: inputs, time, history and its state slot.
fn input(doc: &Scene, now: &Scene, p: &Piece, looking_back: bool) -> Result<ExpressionInput> {
    let source = code(p);
    let wired = crate::rig::modifier_inputs(p);
    let inputs: Map<String, Value> = input_names(p)
        .into_iter()
        .map(|n| {
            let v = wired
                .iter()
                .find(|(w, _)| *w == n)
                .and_then(|(_, k)| crate::animation::read(now, k))
                .filter(|v| v.is_finite())
                .unwrap_or(0.);
            (n, json!(v))
        })
        .collect();
    let rate = now.time.rate;
    let t = now.time.current;
    let fps = if rate.is_valid() { rate.as_f64() } else { 0. };
    let spec = history::spec(source).0;
    let uses_state = history::uses_state(source);
    let reads = if spec.is_some() || uses_state {
        let watched: Vec<window::Watched> = spec
            .iter()
            .flat_map(|s| s.watch.iter().map(|w| w.what.clone()))
            .collect();
        let request = spec.as_ref().map(|s| window::Request {
            seconds: if looking_back { 0. } else { s.seconds },
            watch: &watched,
        });
        window::reads_from(now, doc, p.item, request.as_ref())
    } else {
        Vec::new()
    };
    let history = history::history_json(source, &reads)?;
    let state = if uses_state {
        let (_, frame_ticks) = window::op_frame(&reads);
        FrameSlot {
            key: OpKey {
                item: p.item,
                op: p.id,
            },
            frame: t.0,
            prev: t.0.saturating_sub(frame_ticks.max(1)),
            fingerprint: fingerprint(p),
        }
        .to_json()
    } else {
        Value::Null
    };
    Ok(ExpressionInput {
        inputs,
        time: t.seconds(),
        frame: crate::animation::frames(rate, t),
        fps,
        history,
        state,
        keep_state: !looking_back,
    })
}

/// The channel the piece drives, when it has one.
pub fn output(p: &Piece) -> Option<ChannelKey> {
    Some(ChannelKey::new(p.item, p.names.get("driven")?))
}
