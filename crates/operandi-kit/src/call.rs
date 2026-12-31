// SPDX-License-Identifier: MIT
//! What a tool's function is called with.
use crate::edit::Edit;
use crate::error::{Error, Result};
use crate::mesh::Mesh;
use operandi_kit_api::abi::{
    Frame, MESH_EVALUATE_INTRODUCED_IN, MeshCall, NamedValue, Plane, Span, TaggedValue, Text,
};
use operandi_kit_api::identity::ItemId;
use operandi_kit_api::mesh_packet::{MAIN, Packet, stream};
use std::sync::OnceLock;

/// One call of a tool or step: its mesh, its values and what Operandi knows
/// around them. It lives until the function returns, and threads can share
/// it.
pub struct Call<'a> {
    packet: Packet<'a>,
    bytes: &'a [u8],
    values: Vec<(&'a str, Value<'a>)>,
    flags: u32,
    seconds: f64,
    action_center: Frame,
    symmetry: Plane,
}

/// A mesh item that a step's `item` or `items` field points at.
pub struct LinkedItem<'a> {
    pub id: ItemId,
    pub name: &'a str,
    /// The item's world matrix, column by column.
    pub world: [f64; 16],
    /// Its mesh, already in the space of the call's own mesh.
    pub mesh: Mesh<'a>,
}

#[derive(Clone, Copy)]
enum Value<'a> {
    Bool(bool),
    Integer(i64),
    Number(f64),
    Text(&'a str),
    Item(ItemId),
    Items(&'a [ItemId]),
}

/// # Safety
///
/// `span` points at `count` readable values that live for 'a, or is empty.
pub(crate) unsafe fn slice<'a, T>(span: Span<T>) -> &'a [T] {
    if span.data.is_null() || span.count == 0 {
        return &[];
    }
    // SAFETY: the caller's promise.
    unsafe { std::slice::from_raw_parts(span.data, span.count as usize) }
}

/// # Safety
///
/// As [`slice`].
pub(crate) unsafe fn text<'a>(text: Text) -> &'a str {
    let Text { data, count } = text;
    // SAFETY: the caller's promise.
    std::str::from_utf8(unsafe { slice(Span { data, count }) }).unwrap_or_default()
}

/// # Safety
///
/// `value` is one Operandi filled in, and what it points at lives for 'a.
unsafe fn value<'a>(value: &NamedValue) -> Option<(&'a str, Value<'a>)> {
    let payload = value.value.payload;
    // SAFETY: the tag says which field of the payload is set, and the caller
    // promises what the pointers in it need.
    unsafe {
        let read = match value.value.tag {
            TaggedValue::BOOL => Value::Bool(payload.boolean != 0),
            TaggedValue::INTEGER => Value::Integer(payload.integer),
            TaggedValue::NUMBER => Value::Number(payload.number),
            TaggedValue::TEXT => Value::Text(text(payload.text)),
            TaggedValue::ITEM => Value::Item(payload.item),
            TaggedValue::ITEMS => Value::Items(slice(payload.items)),
            // A later version's kind of value.
            _ => return None,
        };
        Some((text(value.key), read))
    }
}

/// A mesh packet without points, at a multiple of 8.
fn empty_mesh() -> &'static [u8] {
    static EMPTY: OnceLock<Vec<u64>> = OnceLock::new();
    let words = EMPTY.get_or_init(|| {
        let mesh = Edit::new().packed();
        let mut bytes = vec![0; mesh.bytes];
        mesh.write(&mut bytes);
        let words = bytes.as_chunks().0.iter();
        words.map(|word| u64::from_ne_bytes(*word)).collect()
    });
    // SAFETY: the numbers' bytes, which live as long as the program.
    unsafe { std::slice::from_raw_parts(words.as_ptr().cast(), size_of_val(words.as_slice())) }
}

impl<'a> Call<'a> {
    /// # Safety
    ///
    /// `raw` is the call Operandi made, as the Kit API describes it, and
    /// lives for 'a with everything it points at.
    pub(crate) unsafe fn read(raw: *const MeshCall) -> Result<Self> {
        // SAFETY: every call starts with a header.
        let header = unsafe { (&raw const (*raw).header).read() };
        if !header.supports(MESH_EVALUATE_INTRODUCED_IN, size_of::<MeshCall>()) {
            return Err("This kit was built for another version of Operandi".into());
        }
        // SAFETY: the header says the whole struct is there.
        let raw = unsafe { &*raw };
        // SAFETY: the caller's promise covers what `raw` points at.
        let (bytes, values) = unsafe {
            let values: &'a [NamedValue] = slice(raw.values);
            let values = values.iter().filter_map(|named| value(named)).collect();
            (slice(raw.mesh), values)
        };
        // A tool that hears clicks has a mesh only with `mesh = true`.
        let bytes = if bytes.is_empty() {
            empty_mesh()
        } else {
            bytes
        };
        Ok(Self {
            packet: Packet::read(bytes)?,
            bytes,
            values,
            flags: raw.flags,
            seconds: raw.seconds,
            action_center: raw.action_center,
            symmetry: raw.symmetry,
        })
    }

    /// The mesh from before the tool, never the last result: work out the
    /// whole change every time. A tool that hears clicks has one with
    /// `mesh = true` in its table, and an empty one without.
    pub fn mesh(&self) -> Mesh<'_> {
        self.mesh_at(MAIN)
    }

    /// The items a step is linked to, each with its mesh.
    pub fn linked_items(&self) -> Vec<LinkedItem<'_>> {
        let item = |index| {
            let mesh = self.mesh_at(index);
            let id = mesh.stream::<u64, 1>(stream::ITEM_ID)?.first()?[0];
            let entry = self.packet.find(index, stream::ITEM_ID)?;
            Some(LinkedItem {
                id: ItemId(id),
                name: self.packet.name(entry),
                world: *mesh.stream::<f64, 16>(stream::ITEM_WORLD)?.first()?,
                mesh,
            })
        };
        (MAIN + 1..self.packet.meshes).filter_map(item).collect()
    }

    /// The value of a `distance` (meters), `angle` (radians), `percent` (0.5
    /// for 50%) or `number` field. An error when `kit.toml` declares no such
    /// field for this tool.
    pub fn number(&self, key: &str) -> Result<f64> {
        match self.value(key) {
            Some(Value::Number(number)) => Ok(number),
            Some(Value::Integer(integer)) => Ok(integer as f64),
            _ => Err(missing("number", key)),
        }
    }

    /// The value of a `count` field, or the place of a `choice` in its
    /// `choices`, from 0.
    pub fn integer(&self, key: &str) -> Result<i64> {
        match self.value(key) {
            Some(Value::Integer(integer)) => Ok(integer),
            _ => Err(missing("whole number or choice", key)),
        }
    }

    /// The value of a `check` field.
    pub fn check(&self, key: &str) -> Result<bool> {
        match self.value(key) {
            Some(Value::Bool(on)) => Ok(on),
            _ => Err(missing("check", key)),
        }
    }

    /// The value of a `text` field.
    pub fn text(&self, key: &str) -> Result<&'a str> {
        match self.value(key) {
            Some(Value::Text(text)) => Ok(text),
            _ => Err(missing("text", key)),
        }
    }

    /// The item an `item` field points at, or `None` when nothing is picked.
    pub fn item(&self, key: &str) -> Option<ItemId> {
        match self.value(key) {
            Some(Value::Item(item)) => Some(item),
            _ => None,
        }
    }

    /// The items an `items` field points at.
    pub fn items(&self, key: &str) -> &'a [ItemId] {
        match self.value(key) {
            Some(Value::Items(items)) => items,
            _ => &[],
        }
    }

    /// The scene time, for a tool or step with `time = true`.
    pub fn seconds(&self) -> Option<f64> {
        self.has(MeshCall::TIME).then_some(self.seconds)
    }

    /// The Action Center, for a tool with that layer: a position and three
    /// axes, in the mesh's own space.
    pub fn action_center(&self) -> Option<Frame> {
        self.has(MeshCall::ACTION_CENTER)
            .then_some(self.action_center)
    }

    /// The mirror plane, for a tool with the `"symmetry"` layer while
    /// **Symmetry** is on. Operandi doesn't mirror the result for you.
    pub fn symmetry(&self) -> Option<Plane> {
        self.has(MeshCall::SYMMETRY).then_some(self.symmetry)
    }

    /// Whether this is a tool in use and not a Mesh Stack step.
    pub fn is_tool(&self) -> bool {
        self.has(MeshCall::TOOL)
    }

    fn has(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }

    fn mesh_at(&self, index: u32) -> Mesh<'_> {
        Mesh {
            packet: &self.packet,
            bytes: self.bytes,
            index,
        }
    }

    fn value(&self, key: &str) -> Option<Value<'a>> {
        let found = self.values.iter().find(|(own, _)| *own == key);
        found.map(|(_, value)| *value)
    }
}

/// A mistake in the kit, so it names the key.
fn missing(what: &str, key: &str) -> Error {
    Error::new(format!("The kit.toml has no {what} called \"{key}\" here"))
}
