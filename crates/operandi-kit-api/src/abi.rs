//! Native bootstrap tables. Pointers are local to the worker process.
use crate::identity::ItemId;
use std::mem::{offset_of, size_of};

pub const MAJOR: u16 = 4;
pub const MINOR: u16 = 0;
pub const CAPABILITY_INTRODUCED_IN: u16 = 0;

/// An integer status can safely carry a code added in a later minor.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status(pub u32);

impl Status {
    pub const OK: Self = Self(0);
    pub const INCOMPATIBLE: Self = Self(1);
    pub const UNAVAILABLE: Self = Self(2);
    pub const INVALID_INPUT: Self = Self(3);
    pub const BUFFER_TOO_SMALL: Self = Self(4);
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableHeader {
    pub byte_size: u32,
    pub api_major: u16,
    pub api_minor: u16,
}

impl TableHeader {
    pub fn supports(self, introduced_in: u16, end: usize) -> bool {
        self.api_major == MAJOR
            && self.api_minor >= introduced_in
            && end >= size_of::<Self>()
            && self.byte_size as usize >= end
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Text {
    pub data: *const u8,
    pub count: u64,
}

#[repr(C)]
pub struct Span<T> {
    pub data: *const T,
    pub count: u64,
}

#[repr(C)]
pub struct Buffer<T> {
    pub data: *mut T,
    pub capacity: u64,
}

/// Values are tagged at the native boundary. Consumers check the tag before reading the payload.
#[repr(C)]
#[derive(Clone, Copy)]
pub union ValuePayload {
    pub boolean: u8,
    pub integer: i64,
    pub number: f64,
    pub text: Text,
    pub item: ItemId,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct TaggedValue {
    pub tag: u32,
    pub payload: ValuePayload,
}

impl TaggedValue {
    pub const BOOL: u32 = 1;
    pub const INTEGER: u32 = 2;
    pub const NUMBER: u32 = 3;
    pub const TEXT: u32 = 4;
    pub const ITEM: u32 = 5;
}

#[repr(C)]
pub struct Limit {
    pub name: Text,
    pub value: u64,
}

#[repr(C)]
pub struct CapabilityInfo {
    pub minor: u32,
    pub limit_count: u32,
}

pub type QueryCapability =
    unsafe extern "C" fn(Text, u32, Buffer<Limit>, *mut CapabilityInfo) -> Status;

#[repr(C)]
pub struct HostV4 {
    pub header: TableHeader,
    pub capability: Option<QueryCapability>,
}

impl HostV4 {
    pub const CAPABILITY_END: usize =
        offset_of!(Self, capability) + size_of::<Option<QueryCapability>>();

    /// # Safety
    ///
    /// The caller supplies an aligned, initialized header and readable storage
    /// through the advertised prefix. Future slots may lie beyond that prefix.
    pub unsafe fn capability_at(host: *const Self) -> Option<QueryCapability> {
        // SAFETY: only read the header until size and version cover the slot.
        let header = unsafe { (&raw const (*host).header).read() };
        if !header.supports(CAPABILITY_INTRODUCED_IN, Self::CAPABILITY_END) {
            return None;
        }
        // SAFETY: the checked prefix covers the initialized nullable function pointer.
        unsafe { (&raw const (*host).capability).read() }
    }
}

#[repr(C)]
pub struct KitV4 {
    pub header: TableHeader,
}

pub type OpenKit = unsafe extern "C" fn(*const HostV4, *mut KitV4) -> Status;

/// Optional `op_mesh_positions_<callback>` symbol requested by the manifest.
/// JSON arguments and input bytes live for the call. On success the kit fills
/// the entire host-owned XYZ buffer. It must not retain any of the pointers.
pub type EvaluatePositions = unsafe extern "C" fn(Text, Span<u8>, Buffer<u8>) -> Status;
