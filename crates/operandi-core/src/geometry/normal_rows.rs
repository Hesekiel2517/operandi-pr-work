//! Compact storage for a polygon's authored normals, one per corner.
//!
//! A vertex normal map used to be `Vec<Vec<Option<DVec3>>>`: a heap block
//! per polygon and 32 bytes a corner. A 47-million-triangle import with
//! normals then cost about 7 GB and tens of millions of small blocks,
//! which Windows' allocator handles badly (2026-12-05). Here a corner is
//! 12 bytes (`CornerNormal`) and a polygon of up to four corners keeps
//! them inside its row (`NormalRow`), so a map of triangles and quads is
//! one block for the whole mesh.
//!
//! Normals are kept at single precision: about seven digits, which is what
//! the graphics card and the renderer read them at anyway. Scene files
//! keep their shape (a list per polygon of `[x, y, z]` or `null`), so
//! older files open and older builds open new files.
use glam::DVec3;
use serde::de::{SeqAccess, Visitor};
use serde::ser::SerializeSeq;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::ops::{Deref, DerefMut};

/// The bit pattern of `x` that marks a corner with no authored normal: a
/// quiet NaN with a payload no arithmetic produces. A normal that really
/// holds NaN is stored with the standard NaN (`f32::NAN`) instead, so it is
/// still seen (and refused by `MeshAttributes::validate`) rather than
/// mistaken for "absent".
const ABSENT_BITS: u32 = 0x7FC0_0A55;

/// One corner's authored normal, or none. 12 bytes.
#[derive(Clone, Copy)]
pub struct CornerNormal([f32; 3]);

impl CornerNormal {
    /// A corner with no authored normal.
    pub const NONE: Self = Self([f32::from_bits(ABSENT_BITS), 0.0, 0.0]);

    /// A corner with normal `n`, rounded to single precision.
    pub fn new(n: DVec3) -> Self {
        let mut x = n.x as f32;
        if x.is_nan() {
            // Never the absent marker, whatever payload the cast produced.
            x = f32::NAN;
        }
        Self([x, n.y as f32, n.z as f32])
    }

    pub fn is_none(self) -> bool {
        self.0[0].to_bits() == ABSENT_BITS
    }

    pub fn is_some(self) -> bool {
        !self.is_none()
    }

    /// The normal, or `None` where the corner has none.
    pub fn get(self) -> Option<DVec3> {
        self.is_some().then(|| {
            DVec3::new(
                f64::from(self.0[0]),
                f64::from(self.0[1]),
                f64::from(self.0[2]),
            )
        })
    }

    /// The stored numbers at single precision, or `None`.
    pub fn get_f32(self) -> Option<[f32; 3]> {
        self.is_some().then_some(self.0)
    }

    /// The normal after `f`, an absent corner staying absent.
    pub fn map(self, f: impl FnOnce(DVec3) -> DVec3) -> Self {
        self.get().map(f).into()
    }
}

impl Default for CornerNormal {
    fn default() -> Self {
        Self::NONE
    }
}

impl From<DVec3> for CornerNormal {
    fn from(n: DVec3) -> Self {
        Self::new(n)
    }
}

impl From<Option<DVec3>> for CornerNormal {
    fn from(n: Option<DVec3>) -> Self {
        n.map_or(Self::NONE, Self::new)
    }
}

impl From<CornerNormal> for Option<DVec3> {
    fn from(n: CornerNormal) -> Self {
        n.get()
    }
}

/// `corner.into_iter()` gives the normal when there is one, as an `Option`
/// does, so `row.iter().flatten()` walks a row's authored normals.
impl IntoIterator for CornerNormal {
    type Item = DVec3;
    type IntoIter = std::option::IntoIter<DVec3>;
    fn into_iter(self) -> Self::IntoIter {
        self.get().into_iter()
    }
}

impl IntoIterator for &CornerNormal {
    type Item = DVec3;
    type IntoIter = std::option::IntoIter<DVec3>;
    fn into_iter(self) -> Self::IntoIter {
        self.get().into_iter()
    }
}

/// Equal as `Option<DVec3>` values are: absent equals absent, 0.0 equals
/// -0.0, and a NaN equals nothing.
impl PartialEq for CornerNormal {
    fn eq(&self, other: &Self) -> bool {
        self.get_f32() == other.get_f32()
    }
}

impl PartialEq<Option<DVec3>> for CornerNormal {
    fn eq(&self, other: &Option<DVec3>) -> bool {
        *self == Self::from(*other)
    }
}

impl fmt::Debug for CornerNormal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.get_f32().fmt(f)
    }
}

impl Serialize for CornerNormal {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        // `[x, y, z]` or `null`, as `Option<DVec3>` was written. Written at
        // single precision so 0.1 stays "0.1" in the file.
        self.get_f32().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for CornerNormal {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // Read at double precision: files from before this type hold
        // every digit of an f64.
        Ok(Option::<[f64; 3]>::deserialize(deserializer)?
            .map(DVec3::from_array)
            .into())
    }
}

/// How many corners a row keeps inside itself. Triangles and quads are
/// nearly every polygon of a real mesh; a bigger polygon's row goes on the
/// heap like a `Vec`.
const INLINE_CORNERS: usize = 4;

#[derive(Clone)]
enum Corners {
    Inline {
        len: u8,
        slots: [CornerNormal; INLINE_CORNERS],
    },
    Heap(Vec<CornerNormal>),
}

/// One polygon's normals, a `CornerNormal` per corner in corner order.
/// Reads and in-place edits go through the slice it derefs to
/// (`row[c]`, `row.len()`, `row.reverse()`, `row.rotate_left(n)` ...).
#[derive(Clone)]
pub struct NormalRow(Corners);

impl NormalRow {
    /// An empty row.
    pub const fn new() -> Self {
        Self(Corners::Inline {
            len: 0,
            slots: [CornerNormal::NONE; INLINE_CORNERS],
        })
    }

    /// A row of `corners` corners, none with an authored normal.
    pub fn absent(corners: usize) -> Self {
        if corners <= INLINE_CORNERS {
            Self(Corners::Inline {
                len: corners as u8,
                slots: [CornerNormal::NONE; INLINE_CORNERS],
            })
        } else {
            Self(Corners::Heap(vec![CornerNormal::NONE; corners]))
        }
    }

    /// A row with the same normal at every corner.
    pub fn filled(corners: usize, normal: impl Into<CornerNormal>) -> Self {
        let mut row = Self::absent(corners);
        row.fill(normal.into());
        row
    }

    /// Each corner's normal as an `Option`, in corner order.
    pub fn normals(&self) -> impl ExactSizeIterator<Item = Option<DVec3>> + '_ {
        self.iter().map(|n| n.get())
    }

    /// The row as the plain list it used to be.
    pub fn to_options(&self) -> Vec<Option<DVec3>> {
        self.normals().collect()
    }

    /// Adds a corner at the end.
    pub fn push(&mut self, normal: impl Into<CornerNormal>) {
        let at = self.len();
        self.insert(at, normal);
    }

    /// Adds a corner before corner `at` (`at == len` adds at the end).
    /// Panics past the end, as `Vec::insert` does.
    pub fn insert(&mut self, at: usize, normal: impl Into<CornerNormal>) {
        let normal = normal.into();
        match &mut self.0 {
            Corners::Inline { len, slots } if (*len as usize) < INLINE_CORNERS => {
                let old = *len as usize;
                assert!(at <= old, "insert past the end of a normal row");
                slots.copy_within(at..old, at + 1);
                slots[at] = normal;
                *len += 1;
            }
            Corners::Inline { slots, .. } => {
                let mut list = slots.to_vec();
                list.insert(at, normal);
                self.0 = Corners::Heap(list);
            }
            Corners::Heap(list) => list.insert(at, normal),
        }
    }

    /// Takes corner `at` out and returns its normal. Panics past the end,
    /// as `Vec::remove` does.
    pub fn remove(&mut self, at: usize) -> CornerNormal {
        match &mut self.0 {
            Corners::Inline { len, slots } => {
                let old = *len as usize;
                assert!(at < old, "remove past the end of a normal row");
                let taken = slots[at];
                slots.copy_within(at + 1..old, at);
                slots[old - 1] = CornerNormal::NONE;
                *len -= 1;
                taken
            }
            Corners::Heap(list) => list.remove(at),
        }
    }

    /// Drops every corner from `len` on.
    pub fn truncate(&mut self, len: usize) {
        while self.len() > len {
            self.remove(self.len() - 1);
        }
    }
}

impl Default for NormalRow {
    fn default() -> Self {
        Self::new()
    }
}

impl Deref for NormalRow {
    type Target = [CornerNormal];
    fn deref(&self) -> &[CornerNormal] {
        match &self.0 {
            Corners::Inline { len, slots } => &slots[..*len as usize],
            Corners::Heap(list) => list,
        }
    }
}

impl DerefMut for NormalRow {
    fn deref_mut(&mut self) -> &mut [CornerNormal] {
        match &mut self.0 {
            Corners::Inline { len, slots } => &mut slots[..*len as usize],
            Corners::Heap(list) => list,
        }
    }
}

impl<N: Into<CornerNormal>> FromIterator<N> for NormalRow {
    fn from_iter<I: IntoIterator<Item = N>>(iter: I) -> Self {
        let mut row = Self::new();
        for n in iter {
            row.push(n);
        }
        row
    }
}

impl<N: Into<CornerNormal>> Extend<N> for NormalRow {
    fn extend<I: IntoIterator<Item = N>>(&mut self, iter: I) {
        for n in iter {
            self.push(n);
        }
    }
}

impl From<Vec<Option<DVec3>>> for NormalRow {
    fn from(list: Vec<Option<DVec3>>) -> Self {
        list.into_iter().collect()
    }
}

impl From<&[Option<DVec3>]> for NormalRow {
    fn from(list: &[Option<DVec3>]) -> Self {
        list.iter().copied().collect()
    }
}

impl<'a> IntoIterator for &'a NormalRow {
    type Item = &'a CornerNormal;
    type IntoIter = std::slice::Iter<'a, CornerNormal>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'a> IntoIterator for &'a mut NormalRow {
    type Item = &'a mut CornerNormal;
    type IntoIter = std::slice::IterMut<'a, CornerNormal>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

/// Rows are equal when their corners are, however each is stored.
impl PartialEq for NormalRow {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl PartialEq<Vec<Option<DVec3>>> for NormalRow {
    fn eq(&self, other: &Vec<Option<DVec3>>) -> bool {
        self.len() == other.len() && self.iter().zip(other).all(|(a, b)| a == b)
    }
}

impl fmt::Debug for NormalRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

impl Serialize for NormalRow {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(self.len()))?;
        for n in self.iter() {
            seq.serialize_element(n)?;
        }
        seq.end()
    }
}

impl<'de> Deserialize<'de> for NormalRow {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Row;
        impl<'de> Visitor<'de> for Row {
            type Value = NormalRow;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a polygon's normals: a list of [x, y, z] or null")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<NormalRow, A::Error> {
                let mut row = NormalRow::new();
                while let Some(n) = seq.next_element::<CornerNormal>()? {
                    row.push(n);
                }
                Ok(row)
            }
        }
        deserializer.deserialize_seq(Row)
    }
}

/// One polygon's per-corner values of any map: a plain list, or a
/// `NormalRow`. Lets the helpers that rebuild every corner map (pick these
/// corners, reverse that polygon) take a normal map like the others.
pub trait CornerRow:
    Clone + DerefMut<Target = [<Self as CornerRow>::Corner]> + FromIterator<Self::Corner>
{
    type Corner: Clone;

    /// A row of `corners` corners with nothing assigned.
    fn absent(corners: usize) -> Self
    where
        Self::Corner: Default,
    {
        std::iter::repeat_with(Self::Corner::default)
            .take(corners)
            .collect()
    }
}

impl<T: Clone> CornerRow for Vec<T> {
    type Corner = T;
}

impl CornerRow for NormalRow {
    type Corner = CornerNormal;
}

/// A normal map as the plain lists it used to be, for code written for
/// every kind of corner map. It costs a heap block a polygon, so not for
/// whole imported meshes on a hot path.
pub fn normal_rows_to_options(rows: &[NormalRow]) -> Vec<Vec<Option<DVec3>>> {
    rows.iter().map(NormalRow::to_options).collect()
}

/// A normal map from plain lists.
pub fn normal_rows_from_options(rows: Vec<Vec<Option<DVec3>>>) -> Vec<NormalRow> {
    rows.into_iter().map(NormalRow::from).collect()
}

/// A row with no authored normal for each of `faces`' polygons.
pub fn absent_normal_rows(faces: &[crate::Face]) -> Vec<NormalRow> {
    faces
        .iter()
        .map(|f| NormalRow::absent(f.vertices.len()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The point of the type: a triangle or quad costs no heap block and
    /// under half of the old row (a 24-byte `Vec` plus 32 bytes a corner).
    #[test]
    fn a_row_is_small_and_a_corner_is_twelve_bytes() {
        assert_eq!(size_of::<CornerNormal>(), 12);
        assert!(size_of::<NormalRow>() <= 56, "{}", size_of::<NormalRow>());
        let old_triangle = size_of::<Vec<Option<DVec3>>>() + 3 * size_of::<Option<DVec3>>();
        assert!(size_of::<NormalRow>() * 2 < old_triangle);
    }

    #[test]
    fn a_corner_keeps_absent_apart_from_every_number() {
        assert_eq!(CornerNormal::NONE.get(), None);
        assert_eq!(CornerNormal::default().get(), None);
        assert_eq!(CornerNormal::from(None).get(), None);
        assert_eq!(CornerNormal::new(DVec3::Z).get(), Some(DVec3::Z));
        assert_eq!(CornerNormal::new(DVec3::ZERO).get(), Some(DVec3::ZERO));
        // A NaN normal is still a (bad) normal, so validation can refuse it.
        let nan = CornerNormal::new(DVec3::new(f64::NAN, 0.0, 0.0));
        assert!(nan.is_some());
        assert!(!nan.get().unwrap().is_finite());
        assert_ne!(nan, nan);
        assert_eq!(CornerNormal::NONE, CornerNormal::NONE);
        assert_eq!(CornerNormal::new(DVec3::X), Some(DVec3::X));
        assert_ne!(CornerNormal::new(DVec3::X), None);
    }

    #[test]
    fn a_corner_rounds_to_single_precision() {
        let n = DVec3::new(0.1, 0.2, 0.3).normalize();
        let kept = CornerNormal::new(n).get().unwrap();
        assert!((kept - n).length() < 1e-7);
        // Storing what was read back changes nothing more.
        assert_eq!(CornerNormal::new(kept).get(), Some(kept));
    }

    #[test]
    fn rows_edit_like_lists_at_every_size() {
        let n = |i: usize| Some(DVec3::splat(i as f64));
        for size in 0..9 {
            let list: Vec<Option<DVec3>> = (0..size).map(n).collect();
            let mut row = NormalRow::from(list.clone());
            assert_eq!(row.to_options(), list);
            assert_eq!(row, list);
            assert_eq!(row.len(), size);
            // Insert and remove at every place, crossing the inline limit.
            for at in 0..=size {
                let mut grown = row.clone();
                let mut want = list.clone();
                grown.insert(at, None);
                want.insert(at, None);
                assert_eq!(grown.to_options(), want);
                assert_eq!(grown.remove(at).get(), None);
                assert_eq!(grown, row);
            }
            row.reverse();
            let mut want = list.clone();
            want.reverse();
            assert_eq!(row.to_options(), want);
            row.truncate(1);
            assert_eq!(row.len(), size.min(1));
        }
        assert_eq!(NormalRow::absent(3).to_options(), vec![None; 3]);
        assert_eq!(NormalRow::absent(7).to_options(), vec![None; 7]);
        assert_eq!(
            NormalRow::filled(5, DVec3::Y).to_options(),
            vec![Some(DVec3::Y); 5]
        );
        assert_eq!(NormalRow::default().len(), 0);
    }

    /// Rows compare by their corners: a quad that grew to five corners and
    /// shrank back is on the heap, and still equals an inline quad.
    #[test]
    fn equal_rows_are_equal_however_they_are_stored() {
        let inline = NormalRow::filled(4, DVec3::X);
        let mut heap = inline.clone();
        heap.push(None);
        heap.remove(4);
        assert_eq!(inline, heap);
        assert_ne!(inline, NormalRow::filled(3, DVec3::X));
    }

    /// Scene files keep the shape `Vec<Vec<Option<DVec3>>>` wrote, both
    /// ways: old text reads into rows, and rows write text the old type
    /// reads.
    #[test]
    fn rows_read_and_write_the_old_file_shape() {
        let old: Vec<Vec<Option<DVec3>>> = vec![
            vec![Some(DVec3::new(0.0, 0.5, -1.0)), None, Some(DVec3::Z)],
            vec![],
            vec![Some(DVec3::X); 6],
        ];
        let old_text = serde_json::to_string(&old).unwrap();
        let rows: Vec<NormalRow> = serde_json::from_str(&old_text).unwrap();
        assert_eq!(rows.len(), 3);
        for (row, list) in rows.iter().zip(&old) {
            assert_eq!(row, list);
        }
        let new_text = serde_json::to_string(&rows).unwrap();
        let back: Vec<Vec<Option<DVec3>>> = serde_json::from_str(&new_text).unwrap();
        assert_eq!(back, old);
        // Single precision keeps short numbers short in the file.
        let tenth = vec![NormalRow::filled(1, DVec3::new(0.1, 0.0, 0.0))];
        assert_eq!(serde_json::to_string(&tenth).unwrap(), "[[[0.1,0.0,0.0]]]");
        let again: Vec<NormalRow> = serde_json::from_str("[[[0.1,0.0,0.0]]]").unwrap();
        assert_eq!(again, tenth);
    }
}
