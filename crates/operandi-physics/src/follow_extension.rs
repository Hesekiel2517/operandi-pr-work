//! Follow Animation as a cloth extension (`cloth_extension.rs`): each
//! point of a cloth or solid is pulled toward where the item's own
//! animation puts it (keys, a skin rig, morphs, a Mesh Stack), by a
//! damped spring. Where the pull is strong the body moves with its
//! animation; where it is weak the body lags, overshoots and settles:
//! the jiggle of flesh on a moving figure (a belly, cheeks, a tail), or
//! a soft prop that should keep to its keyed shape.
//!
//! The host gives the animated place of every mesh point once per whole
//! frame ([`FollowDesc::frames`]) and a weight per point (a painted
//! map); the extension blends between frames for each substep. Points the
//! cloth adds after the mesh's (a solid's interior points or cage
//! corners) follow the motion of the mesh points nearest them at the
//! start, so a whole solid follows, not only its skin.
//!
//! The pull is an implicit damped spring per point, applied after the
//! cloth's own constraints each substep (XPBD and VBD alike), so it is
//! stable at any strength: with `x` the point, `T` its target and `h`
//! the substep, `x += (a (T - x) + b ((T - T') - (x - x'))) / (1 + a + b)`
//! where `a = ω² h²`, `b = 2 ζ ω h`, and the primes are the substep's
//! start. The spring's frequency `ω` is scaled by the point's weight
//! (`ω √w`); a point weighted fully moves exactly with its animation
//! (like a pin), so the bones' region of a figure can be held while the
//! flesh round it swings.
//!
//! **Fibres** are muscles' lines with how hard they fire: the flesh round
//! each is pulled along it toward its middle as it fires
//! (`follow_fibres.rs`).
//!
//! **Slide** lets a layer keep to its animated surface but move along
//! it: the share `slide` of the pull along the surface is dropped, and
//! only the pull along the surface's normal (from the mesh's triangles
//! at each frame) stays whole. A skin layer then rides out and in with
//! the flesh and muscles under it but slides over them, and bunches into
//! wrinkles where it is pushed together (the cloth's own bending).
//!
//! Names and defaults are Operandi's own and *provisional* (PHYS-Q15).
//! Operandi's own code.

use rapier3d::math::Vector;
use serde::{Deserialize, Serialize};

use crate::cloth::{ClothDesc, ClothFrame, ClothId};
use crate::cloth_extension::{
    ClothExtension, ClothExtensionDesc, ClothExtensionFrame, ClothSubstep,
};
use crate::error::{PhysicsError, Result};
use crate::follow_bones::{FollowBone, Held};
use crate::follow_fibres::{FollowFibre, Pulled};
use crate::follow_surface::{Bound, FollowSurface, Moving};
use crate::packed_frames::PackedFrames;
use crate::setup::Vec3;

/// The kind name a cloth lists Follow Animation by. Never changes once a
/// file can hold it.
pub const KIND: &str = "follow";

/// How many mesh points an added point follows.
const NEAREST: usize = 4;
/// From this weight up a point moves exactly with its animation.
const HELD: f32 = 0.999;

/// A cloth's pull toward its animation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FollowDesc {
    /// How fast a fully weighted point springs back to its animation,
    /// cycles per second. 0 turns the pull off.
    pub frequency: f32,
    /// The spring's damping ratio: 0 swings on, 1 settles without
    /// overshooting.
    pub damping: f32,
    /// Per mesh point, how strongly it follows, 0 to 1 (a weight map): at
    /// 1 it moves exactly with its animation, below it the spring pulls
    /// it with `ω √w`. Empty: every point is pulled by the full spring.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub weights: Vec<f32>,
    /// The frame `frames[0]` is.
    pub first_frame: i32,
    /// Per whole frame from `first_frame`, every mesh point's animated
    /// place, world space.
    pub frames: PackedFrames,
    /// Closed meshes moving with the rig that hold the flesh inside or
    /// near them exactly (`follow_bones.rs`), on the same frames.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bones: Vec<FollowBone>,
    /// How freely the mesh points slide along their animated surface, 0
    /// (not at all) to 1 (only the pull along the normal is left).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub slide: f32,
    /// Muscles' fibres that pull the flesh along them as they fire
    /// (`follow_fibres.rs`), on the same frames.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fibres: Vec<FollowFibre>,
    /// Another cloth whose simulated surface the mesh follows in place of
    /// its own animation (`follow_surface.rs`): a skin on a body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<FollowSurface>,
    /// The mesh's triangles, for the surface's normals; needed when
    /// `slide` is above 0 (without a `surface`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub triangles: Vec<[u32; 3]>,
}

fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

impl FollowDesc {
    /// This pull as an entry of `ClothDesc::extensions`; list it after a
    /// solid so its added points follow too.
    pub fn extension(&self) -> ClothExtensionDesc {
        let frames = std::iter::once(&self.frames).chain(self.bones.iter().map(|b| &b.frames));
        ClothExtensionDesc::new(KIND, self).with_frames(frames.cloned().collect())
    }

    /// The pull an entry of `ClothDesc::extensions` holds.
    pub fn read(entry: &ClothExtensionDesc) -> Result<FollowDesc> {
        let mut desc: FollowDesc = entry.read()?;
        desc.frames.unpack(&entry.frames)?;
        for bone in &mut desc.bones {
            bone.frames.unpack(&entry.frames)?;
        }
        Ok(desc)
    }

    fn points(&self) -> usize {
        self.frames.points()
    }

    fn validate(&self, id: u64, cloth_points: usize) -> Result<()> {
        let bad = |m: &str| {
            Err(PhysicsError::InvalidSetup(format!(
                "cloth {id}: follow: {m}"
            )))
        };
        if !(self.frequency.is_finite() && self.frequency >= 0.0) {
            return bad("the frequency is 0 or more");
        }
        if !(self.damping.is_finite() && self.damping >= 0.0) {
            return bad("the damping is 0 or more");
        }
        let n = self.points();
        if self.frames.is_empty() || n == 0 || n > cloth_points {
            return bad("it needs a place per mesh point for at least one frame");
        }
        if !self.frames.finite() {
            return bad("a target isn't finite");
        }
        if !(self.weights.is_empty() || self.weights.len() == n) {
            return bad("the weights are one per mesh point");
        }
        if !self.weights.iter().all(|w| w.is_finite()) {
            return bad("a weight isn't finite");
        }
        for bone in &self.bones {
            bone.validate(id, self.frames.len())?;
        }
        for fibre in &self.fibres {
            fibre.validate(id, self.frames.len())?;
        }
        if !(0.0..=1.0).contains(&self.slide) {
            return bad("the slide is between 0 and 1");
        }
        if let Some(surface) = &self.surface {
            surface.validate(id)?;
        }
        if self.slide > 0.0 && self.triangles.is_empty() && self.surface.is_none() {
            return bad("sliding needs the mesh's triangles");
        }
        if self.triangles.iter().flatten().any(|&v| v as usize >= n) {
            return bad("a triangle names a point the mesh doesn't have");
        }
        Ok(())
    }
}

/// Makes a Follow Animation from its settings (`cloth_extension::KINDS`).
pub(crate) fn make(desc: &ClothExtensionDesc) -> Result<Box<dyn ClothExtension>> {
    Ok(Box::new(Follow {
        desc: FollowDesc::read(desc)?,
        added: Vec::new(),
        weight: Vec::new(),
        unweighted: true,
        held: Vec::new(),
        pulled: Vec::new(),
        bound: Vec::new(),
    }))
}

/// A point the cloth added after the mesh's, following mesh points.
#[derive(Clone, Debug)]
struct Added {
    /// Its place at the start.
    rest: Vector,
    /// The mesh points it follows, and how much of each (summing to 1).
    by: Vec<(u32, f32)>,
}

struct Follow {
    desc: FollowDesc,
    /// Per point after the mesh's, in order.
    added: Vec<Added>,
    /// Per point of the cloth, mesh and added: its weight, 0 to 1, with
    /// [`HELD`] and above held to its animation.
    weight: Vec<f32>,
    /// No weights were given: every point springs at the full frequency.
    unweighted: bool,
    /// The points the bones hold, in point order.
    held: Vec<Held>,
    /// The points the fibres pull (none the bones hold), in point order.
    pulled: Vec<Pulled>,
    /// Per mesh point, where it is bound on the followed surface (empty
    /// without one).
    bound: Vec<Bound>,
}

impl Follow {
    /// Mesh point `j`'s target `t` through the step into `frame`: on the
    /// followed surface where it was bound, when `on` is that surface
    /// this frame, else its own animation.
    fn mesh_target(&self, frame: i32, t: f32, j: usize, on: Option<&Moving>) -> Vector {
        if let (Some(m), Some(s), Some(b)) = (on, &self.desc.surface, self.bound.get(j)) {
            return m.bound_place(s, b, t);
        }
        let last = self.desc.frames.len() as i32 - 1;
        let at = |f: i32| -> Vector {
            let k = (f - self.desc.first_frame).clamp(0, last) as usize;
            self.desc.frames.frame(k)[j].into()
        };
        let (a, b) = (at(frame - 1), at(frame));
        a + (b - a) * t
    }

    /// The frame indices of the step into `frame`.
    fn step(&self, frame: i32) -> (usize, usize) {
        let last = self.desc.frames.len() as i32 - 1;
        let k = |f: i32| (f - self.desc.first_frame).clamp(0, last) as usize;
        (k(frame - 1), k(frame))
    }

    /// Point `i`'s target `t` through the step into `frame`.
    fn target(&self, frame: i32, t: f32, i: usize, on: Option<&Moving>) -> Vector {
        let n = self.desc.points();
        if i < n {
            return self.mesh_target(frame, t, i, on);
        }
        let a = &self.added[i - n];
        let start = |j: u32| -> Vector { self.desc.frames.frame(0)[j as usize].into() };
        let moved: Vector = (a.by.iter())
            .map(|&(j, w)| (self.mesh_target(frame, t, j as usize, on) - start(j)) * w)
            .sum();
        a.rest + moved
    }
}

impl ClothExtension for Follow {
    fn prepare(&mut self, cloth: &mut ClothDesc) -> Result<()> {
        self.desc.validate(cloth.id.0, cloth.points.len())?;
        let n = self.desc.points();
        self.unweighted = self.desc.weights.is_empty();
        let mesh_weight = |j: usize| -> f32 {
            (self.desc.weights.get(j).copied())
                .unwrap_or(1.0)
                .clamp(0.0, 1.0)
        };
        let start: Vec<Vector> = (self.desc.frames.frame(0).iter())
            .map(|&p| p.into())
            .collect();
        self.added = (cloth.points[n..].iter())
            .map(|&p| {
                let rest: Vector = p.into();
                Added {
                    rest,
                    by: nearest(rest, &start),
                }
            })
            .collect();
        self.weight = (0..n).map(mesh_weight).collect();
        let added_weights: Vec<f32> = (self.added.iter())
            .map(|a| a.by.iter().map(|&(j, w)| mesh_weight(j as usize) * w).sum())
            .collect();
        self.weight.extend(added_weights);
        let rest: Vec<Vector> = cloth.points.iter().map(|&p| p.into()).collect();
        self.held = crate::follow_bones::bind(&rest, &self.desc.bones);
        let mut pulled = crate::follow_fibres::bind(&rest, &self.desc.fibres);
        pulled.retain(|p| (self.held.binary_search_by_key(&p.point, |h| h.point)).is_err());
        self.pulled = pulled;
        if let Some(surface) = &self.desc.surface {
            self.bound = crate::follow_surface::bind(&start, surface);
        }
        Ok(())
    }

    fn frame(&self, _x: &[Vector]) -> Box<dyn ClothExtensionFrame + '_> {
        Box::new(FollowFrame {
            follow: self,
            t: 0.0,
            on: None,
            normals: None,
        })
    }

    fn reads_cloth(&self) -> Option<ClothId> {
        self.desc.surface.as_ref().map(|s| s.cloth)
    }

    fn frame_reading(
        &self,
        x: &[Vector],
        start: Option<&ClothFrame>,
        end: Option<&ClothFrame>,
    ) -> Box<dyn ClothExtensionFrame + '_> {
        let n = self.desc.points().min(x.len());
        let on = (self.desc.surface.as_ref())
            .zip(start)
            .and_then(|(s, r)| Moving::of(s, (r, end), &x[..n]));
        Box::new(FollowFrame {
            follow: self,
            t: 0.0,
            on,
            normals: None,
        })
    }
}

/// Each of `points`' normals: the area-weighted sum of its triangles'
/// (zero for a point on none).
fn normals(points: &[Vec3], triangles: &[[u32; 3]]) -> Vec<Vector> {
    let mut out = vec![Vector::ZERO; points.len()];
    for t in triangles {
        let [a, b, c] = t.map(|v| Vector::from(points[v as usize]));
        let n = (b - a).cross(c - a);
        for v in t {
            out[*v as usize] += n;
        }
    }
    out.iter().map(|n| n.normalize_or_zero()).collect()
}

/// The mesh points nearest `p` among `points`, weighed by inverse
/// squared distance (one point it sits on takes it all).
fn nearest(p: Vector, points: &[Vector]) -> Vec<(u32, f32)> {
    let mut best: Vec<(f32, u32)> = Vec::with_capacity(NEAREST + 1);
    for (j, q) in points.iter().enumerate() {
        let d = (*q - p).length_squared();
        if best.len() == NEAREST && d >= best[NEAREST - 1].0 {
            continue;
        }
        let at = best.partition_point(|b| b.0 <= d);
        best.insert(at, (d, j as u32));
        best.truncate(NEAREST);
    }
    if let Some(&(d, j)) = best.first()
        && d <= f32::EPSILON
    {
        return vec![(j, 1.0)];
    }
    let total: f32 = best.iter().map(|b| 1.0 / b.0).sum();
    (best.iter()).map(|&(d, j)| (j, 1.0 / d / total)).collect()
}

/// One frame of a Follow Animation: how far through the frame the last
/// substep ended (where the next one begins).
struct FollowFrame<'a> {
    follow: &'a Follow,
    t: f32,
    /// The followed surface this frame, when there is one.
    on: Option<Moving>,
    /// Each mesh point's surface normal where the step starts and where
    /// it ends, when it slides along its own animation; worked out at the
    /// first substep.
    normals: Option<[Vec<Vector>; 2]>,
}

impl ClothExtensionFrame for FollowFrame<'_> {
    fn after_constraints(&mut self, s: &mut ClothSubstep) {
        let f = self.follow;
        // Where the substep began, as a share of the frame.
        let t0 = std::mem::replace(&mut self.t, s.t);
        let step = f.step(s.frame);
        if let Some(m) = self.on.as_mut() {
            m.time(s.h, s.t);
        }
        if self.normals.is_none() {
            self.normals = f.step_normals(step);
        }
        let on = self.on.as_ref();
        let mut next_held = f.held.iter().peekable();
        let omega = std::f32::consts::TAU * f.desc.frequency;
        for i in 0..s.x.len().min(f.weight.len()) {
            if s.inv_mass.get(i).is_none_or(|m| *m <= 0.0) {
                continue;
            }
            while next_held.next_if(|h| (h.point as usize) < i).is_some() {}
            if let Some(h) = next_held.next_if(|h| h.point as usize == i) {
                s.x[i] = crate::follow_bones::place_at(h, &f.desc.bones, step, s.t);
                continue;
            }
            let w = f.weight[i];
            if w <= 0.0 || omega <= 0.0 || s.h <= 0.0 {
                continue;
            }
            let (to, from) = (f.target(s.frame, s.t, i, on), f.target(s.frame, t0, i, on));
            let springs = (omega * w.sqrt(), s.h, f.desc.damping);
            if let Some(pull) =
                f.on_surface((i, w, on), (to, from), (s.x[i], s.prev[i]), springs, s.t)
            {
                s.x[i] += pull;
                continue;
            }
            let pull = if w >= HELD && !f.unweighted {
                to - s.x[i]
            } else {
                let om = omega * w.sqrt();
                let a = om * om * s.h * s.h;
                let b = 2.0 * f.desc.damping * om * s.h;
                let off = to - s.x[i];
                let slip = (to - from) - (s.x[i] - s.prev[i]);
                (off * a + slip * b) / (1.0 + a + b)
            };
            s.x[i] += f.slid(pull, self.normals.as_ref(), s.t, i);
        }
        for p in &f.pulled {
            let i = p.point as usize;
            if i >= s.x.len() || s.inv_mass.get(i).is_none_or(|m| *m <= 0.0) {
                continue;
            }
            let at = (s.x[i], s.prev[i], s.h, f.desc.damping);
            s.x[i] += crate::follow_fibres::pull(p, &f.desc.fibres, step, (t0, s.t), at);
        }
    }
}

impl Follow {
    /// The pull on mesh point `i` (weight `w`) at `x` toward the followed
    /// surface `on`: whole along the normal under it, to keep its distance
    /// from the surface wherever it has slid; toward `to`, where it was
    /// bound, by the share `1 - slide` along the surface. `None` for an
    /// added point or without a surface this frame.
    fn on_surface(
        &self,
        (i, w, on): (usize, f32, Option<&Moving>),
        (to, from): (Vector, Vector),
        (x, prev): (Vector, Vector),
        (om, h, damping): (f32, f32, f32),
        t: f32,
    ) -> Option<Vector> {
        let (on, surface, b) = (on?, self.desc.surface.as_ref()?, self.bound.get(i)?);
        let (n, gap) = on.normal_gap(surface, (i, b), x, t)?;
        let (a, k) = if w >= HELD && !self.unweighted {
            (f32::INFINITY, 0.0)
        } else {
            (om * om * h * h, 2.0 * damping * om * h)
        };
        let share = |off: f32, slip: f32| -> f32 {
            if a.is_infinite() {
                off
            } else {
                (off * a + slip * k) / (1.0 + a + k)
            }
        };
        let slip = (to - from) - (x - prev);
        let along_normal = n * share(gap, n.dot(slip));
        let off = to - x;
        let tangent = |v: Vector| v - n * n.dot(v);
        let (off_t, slip_t) = (tangent(off), tangent(slip));
        let along = if a.is_infinite() {
            off_t
        } else {
            (off_t * a + slip_t * k) / (1.0 + a + k)
        };
        Some(along_normal + along * (1.0 - self.desc.slide))
    }

    /// The mesh points' normals at frame indices `k0` and `k1`, when they
    /// slide along their own animation.
    fn step_normals(&self, (k0, k1): (usize, usize)) -> Option<[Vec<Vector>; 2]> {
        let slides = self.desc.slide > 0.0 && self.desc.surface.is_none();
        slides.then(|| [k0, k1].map(|k| normals(self.desc.frames.frame(k), &self.desc.triangles)))
    }

    /// `pull` on mesh point `i` with the share `slide` of it along the
    /// animated surface dropped; other points' pull is whole.
    fn slid(&self, pull: Vector, normals: Option<&[Vec<Vector>; 2]>, t: f32, i: usize) -> Vector {
        let Some([a, b]) = normals else {
            return pull;
        };
        let Some(n) =
            (a.get(i).zip(b.get(i))).map(|(a, b)| (*a + (*b - *a) * t).normalize_or_zero())
        else {
            return pull;
        };
        if n == Vector::ZERO {
            return pull;
        }
        let along_normal = n * n.dot(pull);
        along_normal + (pull - along_normal) * (1.0 - self.desc.slide)
    }
}
