// SPDX-License-Identifier: MIT
//! The two functions behind [`export!`](crate::export): the C interface on
//! one side, a kit's safe functions on the other.
use crate::{Call, Edit, Error, Result};
use operandi_kit_api::abi::{
    Buffer, HostV4, KitV4, MESH_EVALUATE_INTRODUCED_IN, MESH_EVALUATE_REVISION, MINOR, MeshCall,
    Status, Text,
};
use std::cell::Cell;
use std::panic::{AssertUnwindSafe, PanicHookInfo, catch_unwind};
use std::sync::{Mutex, Once, PoisonError};

/// The last panic with its place in the code. A kit's process has nowhere to
/// print one, so it goes into the message the person sees.
static PANIC: Mutex<Option<String>> = Mutex::new(None);

fn note_panic(info: &PanicHookInfo) {
    let what = info.payload_as_str().unwrap_or("no message");
    let place = info.location().map_or(String::new(), |at| {
        format!(" ({}:{})", at.file(), at.line())
    });
    *PANIC.lock().unwrap_or_else(PoisonError::into_inner) = Some(format!("{what}{place}"));
}

/// # Safety
///
/// The arguments are those of `op_kit_open` in operandi_kit_v4.h.
pub unsafe fn open(host: *const HostV4, kit: *mut KitV4) -> Status {
    // SAFETY: both tables start with an initialized header.
    let (host, header) = unsafe { ((&raw const (*host).header).read(), (*kit).header) };
    let since = MESH_EVALUATE_INTRODUCED_IN;
    if !host.supports(since, size_of::<HostV4>()) || !header.supports(since, size_of::<KitV4>()) {
        return Status::INCOMPATIBLE;
    }
    // SAFETY: the headers say both tables are there in full.
    unsafe {
        (*kit).header.byte_size = size_of::<KitV4>() as u32;
        (*kit).header.api_minor = MINOR;
        (*kit).mesh_evaluate_revision = MESH_EVALUATE_REVISION;
    }
    static HOOK: Once = Once::new();
    HOOK.call_once(|| std::panic::set_hook(Box::new(note_panic)));
    Status::OK
}

/// Runs one of the kit's functions.
///
/// # Safety
///
/// The arguments are those of an `op_mesh_evaluate_<name>` function in
/// operandi_kit_v4.h, in a kit whose [`open`] said OK.
pub unsafe fn run(
    host: *const HostV4,
    call: *const MeshCall,
    name: &str,
    tool: fn(&Call) -> Result<Edit>,
) -> Status {
    // SAFETY: the caller's promise.
    unsafe {
        guarded(host, call, name, |call, room| {
            if let Some(result) = tool(call)?.changes() {
                result.write(room(result.bytes)?);
            }
            Ok(())
        })
    }
}

/// Gives a call the memory for its result.
pub(crate) type Room<'a> = dyn Fn(usize) -> Result<&'a mut [u8]> + 'a;

/// Runs `work` on a call. An error or a panic becomes the sentence Operandi
/// shows.
///
/// # Safety
///
/// `host` and `call` are what Operandi gave the kit's function, in a kit
/// whose [`open`] said OK.
pub(crate) unsafe fn guarded(
    host: *const HostV4,
    call: *const MeshCall,
    name: &str,
    work: impl FnOnce(&Call, &Room) -> Result<()>,
) -> Status {
    // SAFETY: `open` checked that this host has the whole table.
    let host = unsafe { &*host };
    let (Some(reserve), Some(explain)) = (host.reserve_result, host.explain) else {
        return Status::INCOMPATIBLE;
    };
    // SAFETY: every call has its number.
    let number = unsafe { (&raw const (*call).call).read() };
    let reserved = Cell::new(false);
    let room = |bytes: usize| {
        // Asking again would take the first memory away while it is in use.
        assert!(!reserved.replace(true), "a call has one result");
        let mut out = Buffer {
            data: std::ptr::null_mut(),
            capacity: 0,
        };
        // SAFETY: `out` is a place for the answer.
        let status = unsafe { reserve(number, bytes as u64, &mut out) };
        if status != Status::OK {
            return Err("There isn't enough memory for the result".into());
        }
        // SAFETY: Operandi gave this many zeroed bytes, for this call alone,
        // and this is the only time it was asked.
        Ok(unsafe { std::slice::from_raw_parts_mut(out.data, bytes) })
    };
    let answer = || -> Result<()> {
        // SAFETY: Operandi keeps the call and what it points at until this
        // function returns, and the `Call` doesn't leave it.
        work(&unsafe { Call::read(call) }?, &room)
    };
    // A panic must not cross into Operandi's side: it would end the process.
    let answer = catch_unwind(AssertUnwindSafe(answer)).unwrap_or_else(|_| {
        let noted = PANIC.lock().unwrap_or_else(PoisonError::into_inner).take();
        let what = noted.unwrap_or_else(|| "no message".into());
        Err(Error::new(format!(
            "{name} stopped on a mistake in the kit: {what}"
        )))
    });
    let Err(error) = answer else {
        return Status::OK;
    };
    let sentence = error.to_string();
    let text = Text {
        data: sentence.as_ptr(),
        count: sentence.len() as u64,
    };
    // SAFETY: the text lives through the call; Operandi copies it.
    unsafe { explain(number, text) };
    Status::FAILED
}
