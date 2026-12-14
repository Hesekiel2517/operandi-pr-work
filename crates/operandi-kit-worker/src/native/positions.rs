use super::NativeKit;
use operandi_kit_api::{
    abi::{Buffer, EvaluatePositions, Span, Status, Text},
    fixture::{EvaluationKind, Reply, Request, Target},
    interaction::Input,
};
use std::collections::BTreeMap;

impl NativeKit {
    /// Resolve only the named callbacks declared by the reviewed manifest.
    pub fn position_callbacks(
        &mut self,
        names: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Result<(), String> {
        let mut callbacks = BTreeMap::new();
        for name in names {
            let name = name.as_ref();
            let symbol = format!("op_mesh_positions_{name}\0");
            // SAFETY: the trusted kit supplies the published ABI for this symbol.
            let callback = unsafe { self.library.get::<EvaluatePositions>(symbol.as_bytes()) }
                .map_err(|error| format!("Missing Mesh Stack callback {name}: {error}"))?;
            callbacks.insert(name.to_owned(), *callback);
        }
        self.positions = callbacks;
        Ok(())
    }

    /// Call a resolved export while its library is borrowed and still open.
    pub fn mesh_positions(
        &self,
        request: Request,
        bytes: Vec<u8>,
    ) -> Result<(Reply, Vec<u8>), String> {
        let Target::Evaluate {
            kind: EvaluationKind::MeshPositions,
            callback,
        } = request.target
        else {
            return Err("Unexpected native evaluation callback".into());
        };
        let Input::Evaluate { arguments } = request.input else {
            return Err("Invalid native evaluation input".into());
        };
        let function = self
            .positions
            .get(&callback)
            .ok_or("Callback was not declared")?;
        let count = arguments["mesh"]["points"]
            .as_u64()
            .ok_or("Missing mesh point count")?;
        let size = count
            .checked_mul((3 * size_of::<f64>()) as u64)
            .filter(|size| *size <= crate::MAX_PACKET_BYTES as u64)
            .ok_or("Native position reply would exceed the worker packet limit")?;
        let arguments = arguments.to_string();
        let mut output = vec![0; size as usize];
        for coordinate in output.as_chunks_mut::<{ size_of::<f64>() }>().0 {
            *coordinate = f64::NAN.to_le_bytes();
        }
        // SAFETY: all spans reference initialized storage for the call, and
        // only the correctly sized output buffer is writable under the ABI.
        let status = unsafe {
            function(
                Text {
                    data: arguments.as_ptr(),
                    count: arguments.len() as u64,
                },
                Span {
                    data: bytes.as_ptr(),
                    count: bytes.len() as u64,
                },
                Buffer {
                    data: output.as_mut_ptr(),
                    capacity: size,
                },
            )
        };
        if status != Status::OK {
            return Err(format!(
                "Mesh Stack callback {callback} returned status {}",
                status.0
            ));
        }
        Ok((
            Reply::Evaluated {
                basis: request.basis,
                values: Vec::new(),
            },
            output,
        ))
    }
}
