//! Tools of a compiled kit that hear clicks: `op_tool_event_<name>` for a
//! `[[tool]]`'s `events` (operandi_kit_v4.h, "tools that hear clicks").
//!
//! What crosses the pipe is what a Python kit gets
//! ([`operandi_kit_api::tool_event`]). The kit sees the event as a table, and
//! answers with a step in JSON, its state in bytes of its own, and meshes.
use super::mesh::{Aligned, Field, Values, mesh_call, run, text_of};
use super::{NativeKit, header};
use operandi_kit_api::abi::{HearEvent, Span, ToolEventCall, ToolStepHeader};
use operandi_kit_api::fixture::{EvaluationKind, Reply, Request, Target};
use operandi_kit_api::identity::ItemId;
use operandi_kit_api::interaction::Input;
use operandi_kit_api::mesh_packet::ALIGN;
use operandi_kit_api::tool_event::{EventButton, EventKind, ToolEvent, pack, unpack};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::fmt::Write;

const IDENTITY: [f64; 16] = [
    1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
];

impl NativeKit {
    /// Finds `op_tool_event_<name>` for each named tool, with the values its
    /// table declares.
    pub fn event_callbacks(
        &mut self,
        tools: impl IntoIterator<Item = (String, Vec<Field>)>,
    ) -> Result<(), String> {
        let mut events = BTreeMap::new();
        for (name, fields) in tools {
            self.meshes.same_revision()?;
            let symbol = format!("op_tool_event_{name}\0");
            // SAFETY: the trusted kit supplies the published ABI for this symbol.
            let function = unsafe { self.library.get::<HearEvent>(symbol.as_bytes()) }
                .map_err(|error| format!("Missing function op_tool_event_{name}: {error}"))?;
            events.insert(name, (*function, fields));
        }
        self.meshes.events = events;
        Ok(())
    }

    /// Tells a tool about an event and gives its answer, both packed as
    /// [`operandi_kit_api::tool_event`] says.
    pub fn tool_event(
        &mut self,
        request: Request,
        bytes: Vec<u8>,
    ) -> Result<(Reply, Vec<u8>), String> {
        let (
            Target::Evaluate {
                kind: EvaluationKind::ToolEvent,
                callback,
            },
            Input::Evaluate { arguments },
        ) = (&request.target, &request.input)
        else {
            return Err("Unexpected native event callback".into());
        };
        let reply = Reply::Evaluated {
            basis: request.basis,
            values: Vec::new(),
        };
        if self.meshes.forgets(arguments) {
            return Ok((reply, Vec::new()));
        }
        let (told, mesh) = unpack(&bytes)?;
        let told: Value = serde_json::from_str(told).map_err(|e| e.to_string())?;
        let number = self.meshes.next_call();
        let mesh: &[u8] = match told["input"].as_u64() {
            Some(input) => {
                self.meshes.arrives(input, mesh.to_vec())?;
                self.meshes.input(input)?
            }
            None => &[],
        };
        let (function, fields) = self
            .meshes
            .events
            .get(callback)
            .ok_or("Callback was not declared")?;
        let event: ToolEvent =
            serde_json::from_value(told["event"].clone()).map_err(|e| e.to_string())?;
        let state = match &told["state"] {
            Value::Null => None,
            state => Some(Aligned::from(state_bytes(state)?)?),
        };
        let values = Values::read(fields, &told["values"])?;
        let around = (Some(&told), told["seconds"].as_f64());
        let call = mesh_call(number, mesh, &values, around);
        let mut heard = table(&event, &told["context"]);
        heard.call = &call;
        if let Some(state) = &state {
            heard.given |= ToolEventCall::STATE;
            heard.state = Span {
                data: state.as_ref().as_ptr(),
                count: state.as_ref().len() as u64,
            };
        }
        // SAFETY: the trusted kit exports the published signature. The
        // tables and everything they point to live until it returns.
        let made = run(callback, number, || unsafe {
            function(&*self.host, &heard)
        })?;
        let answer = match &made {
            Some(answer) => answer_of(answer.as_ref()).map_err(|e| format!("{callback}: {e}"))?,
            None => pack("{}", &[]),
        };
        Ok((reply, answer))
    }
}

/// An event as C sees it, without its call and its state. The key's text
/// stays in `event`.
fn table(event: &ToolEvent, context: &Value) -> ToolEventCall {
    let mut given = 0;
    let mut set = |flag: u32, there: bool| given |= if there { flag } else { 0 };
    set(ToolEventCall::POSITION, event.position.is_some());
    set(ToolEventCall::SNAPPED, event.snapped.is_some());
    set(ToolEventCall::PLANE, event.plane.is_some());
    set(ToolEventCall::HIT, event.hit.is_some());
    let polygon = event.hit.and_then(|hit| hit.polygon);
    set(ToolEventCall::HIT_POLYGON, polygon.is_some());
    set(ToolEventCall::RAY, event.ray.is_some());
    set(ToolEventCall::SCREEN, event.screen.is_some());
    set(ToolEventCall::HANDLE, event.handle.is_some());
    let active = context["item"].as_u64();
    set(ToolEventCall::ACTIVE_ITEM, active.is_some());
    let modifiers = [
        (event.shift, ToolEventCall::SHIFT),
        (event.control, ToolEventCall::CONTROL),
        (event.alt, ToolEventCall::ALT),
        (event.command, ToolEventCall::COMMAND),
    ];
    let held = modifiers.iter().filter(|(held, _)| *held);
    let nowhere = [0.0; 3];
    let hit = event.hit.as_ref();
    let ray = event.ray.as_ref();
    ToolEventCall {
        header: header::<ToolEventCall>(),
        call: std::ptr::null(),
        kind: match event.kind {
            EventKind::Start => ToolEventCall::START,
            EventKind::Values => ToolEventCall::VALUES,
            EventKind::Press => ToolEventCall::PRESS,
            EventKind::Drag => ToolEventCall::DRAG,
            EventKind::Release => ToolEventCall::RELEASE,
            EventKind::Move => ToolEventCall::MOVE,
            EventKind::Key => ToolEventCall::KEY,
        },
        given,
        button: match event.button {
            None => 0,
            Some(EventButton::Left) => ToolEventCall::LEFT,
            Some(EventButton::Middle) => ToolEventCall::MIDDLE,
            Some(EventButton::Right) => ToolEventCall::RIGHT,
        },
        modifiers: held.fold(0, |all, (_, flag)| all | flag),
        position: event.position.unwrap_or(nowhere),
        snapped: event.snapped.unwrap_or(nowhere),
        plane: event.plane.unwrap_or(nowhere),
        hit_position: hit.map_or(nowhere, |hit| hit.position),
        hit_normal: hit.map_or(nowhere, |hit| hit.normal),
        hit_item: ItemId(hit.map_or(0, |hit| hit.item)),
        hit_polygon: polygon.unwrap_or(0),
        reserved: 0,
        ray_origin: ray.map_or(nowhere, |ray| ray.origin),
        ray_direction: ray.map_or(nowhere, |ray| ray.direction),
        screen: event.screen.unwrap_or_default(),
        handle: event.handle.unwrap_or(0),
        key: text_of(event.key.as_deref().unwrap_or_default()),
        active_item: ItemId(active.unwrap_or(0)),
        world: world(&context["world"]).unwrap_or(IDENTITY),
        state: Span {
            data: std::ptr::null(),
            count: 0,
        },
    }
}

fn world(value: &Value) -> Option<[f64; 16]> {
    let numbers: Option<Vec<f64>> = value.as_array()?.iter().map(Value::as_f64).collect();
    numbers?.try_into().ok()
}

/// Operandi keeps a tool's state as JSON. A compiled kit's is bytes, which
/// become a text of two hexadecimal digits each.
fn state_text(bytes: &[u8]) -> Value {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(text, "{byte:02x}").expect("a String takes everything");
    }
    Value::String(text)
}

/// What [`state_text`] was given.
fn state_bytes(state: &Value) -> Result<Vec<u8>, String> {
    let digit = |c: u8| char::from(c).to_digit(16).map(|d| d as u8);
    let text = state.as_str().filter(|text| text.len() % 2 == 0);
    let pairs = text.and_then(|text| {
        let pairs = text.as_bytes().as_chunks().0.iter();
        pairs
            .map(|&[high, low]| Some(digit(high)? << 4 | digit(low)?))
            .collect()
    });
    pairs.ok_or_else(|| "The tool's state isn't one a compiled kit gave".into())
}

/// The kit's answer as Operandi reads one.
fn answer_of(bytes: &[u8]) -> Result<Vec<u8>, String> {
    const CUT: &str = "its answer is shorter than its header says";
    let word = |at: usize| {
        let bytes = bytes.get(at..at + size_of::<u64>()).ok_or(CUT)?;
        Ok::<u64, String>(u64::from_ne_bytes(bytes.try_into().expect("8 bytes")))
    };
    let flags_at = std::mem::offset_of!(ToolStepHeader, flags);
    let state_at = std::mem::offset_of!(ToolStepHeader, state_bytes);
    let flags = bytes
        .get(flags_at..flags_at + size_of::<u32>())
        .ok_or(CUT)?;
    let flags = u32::from_ne_bytes(flags.try_into().expect("4 bytes"));
    // Each part starts at a multiple of 8.
    let part = |start: usize, length: u64| {
        let end = start.checked_add(usize::try_from(length).ok()?)?;
        Some((bytes.get(start..end)?, end.checked_next_multiple_of(ALIGN)?))
    };
    let (step, next) = part(size_of::<ToolStepHeader>(), word(0)?).ok_or(CUT)?;
    let (state, meshes) = part(next, word(state_at)?).ok_or(CUT)?;
    let step = std::str::from_utf8(step).map_err(|e| format!("its answer isn't UTF-8: {e}"))?;
    let mut step: Map<String, Value> =
        serde_json::from_str(step).map_err(|e| format!("its answer isn't a JSON object: {e}"))?;
    if step.contains_key("state") {
        return Err("a compiled kit's state goes beside the JSON, not in it".into());
    }
    if flags & ToolStepHeader::STATE != 0 {
        step.insert("state".into(), state_text(state));
    }
    for mark in step
        .get_mut("draw")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
    {
        if let Value::Object(mark) = mark {
            fill_in(mark);
        }
    }
    let meshes = bytes.get(meshes..).unwrap_or_default();
    Ok(pack(&Value::Object(step).to_string(), meshes))
}

/// Only `primitive` has to be there in a mark, as for a Python kit.
fn fill_in(mark: &mut Map<String, Value>) {
    let grabbed = mark.get("handle").is_some_and(|handle| !handle.is_null());
    let usual = [
        ("space", json!("world_metres")),
        ("depth", json!("overlay")),
        ("role", json!(if grabbed { "handle" } else { "guide" })),
        ("handle", Value::Null),
    ];
    for (key, value) in usual {
        mark.entry(key).or_insert(value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(step: &str, state: Option<&[u8]>, meshes: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        let length = state.map_or(0, |state| state.len() as u64);
        bytes.extend_from_slice(&(step.len() as u64).to_ne_bytes());
        bytes.extend_from_slice(&length.to_ne_bytes());
        bytes.extend_from_slice(&u32::from(state.is_some()).to_ne_bytes());
        bytes.extend_from_slice(&[0; 4]);
        for part in [step.as_bytes(), state.unwrap_or_default(), meshes] {
            bytes.extend_from_slice(part);
            bytes.resize(bytes.len().next_multiple_of(ALIGN), 0);
        }
        bytes
    }

    #[test]
    fn an_answer_keeps_its_state_and_meshes_apart() {
        let mark = r#"{"draw":[{"handle":3,"primitive":{"kind":"point","position":[0,0,0]}}]}"#;
        let packed = answer_of(&answer(mark, Some(&[0, 171, 255]), &[7; 8])).unwrap();
        let (step, meshes) = unpack(&packed).unwrap();
        let step: Value = serde_json::from_str(step).unwrap();
        assert_eq!(meshes, [7; 8]);
        assert_eq!(state_bytes(&step["state"]).unwrap(), [0, 171, 255]);
        let drawn = &step["draw"][0];
        assert_eq!(
            (&drawn["role"], &drawn["depth"]),
            (&json!("handle"), &json!("overlay"))
        );
        // No state said is not an empty one.
        let packed = answer_of(&answer("{}", None, &[])).unwrap();
        assert_eq!(unpack(&packed).unwrap().0.trim_end(), "{}");
        let packed = answer_of(&answer("{}", Some(&[]), &[])).unwrap();
        assert_eq!(unpack(&packed).unwrap().0.trim_end(), r#"{"state":""}"#);
    }

    #[test]
    fn a_wrong_answer_is_refused_in_words() {
        let whole = answer(r#"{"plan":[]}"#, Some(&[1; 9]), &[]);
        for length in 0..whole.len() - 7 {
            assert!(answer_of(&whole[..length]).is_err(), "{length} bytes");
        }
        let mut long = whole.clone();
        long[..8].copy_from_slice(&u64::MAX.to_ne_bytes());
        assert!(answer_of(&long).unwrap_err().contains("shorter"));
        for step in ["", "[]", "{\"state\":1}"] {
            assert!(answer_of(&answer(step, None, &[])).is_err(), "{step}");
        }
        for state in [json!("abc"), json!("zz"), json!([1])] {
            assert!(state_bytes(&state).is_err(), "{state}");
        }
    }
}
