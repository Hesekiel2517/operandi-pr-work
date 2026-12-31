// SPDX-License-Identifier: MIT
//! Rows of numbers as bytes and back, without copying them.
use operandi_kit_api::mesh_packet::{Element, Number, Stream};

mod sealed {
    pub trait Sealed {}
    impl Sealed for u8 {}
    impl Sealed for u32 {}
    impl Sealed for u64 {}
    impl Sealed for f64 {}
}

/// A number type a mesh's arrays hold: `u8`, `u32`, `u64` or `f64`. Each is
/// plain bytes without gaps, and any bytes are one.
pub trait Plain: Number + sealed::Sealed + 'static {}
impl Plain for u8 {}
impl Plain for u32 {}
impl Plain for u64 {}
impl Plain for f64 {}

/// The rows of `stream`, where they lie in `packet`. `None` when it holds
/// another number type or width, or is only marked keep.
///
/// `stream` comes from a checked [`Packet`](operandi_kit_api::mesh_packet::Packet)
/// of the same bytes; a wrong one panics.
pub(crate) fn rows_of<'a, T: Plain, const N: usize>(
    packet: &'a [u8],
    stream: &Stream,
) -> Option<&'a [[T; N]]> {
    if stream.keeps() || stream.element != Some(T::ELEMENT) || stream.width as usize != N {
        return None;
    }
    let (start, rows) = (stream.offset as usize, stream.rows as usize);
    let bytes = &packet[start..][..rows * size_of::<[T; N]>()];
    let data = bytes.as_ptr().cast::<[T; N]>();
    assert!(data.is_aligned(), "a mesh packet starts at a multiple of 8");
    // SAFETY: the bytes are borrowed for 'a, long enough for `rows` rows and
    // aligned (both checked above), and any bytes are a valid `Plain` number.
    Some(unsafe { std::slice::from_raw_parts(data, rows) })
}

/// Rows a result will have, of any type and width.
pub(crate) trait Rows {
    fn element(&self) -> Element;
    fn width(&self) -> u32;
    fn count(&self) -> usize;
    fn bytes(&self) -> &[u8];
}

impl<T: Plain, const N: usize> Rows for Vec<[T; N]> {
    fn element(&self) -> Element {
        T::ELEMENT
    }
    fn width(&self) -> u32 {
        N as u32
    }
    fn count(&self) -> usize {
        self.len()
    }
    fn bytes(&self) -> &[u8] {
        // SAFETY: arrays of `Plain` numbers have no gaps, so every byte of
        // the vector's rows is initialized; the borrow keeps them alive.
        unsafe { std::slice::from_raw_parts(self.as_ptr().cast(), size_of_val(self.as_slice())) }
    }
}
