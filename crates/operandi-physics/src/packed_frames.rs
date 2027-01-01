//! Points that move, packed: every point's place once per whole frame,
//! in one block of raw `f32`s that the setup, its copies and the solver
//! share. A detailed mesh over a few hundred frames is tens of megabytes
//! here; as JSON values it is over ten times that, and the copies add up.
//!
//! The block stays out of a setup's JSON. In its place stand its size and
//! a fingerprint of its bytes, so [`SimSetup::setup_hash`] still changes
//! with any point of any frame without writing them all out. An
//! extension's settings hand their blocks on beside the JSON
//! ([`ClothExtensionDesc::with_frames`]) and take them back by
//! fingerprint ([`PackedFrames::unpack`]). A setup file written by hand
//! gives the places themselves instead, a list of points per frame.
//!
//! [`SimSetup::setup_hash`]: crate::setup::SimSetup::setup_hash
//! [`ClothExtensionDesc::with_frames`]: crate::cloth_extension::ClothExtensionDesc::with_frames
//!
//! Operandi's own code.

use std::sync::Arc;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::{PhysicsError, Result};
use crate::setup::{Vec3, hash_bytes};

/// Every point's place once per frame, shared by its clones.
#[derive(Clone, Debug, Default)]
pub struct PackedFrames {
    /// Points per frame.
    points: usize,
    frames: usize,
    /// The fingerprint of the sizes and every place, bit for bit.
    hash: u64,
    /// Frame after frame, `points` places each. Empty while only the
    /// fingerprint was read from JSON ([`Self::unpack`]).
    places: Arc<Vec<Vec3>>,
}

impl PackedFrames {
    /// Packs `places`: frame after frame, `points` places each.
    pub fn new(points: usize, places: Vec<Vec3>) -> Result<PackedFrames> {
        if points == 0 || places.is_empty() || !places.len().is_multiple_of(points) {
            return Err(PhysicsError::InvalidSetup(
                "moving points need a place for every point on every frame".into(),
            ));
        }
        let sizes = [points as u64, (places.len() / points) as u64];
        let hash = hash_bytes(
            (sizes.iter().flat_map(|s| s.to_le_bytes()))
                .chain(places.iter().flatten().flat_map(|v| v.to_le_bytes())),
        );
        Ok(PackedFrames {
            points,
            frames: places.len() / points,
            hash,
            places: Arc::new(places),
        })
    }

    /// Packs a list of points per frame; every frame has the same points.
    pub fn from_frames(frames: &[Vec<Vec3>]) -> Result<PackedFrames> {
        let points = frames.first().map_or(0, Vec::len);
        if frames.iter().any(|f| f.len() != points) {
            return Err(PhysicsError::InvalidSetup(
                "moving points need a place for every point on every frame".into(),
            ));
        }
        PackedFrames::new(points, frames.concat())
    }

    /// How many points each frame has.
    pub fn points(&self) -> usize {
        self.points
    }

    /// How many frames there are.
    pub fn len(&self) -> usize {
        self.frames
    }

    pub fn is_empty(&self) -> bool {
        self.frames == 0
    }

    /// The points' places on frame index `k`.
    pub fn frame(&self, k: usize) -> &[Vec3] {
        &self.places[k * self.points..(k + 1) * self.points]
    }

    /// Whether every place is a finite number.
    pub(crate) fn finite(&self) -> bool {
        self.places.iter().flatten().all(|v| v.is_finite())
    }

    /// Takes the places from the one of `from` with this fingerprint,
    /// when only the fingerprint was read.
    pub fn unpack(&mut self, from: &[PackedFrames]) -> Result<()> {
        if self.places.len() == self.points * self.frames {
            return Ok(());
        }
        let found = (from.iter()).find(|p| p.stub() == self.stub() && !p.places.is_empty());
        let Some(found) = found else {
            return Err(PhysicsError::InvalidSetup(
                "the places of moving points aren't in the setup, only their fingerprint; \
                 a setup file needs a list of points per frame"
                    .into(),
            ));
        };
        self.places = found.places.clone();
        Ok(())
    }

    fn stub(&self) -> Stub {
        Stub {
            points: self.points,
            frames: self.frames,
            packed: format!("{:016x}", self.hash),
        }
    }

    /// Whether `other` shares this block rather than holding a copy.
    #[cfg(test)]
    pub(crate) fn shares(&self, other: &PackedFrames) -> bool {
        Arc::ptr_eq(&self.places, &other.places)
    }
}

impl PartialEq for PackedFrames {
    fn eq(&self, other: &PackedFrames) -> bool {
        (self.points, self.frames, self.hash) == (other.points, other.frames, other.hash)
            && (Arc::ptr_eq(&self.places, &other.places) || self.places == other.places)
    }
}

/// What JSON holds in place of the block.
#[derive(PartialEq, Serialize, Deserialize)]
struct Stub {
    points: usize,
    frames: usize,
    /// The fingerprint in hexadecimal: JSON readers round large numbers.
    packed: String,
}

/// What JSON may hold: the block's stand-in, or the places themselves.
#[derive(Deserialize)]
#[serde(untagged)]
enum Written {
    Stub(Stub),
    Places(Vec<Vec<Vec3>>),
}

impl Serialize for PackedFrames {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        self.stub().serialize(s)
    }
}

impl<'de> Deserialize<'de> for PackedFrames {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<PackedFrames, D::Error> {
        use serde::de::Error;
        match Written::deserialize(d)? {
            Written::Places(frames) => PackedFrames::from_frames(&frames).map_err(D::Error::custom),
            Written::Stub(stub) => Ok(PackedFrames {
                points: stub.points,
                frames: stub.frames,
                hash: u64::from_str_radix(&stub.packed, 16).map_err(D::Error::custom)?,
                places: Arc::default(),
            }),
        }
    }
}
