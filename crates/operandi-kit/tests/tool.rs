// SPDX-License-Identifier: MIT
//! Tools written with the crate, called through the C interface by a small
//! host of the test's own. The app's `tests/kit_worker.rs` runs the example
//! kit in a real kit process.
use operandi_kit::{
    Answer, Call, Domain, Edit, Event, EventKind, ItemId, Mark, NONE, NewItem, Plan, Polygons,
    Result,
};
use operandi_kit_api::abi::{
    Buffer, Call as Number, HostV4, KitV4, MAJOR, MESH_EVALUATE_REVISION, MINOR, MeshCall,
    NamedValue, Span, Status, TableHeader, TaggedValue, Text, ToolEventCall, ToolStepHeader,
    ValuePayload,
};
use operandi_kit_api::mesh_packet::{Label, MAIN, Packet, Writer, domain, flag, stream};
use std::cell::RefCell;

operandi_kit::export!(
    unchanged, moved, grown, maps, refuses, breaks, wrong_key, selects;
    events: pins, looks
);

fn unchanged(call: &Call) -> Result<Edit> {
    Ok(call.mesh().edit())
}

fn moved(call: &Call) -> Result<Edit> {
    let mesh = call.mesh();
    let mut edit = mesh.edit();
    for point in mesh.chosen_points() {
        edit.points_mut()[point as usize][1] += call.number("height")? * mesh.falloff(point);
    }
    Ok(edit)
}

fn grown(call: &Call) -> Result<Edit> {
    let mesh = call.mesh();
    let mut edit = mesh.edit();
    let top = edit.add_point([0.0, 9.0, 0.0]);
    let mut polygons = Polygons::new();
    polygons.push(mesh.polygon(0), Some(0));
    polygons.push(&[0, 1, top], None);
    edit.set_polygons(polygons);
    let (red, tin) = (edit.name("Red"), edit.name("Tin"));
    edit.set_materials(vec![red, tin]);
    Ok(edit)
}

fn maps(call: &Call) -> Result<Edit> {
    let mesh = call.mesh();
    let bend = mesh.weight_maps()[0];
    assert_eq!((bend.name, bend.domain), ("Bend", Domain::Point));
    let mut doubled = bend.to_vec();
    for value in doubled.iter_mut().flatten() {
        value[0] *= 2.0;
    }
    let mut edit = mesh.edit();
    edit.set_weight_map("Bend", Domain::Point, doubled);
    edit.set_uv_map("Texture", Domain::Point, vec![Some([0.5, 0.5]); 4]);
    Ok(edit)
}

fn refuses(_: &Call) -> Result<Edit> {
    Err("Select at least one polygon".into())
}

fn breaks(call: &Call) -> Result<Edit> {
    let missing = call.mesh().points().len();
    assert!(missing > 100, "a mistake");
    unchanged(call)
}

fn wrong_key(call: &Call) -> Result<Edit> {
    call.number("hieght")?;
    unchanged(call)
}

fn selects(call: &Call) -> Result<Edit> {
    let mut edit = call.mesh().edit();
    edit.select_edges(vec![[0, 1]]);
    Ok(edit)
}

/// A new mesh with a point per press.
fn pins(event: &Event, call: &Call, pins: &mut Vec<[f64; 3]>) -> Result<Answer> {
    if event.kind == EventKind::Press {
        pins.extend(event.position);
    }
    if pins.len() > 2 {
        return Err("No more than two".into());
    }
    assert!(call.mesh().points().is_empty(), "no mesh = true, no mesh");
    let mut mesh = Edit::new();
    for &pin in pins.iter() {
        mesh.add_point(pin);
    }
    let mut plan = Plan::new();
    plan.item("pins", NewItem::new("mesh").name("Pins"));
    plan.mesh_of("shape", "pins", mesh);
    plan.channel("up", ItemId(7), "pos.Y", 1.5);
    let marks = pins.iter().zip(0..);
    let marks = marks.map(|(&pin, number)| Mark::point(pin).handle(number));
    Ok(Answer::new().plan(plan).draw(marks).value("count", 2))
}

/// Answers nothing, and checks what it was told.
fn looks(event: &Event, _: &Call, _: &mut u32) -> Result<Answer> {
    let hit = event.hit.expect("a hit");
    assert_eq!((hit.item, hit.polygon, hit.normal), (4, None, [0., 1., 0.]));
    assert_eq!((event.snapped, event.handle), (None, Some(0)));
    assert_eq!(event.key.as_deref(), Some("enter"));
    assert!(event.shift && event.command && !event.alt && !event.control);
    let there = event.to_world([1., 0., 0.]);
    assert_eq!((there, event.to_item(there)), ([12., 0., 0.], [1., 0., 0.]));
    Ok(Answer::new())
}

thread_local! {
    static RESULT: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
    static EXPLAINED: RefCell<String> = const { RefCell::new(String::new()) };
}

unsafe extern "C" fn reserve(_: Number, bytes: u64, out: *mut Buffer<u8>) -> Status {
    RESULT.with_borrow_mut(|result| {
        assert_eq!(bytes % 8, 0);
        *result = vec![0; bytes as usize / 8];
        let data = result.as_mut_ptr().cast();
        let capacity = bytes;
        // SAFETY: the kit gives a place for the answer.
        unsafe { out.write(Buffer { data, capacity }) };
    });
    Status::OK
}

unsafe extern "C" fn explain(_: Number, text: Text) -> Status {
    // SAFETY: the kit gives `count` readable bytes.
    let bytes = unsafe { std::slice::from_raw_parts(text.data, text.count as usize) };
    EXPLAINED.set(String::from_utf8(bytes.to_vec()).unwrap());
    Status::OK
}

fn header<T>() -> TableHeader {
    TableHeader {
        byte_size: size_of::<T>() as u32,
        api_major: MAJOR,
        api_minor: MINOR,
    }
}

fn host() -> HostV4 {
    HostV4 {
        header: header::<HostV4>(),
        capability: None,
        reserve_result: Some(reserve),
        explain: Some(explain),
    }
}

/// A square with a weight map, a UV map by corner and point 2 selected.
fn square() -> Vec<u8> {
    let mut w = Writer::new(7, 1);
    let red = w.string("Red").unwrap();
    let bend = w.string("Bend").unwrap();
    let texture = w.string("Texture").unwrap();
    let label = |kind, domain| Label::new(MAIN, kind, domain);
    w.write(
        label(stream::POSITIONS, domain::POINT),
        [
            [0.0f64, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
        ],
    );
    w.write(label(stream::FACE_OFFSETS, domain::POLYGON), [[0u32], [4]]);
    w.write(
        label(stream::CORNER_POINTS, domain::CORNER),
        [[0u32], [1], [2], [3]],
    );
    w.write(label(stream::FACE_MATERIAL, domain::POLYGON), [[red]]);
    w.write_sparse(
        label(stream::MAP_WEIGHT, domain::POINT).named(bend),
        [None, Some([0.25]), None, Some([1.0])],
    );
    w.write(
        label(stream::MAP_UV, domain::CORNER)
            .named(texture)
            .flags(flag::CURRENT),
        [[0.0f64, 0.0]; 4],
    );
    w.write(label(stream::SELECTED, domain::POINT), [[2u32]]);
    w.write(label(stream::FALLOFF, domain::POINT), [[0.5f64]; 4]);
    w.finish()
}

type Evaluate = unsafe extern "C" fn(*const HostV4, *const MeshCall) -> Status;

// The functions `export!` made, found by the names a kit.toml gives.
macro_rules! exported {
    ($($name:ident = $symbol:literal;)+) => {
        #[allow(improper_ctypes)]
        unsafe extern "C" {
            $(#[link_name = $symbol]
            fn $name(host: *const HostV4, call: *const MeshCall) -> Status;)+
        }
    };
}
exported! {
    c_unchanged = "op_mesh_evaluate_unchanged";
    c_moved = "op_mesh_evaluate_moved";
    c_grown = "op_mesh_evaluate_grown";
    c_maps = "op_mesh_evaluate_maps";
    c_refuses = "op_mesh_evaluate_refuses";
    c_breaks = "op_mesh_evaluate_breaks";
    c_wrong_key = "op_mesh_evaluate_wrong_key";
    c_selects = "op_mesh_evaluate_selects";
}

/// The kit's answer: a packet, `None` for "as it was", or its sentence.
fn call(tool: Evaluate) -> Result<Option<Vec<u8>>, String> {
    let host = host();
    let mut kit = KitV4 {
        header: header::<KitV4>(),
        mesh_evaluate_revision: 0,
        reserved: 0,
    };
    // SAFETY: both tables are whole.
    assert_eq!(unsafe { op_kit_open(&host, &mut kit) }, Status::OK);
    assert_eq!(kit.mesh_evaluate_revision, MESH_EVALUATE_REVISION);

    let packet = square();
    // In memory at a multiple of 8, as Operandi gives it.
    let mut aligned = vec![0u64; packet.len().div_ceil(8)];
    for (to, from) in aligned.iter_mut().zip(packet.chunks(8)) {
        let mut word = [0; 8];
        word[..from.len()].copy_from_slice(from);
        *to = u64::from_le_bytes(word);
    }
    let key = "height";
    let height = NamedValue {
        key: Text {
            data: key.as_ptr(),
            count: key.len() as u64,
        },
        value: TaggedValue {
            tag: TaggedValue::NUMBER,
            payload: ValuePayload { number: 2.0 },
        },
    };
    let mesh_call = MeshCall {
        header: header::<MeshCall>(),
        call: Number { value: 1 },
        mesh: Span {
            data: aligned.as_ptr().cast(),
            count: packet.len() as u64,
        },
        values: Span {
            data: &height,
            count: 1,
        },
        flags: MeshCall::TOOL,
        reserved: 0,
        seconds: 0.0,
        action_center: Default::default(),
        symmetry: Default::default(),
    };
    RESULT.take();
    // SAFETY: the call and all it points at live until it returns.
    match unsafe { tool(&host, &mesh_call) } {
        Status::OK => {
            let words = RESULT.take();
            let bytes = words.iter().flat_map(|word| word.to_le_bytes()).collect();
            Ok((!words.is_empty()).then_some(bytes))
        }
        Status::FAILED => Err(EXPLAINED.take()),
        other => panic!("unexpected {other:?}"),
    }
}

fn changed(tool: Evaluate) -> Vec<u8> {
    call(tool).unwrap().expect("a result")
}

#[test]
fn an_edit_without_a_change_asks_for_no_memory() {
    assert_eq!(call(c_unchanged), Ok(None));
}

#[test]
fn moving_points_keeps_everything_else() {
    let bytes = changed(c_moved);
    let p = Packet::read(&bytes).unwrap();
    assert_eq!((p.basis, p.meshes), (7, 1));
    let points = p.find(MAIN, stream::POSITIONS).unwrap();
    let up: Vec<f64> = p.rows::<f64, 3>(points).unwrap().map(|p| p[1]).collect();
    // Point 2 is selected, and the falloff is a half.
    assert_eq!(up, [0.0, 0.0, 1.0, 0.0]);
    for kind in [
        stream::FACE_OFFSETS,
        stream::CORNER_POINTS,
        stream::FACE_MATERIAL,
        stream::MAP_WEIGHT,
        stream::MAP_UV,
    ] {
        assert!(p.find(MAIN, kind).unwrap().keeps(), "stream {kind}");
    }
    assert_eq!(p.name(p.find(MAIN, stream::MAP_WEIGHT).unwrap()), "Bend");
    // What Operandi only tells a kit doesn't come back.
    assert!(p.find(MAIN, stream::SELECTED).is_none());
    assert!(p.find(MAIN, stream::FALLOFF).is_none());
}

#[test]
fn new_points_and_polygons_say_where_they_came_from() {
    let bytes = changed(c_grown);
    let p = Packet::read(&bytes).unwrap();
    let column = |kind| -> Vec<u32> {
        let rows = p.rows::<u32, 1>(p.find(MAIN, kind).unwrap()).unwrap();
        rows.map(|[value]| value).collect()
    };
    assert_eq!(p.find(MAIN, stream::POSITIONS).unwrap().rows, 5);
    assert_eq!(column(stream::SOURCE_POINTS), [0, 1, 2, 3, NONE]);
    assert_eq!(column(stream::FACE_OFFSETS), [0, 4, 7]);
    assert_eq!(column(stream::CORNER_POINTS), [0, 1, 2, 3, 0, 1, 4]);
    assert_eq!(column(stream::SOURCE_POLYGONS), [0, NONE]);
    let materials = column(stream::FACE_MATERIAL);
    let names: Vec<_> = materials.iter().map(|&m| p.string(m).unwrap()).collect();
    assert_eq!(names, ["Red", "Tin"]);
}

#[test]
fn maps_are_replaced_under_their_name_with_their_gaps() {
    let bytes = changed(c_maps);
    let p = Packet::read(&bytes).unwrap();
    let bend = p.find(MAIN, stream::MAP_WEIGHT).unwrap();
    let rows: Vec<_> = p.sparse_rows::<f64, 1>(bend).unwrap().collect();
    assert_eq!(rows, [None, Some([0.5]), None, Some([2.0])]);
    // The map by point takes the place of the one by corner.
    let uvs: Vec<_> = p
        .streams
        .iter()
        .filter(|s| s.kind == stream::MAP_UV)
        .collect();
    assert_eq!(uvs.len(), 1);
    assert_eq!((uvs[0].domain, p.name(uvs[0])), (domain::POINT, "Texture"));
}

#[test]
fn a_tool_can_choose_what_is_selected() {
    let bytes = changed(c_selects);
    let p = Packet::read(&bytes).unwrap();
    let picked = p.find(MAIN, stream::SELECTED).unwrap();
    assert_eq!(picked.domain, domain::EDGE);
    assert_eq!(p.rows::<u32, 2>(picked).unwrap().next(), Some([0, 1]));
}

#[test]
fn failures_are_sentences_and_a_panic_is_one_too() {
    assert_eq!(call(c_refuses).unwrap_err(), "Select at least one polygon");
    assert_eq!(
        call(c_wrong_key).unwrap_err(),
        "The kit.toml has no number called \"hieght\" here"
    );
    let why = call(c_breaks).unwrap_err();
    let start = "breaks stopped on a mistake in the kit: a mistake (";
    assert!(why.starts_with(start) && why.contains("tool.rs:"), "{why}");
    // The next call works.
    assert_eq!(call(c_unchanged), Ok(None));
}

#[test]
fn a_host_without_the_evaluators_is_turned_down() {
    let mut old = host();
    old.header.api_minor = 0;
    let mut kit = KitV4 {
        header: header::<KitV4>(),
        mesh_evaluate_revision: 0,
        reserved: 0,
    };
    // SAFETY: both tables are whole.
    let status = unsafe { op_kit_open(&old, &mut kit) };
    assert_eq!(status, Status::INCOMPATIBLE);
    assert_eq!(kit.mesh_evaluate_revision, 0);
}

/// An answer's JSON, state and meshes.
type Heard = (serde_json::Value, Option<Vec<u8>>, Vec<u8>);

/// Tells `tool` about an event that `set` fills in, with the state it gave
/// before. Its answer's JSON, state and meshes; `None` for no answer.
fn hear(
    tool: unsafe extern "C" fn(*const HostV4, *const ToolEventCall) -> Status,
    state: Option<&[u8]>,
    set: impl FnOnce(&mut ToolEventCall),
) -> Result<Option<Heard>, String> {
    RESULT.take();
    let call = MeshCall {
        header: header::<MeshCall>(),
        call: Number { value: 1 },
        mesh: Span {
            data: std::ptr::null(),
            count: 0,
        },
        values: Span {
            data: std::ptr::null(),
            count: 0,
        },
        flags: MeshCall::TOOL,
        reserved: 0,
        seconds: 0.0,
        action_center: Default::default(),
        symmetry: Default::default(),
    };
    // SAFETY: every field of the table may be zero.
    let mut event: ToolEventCall = unsafe { std::mem::zeroed() };
    event.header = header::<ToolEventCall>();
    event.call = &call;
    if let Some(state) = state {
        event.given = ToolEventCall::STATE;
        event.state = Span {
            data: state.as_ptr(),
            count: state.len() as u64,
        };
    }
    set(&mut event);
    // SAFETY: both tables are complete and live until it returns.
    match unsafe { tool(&host(), &event) } {
        Status::OK => {}
        Status::FAILED => return Err(EXPLAINED.take()),
        other => panic!("{other:?}"),
    }
    let bytes: Vec<u8> = RESULT.with_borrow(|r| r.iter().flat_map(|w| w.to_ne_bytes()).collect());
    if bytes.is_empty() {
        return Ok(None);
    }
    let word = |at: usize| u64::from_ne_bytes(bytes[at..at + 8].try_into().unwrap()) as usize;
    let step_at = size_of::<ToolStepHeader>();
    let state_at = (step_at + word(0)).next_multiple_of(8);
    let meshes_at = (state_at + word(8)).next_multiple_of(8);
    let step = serde_json::from_slice(&bytes[step_at..][..word(0)]).unwrap();
    let state = (bytes[16] == 1).then(|| bytes[state_at..][..word(8)].to_vec());
    Ok(Some((step, state, bytes[meshes_at..].to_vec())))
}

unsafe extern "C" {
    fn op_tool_event_pins(host: *const HostV4, event: *const ToolEventCall) -> Status;
    fn op_tool_event_looks(host: *const HostV4, event: *const ToolEventCall) -> Status;
}

#[test]
fn a_tool_hears_presses_and_gets_its_state_back() {
    let press = |x: f64| {
        move |event: &mut ToolEventCall| {
            event.kind = ToolEventCall::PRESS;
            event.given |= ToolEventCall::POSITION;
            event.position = [x, 0., 0.];
        }
    };
    let (_, first, _) = hear(op_tool_event_pins, None, press(1.)).unwrap().unwrap();
    let first = first.expect("a changed state is given");
    let answer = hear(op_tool_event_pins, Some(&first), press(2.)).unwrap();
    let (step, second, meshes) = answer.unwrap();
    let plan = &step["plan"];
    assert_eq!(plan[0]["type"], "mesh");
    assert_eq!(plan[1]["item"], "pins");
    assert_eq!(plan[2]["item"], 7);
    assert_eq!(step["draw"][1]["handle"], 1);
    assert_eq!(step["draw"][1]["role"], "handle");
    assert_eq!(step["values"]["count"], 2);
    let length = plan[1]["packet"][1].as_u64().unwrap() as usize;
    let packet = Packet::read(&meshes[..length]).unwrap();
    let points = packet.find(MAIN, stream::POSITIONS).unwrap();
    assert_eq!((packet.basis, points.rows), (0, 2));

    // The same state again isn't given.
    let second = second.unwrap();
    let release = |event: &mut ToolEventCall| event.kind = ToolEventCall::RELEASE;
    let (_, same, _) = hear(op_tool_event_pins, Some(&second), release)
        .unwrap()
        .unwrap();
    assert_eq!(same, None);
    // The first state is an undo; a refusal is a sentence.
    let (step, ..) = hear(op_tool_event_pins, Some(&first), release)
        .unwrap()
        .unwrap();
    assert_eq!(step["draw"].as_array().unwrap().len(), 1);
    let refused = hear(op_tool_event_pins, Some(&second), press(3.)).unwrap_err();
    assert_eq!(refused, "No more than two");
    let old = hear(op_tool_event_pins, Some(b"{}"), release).unwrap_err();
    assert!(old.contains("older build"), "{old}");
}

#[test]
fn an_event_is_read_and_an_empty_answer_asks_for_no_memory() {
    let key = "enter";
    let told = hear(op_tool_event_looks, None, |event| {
        event.kind = ToolEventCall::KEY;
        event.given = ToolEventCall::HIT | ToolEventCall::HANDLE;
        event.modifiers = ToolEventCall::SHIFT | ToolEventCall::COMMAND;
        event.hit_item = ItemId(4);
        event.hit_normal = [0., 1., 0.];
        event.key = Text {
            data: key.as_ptr(),
            count: key.len() as u64,
        };
        for (at, value) in [(0, 2.), (5, 2.), (10, 2.), (12, 10.), (15, 1.)] {
            event.world[at] = value;
        }
    });
    assert!(told.unwrap().is_none());
    // A kind of event a later Operandi adds changes nothing.
    let later = hear(op_tool_event_looks, None, |event| event.kind = 99);
    assert!(later.unwrap().is_none());
}
