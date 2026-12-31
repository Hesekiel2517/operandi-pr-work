// SPDX-License-Identifier: MIT
// Part of the Operandi kit SDK; see LICENSE in this crate and LICENSE-SDK.

//! Write modeling tools and Mesh Stack steps for Operandi in Rust.
//!
//! A tool is one function. It gets a [`Call`] (the mesh, the values in **Tool
//! Properties**, the falloff) and gives back an [`Edit`]: what it changed.
//! [`export!`] makes the functions visible to Operandi. There is no unsafe
//! code to write.
//!
//! ```
//! use operandi_kit::{Call, Edit, Result};
//!
//! operandi_kit::export!(lift);
//!
//! /// Moves the selected polygons up.
//! fn lift(call: &Call) -> Result<Edit> {
//!     let mesh = call.mesh();
//!     let height = call.number("height")?;
//!     let mut edit = mesh.edit();
//!     for point in mesh.chosen_points() {
//!         edit.points_mut()[point as usize][1] += height * mesh.falloff(point);
//!     }
//!     Ok(edit)
//! }
//! # fn main() {}
//! ```
//!
//! The kit's `kit.toml` names the function (`evaluate = "lift"`), and its
//! crate is a `cdylib`. The guide page "Tools in Rust"
//! (`docs/guide/src/kits/rust-tools.md`) goes through a whole kit, and
//! `examples/kits/rust_demo` is one to copy.
//!
//! **Experimental**, like the C interface underneath
//! (`operandi_kit_v4.h`): it may change until it is declared stable, and a
//! kit may have to be built again for a newer Operandi. A kit built for
//! another revision is turned down in words, never called.
//!
//! Don't print to standard output (`println!`): in a kit's process that is
//! the line to Operandi, and stray text on it stops the kit.

#[cfg(target_endian = "big")]
compile_error!("Mesh packets are little endian; this crate reads them in place.");

mod call;
mod edit;
mod entry;
mod error;
#[cfg(feature = "events")]
mod event;
mod mesh;
mod numbers;

pub use call::{Call, LinkedItem};
pub use edit::{Edit, Polygons};
pub use error::{Error, Result};
#[cfg(feature = "events")]
pub use event::{Answer, Event, Mark, NewItem, Plan};
pub use mesh::{Domain, Map, Mesh, Selection};
pub use numbers::Plain;
pub use operandi_kit_api::abi::{Frame, Plane};
pub use operandi_kit_api::identity::ItemId;
#[cfg(feature = "events")]
pub use operandi_kit_api::interaction::ThemeRole;
/// Numbers for [`Mesh::kind`], [`Mesh::stream`] and [`Edit::set_stream`].
pub use operandi_kit_api::mesh_packet::{NONE, face_flag, face_kind, stream};
#[cfg(feature = "events")]
pub use operandi_kit_api::tool_event::{EventHit, EventKind, EventRay, ItemRef};

/// What [`export!`] writes into a kit. Not for calling by hand.
#[doc(hidden)]
pub mod __private {
    pub use crate::entry::{open, run};
    #[cfg(feature = "events")]
    pub use crate::event::hear;
    pub use operandi_kit_api::abi::{HostV4, KitV4, MeshCall, Status, ToolEventCall};
}

/// Makes a kit's functions visible to Operandi, under the names its
/// `kit.toml` uses for them. Write it once, in the crate's `lib.rs`:
///
/// ```
/// # use operandi_kit::{Call, Edit, Result};
/// operandi_kit::export!(lift, poke);
///
/// fn lift(call: &Call) -> Result<Edit> {
///     Ok(call.mesh().edit())
/// }
/// # fn poke(call: &Call) -> Result<Edit> { Ok(call.mesh().edit()) }
/// # fn main() {}
/// ```
///
/// Tools that hear clicks (`events` in `kit.toml`) come after the others and
/// a semicolon. Their functions take the [`Event`] too, and a state of any
/// type that [serde](https://serde.rs) can write and read:
///
/// ```
/// # use operandi_kit::{Answer, Call, Edit, Event, Result};
/// operandi_kit::export!(lift; events: pin, brush);
///
/// fn pin(event: &Event, call: &Call, pins: &mut Vec<[f64; 3]>) -> Result<Answer> {
///     Ok(Answer::new())
/// }
/// # fn brush(_: &Event, _: &Call, _: &mut u8) -> Result<Answer> { Ok(Answer::new()) }
/// # fn lift(call: &Call) -> Result<Edit> { Ok(call.mesh().edit()) }
/// # fn main() {}
/// ```
///
/// A kit with nothing else writes `export!(events: pin)`.
#[macro_export]
macro_rules! export {
    (events: $($event:ident),+ $(,)?) => {
        $crate::export!(; events: $($event),+);
    };
    ($($name:ident),+ $(,)?) => {
        $crate::export!($($name),+; events:);
    };
    ($($name:ident),* $(,)?; events: $($event:ident),* $(,)?) => {
        /// Operandi calls this once, when it starts the kit.
        ///
        /// # Safety
        ///
        /// Only Operandi calls it, with the tables of the Kit API.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn op_kit_open(
            host: *const $crate::__private::HostV4,
            kit: *mut $crate::__private::KitV4,
        ) -> $crate::__private::Status {
            // SAFETY: Operandi gives both tables as the Kit API says.
            unsafe { $crate::__private::open(host, kit) }
        }

        $(const _: () = {
            #[unsafe(export_name = concat!("op_mesh_evaluate_", stringify!($name)))]
            unsafe extern "C" fn evaluate(
                host: *const $crate::__private::HostV4,
                call: *const $crate::__private::MeshCall,
            ) -> $crate::__private::Status {
                // SAFETY: Operandi gives both tables as the Kit API says.
                unsafe { $crate::__private::run(host, call, stringify!($name), $name) }
            }
        };)*

        $(const _: () = {
            #[unsafe(export_name = concat!("op_tool_event_", stringify!($event)))]
            unsafe extern "C" fn hear(
                host: *const $crate::__private::HostV4,
                event: *const $crate::__private::ToolEventCall,
            ) -> $crate::__private::Status {
                // SAFETY: Operandi gives both tables as the Kit API says.
                unsafe { $crate::__private::hear(host, event, stringify!($event), $event) }
            }
        };)*
    };
}
