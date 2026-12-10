//! Exercise the same bulk Lift through Python and an independent C fixture.

use super::*;
use operandi_core::evaluate::Purpose;
use operandi_core::kits::kit_contract::KitContract;
use operandi_core::kits::kit_meshop_bulk::{PositionCall, PositionRunner, WorkerMeshOps};
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyModule};
use std::ffi::CStr;

const MANIFEST: &str = include_str!("../../../fixtures/kit-api/lift/kit.toml");
const LIFT: &CStr = match CStr::from_bytes_with_nul(
    concat!(include_str!("../../../fixtures/kit-api/lift/lift.py"), "\0").as_bytes(),
) {
    Ok(code) => code,
    Err(_) => panic!("Lift fixture has an interior NUL"),
};

fn height_and_samples(call: PositionCall<'_>) -> (f64, Vec<u8>) {
    let height = call.values["height"].as_f64().unwrap();
    let samples = call
        .mesh
        .positions
        .into_iter()
        .zip(call.weights)
        .flat_map(|([x, y, z], weight)| [x, y, z, weight])
        .flat_map(f64::to_le_bytes)
        .collect();
    (height, samples)
}

fn positions(bytes: &[u8]) -> Result<Vec<[f64; 3]>, String> {
    let (points, remainder) = bytes.as_chunks::<24>();
    if !remainder.is_empty() {
        return Err("A Lift reply ended inside a position".into());
    }
    Ok(points
        .iter()
        .map(|point| {
            let (axes, _) = point.as_chunks::<8>();
            std::array::from_fn(|axis| f64::from_le_bytes(axes[axis]))
        })
        .collect())
}

fn python_runner() -> Box<PositionRunner> {
    embed::ensure().unwrap();
    let lift = Python::attach(|py| {
        PyModule::from_code(py, LIFT, c"lift.py", c"bulk_lift")?
            .getattr("lift")
            .map(Bound::unbind)
    })
    .unwrap();
    Box::new(move |call| {
        let (height, samples) = height_and_samples(call);
        Python::attach(|py| {
            let result = lift
                .call1(py, (height, PyBytes::new(py, &samples)))
                .map_err(|error| error.to_string())?;
            let bytes = result
                .bind(py)
                .cast::<PyBytes>()
                .map_err(|error| error.to_string())?;
            positions(bytes.as_bytes())
        })
    })
}

fn native_runner(executable: std::path::PathBuf) -> Box<PositionRunner> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    Box::new(move |call| {
        let (height, samples) = height_and_samples(call);
        let mut child = Command::new(&executable)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|error| error.to_string())?;
        let mut input = child.stdin.take().unwrap();
        // The proof uses a tiny batch that fits in a pipe before reading the reply.
        let sent = input
            .write_all(&height.to_le_bytes())
            .and_then(|()| input.write_all(&samples));
        drop(input);
        let reply = child
            .wait_with_output()
            .map_err(|error| error.to_string())?;
        sent.map_err(|error| error.to_string())?;
        if !reply.status.success() {
            return Err(format!("Native Lift fixture exited with {}", reply.status));
        }
        positions(&reply.stdout)
    })
}

fn lift_in_stack(runner: Box<PositionRunner>) -> operandi_core::Mesh {
    // The unported API 2 kit runs in another test in this interpreter.
    let manifest = MANIFEST.replace("toy_ops", "toy_ops_bulk");
    let contract = KitContract::parse(&manifest).unwrap();
    let _active = WorkerMeshOps::register(&contract, runner).unwrap();
    let (mut e, id) = super::triangle();
    operandi_core::command_line::run_line(&mut e, "meshop.create type:toy_ops_bulk.lift.item")
        .unwrap()
        .unwrap();
    e.evaluated(Purpose::Final)
        .item(id)
        .unwrap()
        .mesh
        .open()
        .clone()
}

#[test]
fn kit_meshop_bulk_python_lift_and_native_equivalent() {
    let python = lift_in_stack(python_runner());
    assert_eq!(python.vertices[2].y, 3.0);
    assert_eq!(python.faces[0].vertices, [0, 1, 2]);
    if let Some(executable) = std::env::var_os("OPERANDI_LIFT_NATIVE_FIXTURE") {
        assert_eq!(lift_in_stack(native_runner(executable.into())), python);
    }
}
