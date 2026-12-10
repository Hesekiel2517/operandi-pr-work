use operandi_kit_api::fixture::Response;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::io::{self, Read, Write};

/// Callback metadata is bounded separately from bulk transfers.
pub(crate) const MAX_FRAME_BYTES: usize = 1024 * 1024;

#[derive(Deserialize, Serialize)]
#[serde(tag = "message", content = "data", rename_all = "snake_case")]
pub(crate) enum Message {
    Ready,
    Reply(Box<Response>),
    Failed(String),
}

pub(crate) fn read<T: DeserializeOwned>(reader: &mut impl Read) -> io::Result<Option<T>> {
    let mut header = [0; size_of::<u32>()];
    if reader.read(&mut header[..1])? == 0 {
        return Ok(None);
    }
    reader.read_exact(&mut header[1..])?;
    let length = u32::from_le_bytes(header) as usize;
    if !(1..=MAX_FRAME_BYTES).contains(&length) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid kit frame size",
        ));
    }
    let mut bytes = vec![0; length];
    reader.read_exact(&mut bytes)?;
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(io::Error::other)
}

pub(crate) fn write<T: Serialize>(writer: &mut impl Write, value: &T) -> io::Result<()> {
    let mut bytes = BoundedFrame(Vec::new());
    serde_json::to_writer(&mut bytes, value)?;
    writer.write_all(&(bytes.0.len() as u32).to_le_bytes())?;
    writer.write_all(&bytes.0)?;
    writer.flush()
}

struct BoundedFrame(Vec<u8>);

impl Write for BoundedFrame {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > MAX_FRAME_BYTES - self.0.len() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Kit frame is too large",
            ));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Bounds the packet allocation in both processes before any bulk read.
pub(crate) const MAX_BULK_BYTES: usize = 64 * 1024 * 1024;

pub(crate) fn read_bulk(reader: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut size = [0; size_of::<u32>()];
    reader.read_exact(&mut size)?;
    let size = u32::from_le_bytes(size) as usize;
    if size > MAX_BULK_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Kit bulk packet is too large",
        ));
    }
    let mut bytes = vec![0; size];
    reader.read_exact(&mut bytes)?;
    Ok(bytes)
}

pub(crate) fn write_bulk(writer: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    if bytes.len() > MAX_BULK_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Kit bulk packet is too large",
        ));
    }
    writer.write_all(&(bytes.len() as u32).to_le_bytes())?;
    writer.write_all(bytes)?;
    writer.flush()
}
