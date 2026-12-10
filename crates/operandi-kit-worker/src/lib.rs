//! Host-side supervision and a process-local server for API 4 callbacks.

pub mod native;
pub mod pages;
mod protocol;
mod server;
mod worker;

pub use operandi_kit_api as api;
pub use server::{echo, serve, serve_bulk};
pub use worker::{Event, Worker, WorkerError};

/// Internal argument for the bundled app's worker entry point.
pub const WORKER_ARG: &str = "--kit-api4-worker";

/// Maximum bytes in one request or reply packet.
pub const MAX_PACKET_BYTES: usize = protocol::MAX_BULK_BYTES;
