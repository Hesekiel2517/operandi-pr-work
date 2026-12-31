// SPDX-License-Identifier: MIT
//! Tools written with the crate, called through the C interface by a small
//! host of the test's own. The app's `tests/kit_worker.rs` runs the example
//! kit in a real kit process.
use operandi_kit::{Call, Domain, Edit, NONE, Polygons, Result};
use operandi_kit_api::abi::{
    Buffer, Call as Number, HostV4, KitV4, MAJOR, MESH_EVALUATE_REVISION, MINOR, MeshCall,
    NamedValue, Span, Status, TableHeader, TaggedValue, Text, ValuePayload,
};
use operandi_kit_api::mesh_packet::{Label, MAIN, Packet, Writer, domain, flag, stream};
use std::cell::RefCell;

operandi_kit::export!(
    unchanged, moved, grown, maps, refuses, breaks, wrong_key, selects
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
