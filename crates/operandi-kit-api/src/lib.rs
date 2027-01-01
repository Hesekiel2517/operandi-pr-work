// SPDX-License-Identifier: MIT
// Part of the Operandi kit SDK; see LICENSE in this crate and LICENSE-SDK.

//! Shared vocabulary for the API 4 host, worker and SDK.

pub mod abi;
#[cfg(feature = "wire")]
pub mod capability;
#[cfg(feature = "wire")]
pub mod event;
#[cfg(feature = "wire")]
pub mod fixture;
pub mod identity;
#[cfg(feature = "wire")]
pub mod interaction;
pub mod mesh_packet;
#[cfg(feature = "wire")]
pub mod tool_event;
#[cfg(feature = "wire")]
pub mod value;

/// The manifest version that opts into the worker contract.
pub const MANIFEST_API: u32 = 4;
