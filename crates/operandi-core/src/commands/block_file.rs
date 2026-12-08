//! A file whose big lists lie outside its JSON, as raw bytes (native
//! version 94).
//!
//! A scene file was one JSON document, with a big mesh's lists inside it
//! as base64 text (mesh_pack.rs). Base64 is a third bigger than the
//! bytes, every byte is converted on the way out and back on the way in,
//! and the reader scans each blob for its closing quote: together a
//! quarter of the time a 47-million-triangle scene took to open
//! (2026-12-06). Here the lists are written as they are:
//!
//! ```text
//! {"format":"Operandi","version":94,"layout":"blocks"}     one line
//! <the lists' bytes, one block after another>
//! <the JSON document, whose packed lists name their blocks>
//! <foot: where the JSON starts, its length, its CRC-32, "OPBLOCK1">
//! ```
//!
//! The first line is what a look at the head of the file finds (the
//! format and version checks, and a person opening it in an editor). The
//! JSON comes last because it is only whole once every list has been
//! encoded, and the lists must go to disk as they are encoded, never
//! held: they are the size of the scene. The foot says where the JSON is.
//! Each block is named by its place in the file, its length and its
//! CRC-32, checked when it is read, so a damaged file is refused.
//!
//! A file with no foot is plain JSON, read as before: small scenes,
//! presets, and every file from before version 94.
use crate::Result;
use crate::mesh_pack::{self, BLOCKS_STOPPED, FileBytes};
use serde::Serialize;
use std::io::Write;
use std::ops::Range;
use std::sync::mpsc::sync_channel;

/// The last bytes of a file kept this way.
const MAGIC: &[u8; 8] = b"OPBLOCK1";
/// The foot's size: two u64s, a u32 and the magic.
const FOOT: usize = 8 + 8 + 4 + MAGIC.len();
/// What the first line of a file kept this way says besides its format
/// and version (`head_line`).
const LAYOUT: &str = "\"layout\":\"blocks\"";
/// How many encoded blocks may wait for the disk. Each is one list of
/// one mesh (the biggest of a 47-million-triangle scene is 300 MB), so
/// few: the encoder waits for the disk rather than fill memory.
const WAITING_BLOCKS: usize = 2;

/// The first line of a file of `format` at `version`.
pub(super) fn head_line(format: &str, version: u32) -> String {
    format!("{{\"format\":\"{format}\",\"version\":{version},{LAYOUT}}}\n")
}

/// True when a file that starts with `prefix` is kept this way.
pub(super) fn starts_as_blocks(prefix: &[u8]) -> bool {
    let line = prefix.split(|&b| b == b'\n').next().unwrap_or(&[]);
    line.windows(LAYOUT.len()).any(|w| w == LAYOUT.as_bytes())
}

/// Writes `value` to `out` after `head` (`head_line`): its packed lists
/// as blocks while it is encoded, then its JSON (a value a line when
/// `lines`), then the foot. Nothing but `out` decides when to stop: when
/// a write fails (a save called off fails its next write), encoding ends
/// at its next list.
pub(super) fn write<T: Serialize + Sync + ?Sized>(
    out: &mut dyn Write,
    head: &str,
    lines: bool,
    value: &T,
) -> Result<()> {
    out.write_all(head.as_bytes()).map_err(|e| e.to_string())?;
    let (send, receive) = sync_channel::<Vec<u8>>(WAITING_BLOCKS);
    // The encoder runs on a thread of its own so that this one can write
    // each block while the next is encoded, and so that `out`, which is
    // only borrowed, never has to be reached from inside the encoding.
    let (encoded, written) = std::thread::scope(|scope| {
        let encoder = scope.spawn(move || {
            mesh_pack::with_block_sink(send, head.len() as u64, || {
                let mut json = Vec::new();
                match lines {
                    true => serde_json::to_writer_pretty(&mut json, value),
                    false => serde_json::to_writer(&mut json, value),
                }
                .map(|()| json)
                .map_err(|e| e.to_string())
            })
        });
        let mut written = Ok(());
        for block in &receive {
            written = out.write_all(&block);
            if written.is_err() {
                break;
            }
        }
        // With the receiver gone the encoder's next block fails to send.
        drop(receive);
        (encoder.join(), written)
    });
    written.map_err(|e| e.to_string())?;
    let (json, json_at) = encoded.map_err(|_| "Encoding the file failed".to_string())?;
    let json = json.map_err(|e| match e.contains(BLOCKS_STOPPED) {
        true => "The file could not be written".to_string(),
        false => e,
    })?;
    let mut foot = Vec::with_capacity(FOOT);
    foot.extend(json_at.to_le_bytes());
    foot.extend((json.len() as u64).to_le_bytes());
    foot.extend(crc32fast::hash(&json).to_le_bytes());
    foot.extend(MAGIC);
    out.write_all(&json)
        .and_then(|()| out.write_all(&foot))
        .map_err(|e| e.to_string())
}

/// Where the JSON lies in `file`: all of it for a plain file, the part
/// its foot names for one kept in blocks (checked against its CRC-32).
fn json_range(file: &[u8]) -> Result<Range<usize>> {
    let Some(foot) = file.len().checked_sub(FOOT).map(|at| &file[at..]) else {
        return Ok(0..file.len());
    };
    if &foot[FOOT - MAGIC.len()..] != MAGIC {
        return Ok(0..file.len());
    }
    let number = |at: usize| u64::from_le_bytes(foot[at..at + 8].try_into().unwrap_or([0; 8]));
    let crc = u32::from_le_bytes(foot[16..20].try_into().unwrap_or([0; 4]));
    let range = usize::try_from(number(0))
        .ok()
        .zip(usize::try_from(number(8)).ok())
        .and_then(|(at, len)| Some(at..at.checked_add(len)?))
        .filter(|range| range.end <= file.len() - FOOT)
        .ok_or("Invalid scene: its foot points outside the file")?;
    if crc32fast::hash(&file[range.clone()]) != crc {
        return Err("Invalid scene: the file is damaged (its checksum doesn't match)".into());
    }
    Ok(range)
}

/// Runs `decode` on the JSON of `file`, with the file's blocks there for
/// the packed lists that name them.
pub(super) fn read<R>(file: FileBytes, decode: impl FnOnce(&[u8]) -> Result<R>) -> Result<R> {
    let range = json_range(&file)?;
    mesh_pack::with_block_source(file.clone(), || decode(&file[range]))
}

/// [`read`] for bytes that are only borrowed (a scene decoded from
/// memory): a plain file is decoded where it is, one kept in blocks is
/// copied first, so that its lists can share it.
pub(super) fn read_borrowed<R>(bytes: &[u8], decode: impl FnOnce(&[u8]) -> Result<R>) -> Result<R> {
    match json_range(bytes)? {
        range if range == (0..bytes.len()) => decode(bytes),
        _ => read(std::sync::Arc::new(bytes.to_vec()), decode),
    }
}
