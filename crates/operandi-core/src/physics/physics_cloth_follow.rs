//! Follow Animation (core side): a cloth or solid soft body is pulled
//! toward the shape its item's own animation gives it (keys, a skin rig,
//! morphs, Mesh Stack steps) by a damped spring per point, so a figure's
//! flesh moves with the rig and jiggles where its Follow map is weak.
//! The Follow block of a cloth (`ClothSettings::follow`); the solver
//! side is `operandi_physics::FollowDesc`.
//!
//! The item is evaluated once per frame of the solver's range, before
//! its own simulated points are put on it, and every point's place is
//! handed to the solver. The cloth then starts from the evaluated shape
//! at the start frame, not from its base mesh.
//!
//! Scene data plus the per-frame sampler. Names, defaults and ranges are
//! Operandi's own and *provisional* (PHYS-Q15).
use serde::{Deserialize, Serialize};

use crate::Result;
use crate::scene::{Item, Scene};

/// The weight map Follow reads by default.
pub const FOLLOW_MAP: &str = "Follow";
/// A few swings a second: flesh on a walking figure.
pub const FREQUENCY: f64 = 3.0;
/// Settles after a couple of swings.
pub const DAMPING: f64 = 0.3;
/// The fastest spring a cloth may ask for, cycles per second.
pub const MAX_FREQUENCY: f64 = 1000.0;
/// The most damping (well past settling without overshoot at 1).
pub const MAX_DAMPING: f64 = 10.0;
/// The most a muscle's fibres may shorten, as a share of its length.
pub const MAX_FIBRES: f64 = 0.9;

/// The widest Bone Margin, metres.
pub const MAX_BONE_MARGIN: f64 = 10.0;

/// A cloth's pull toward its animation. Left out of the file while it is
/// the default.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FollowAnimation {
    pub on: bool,
    /// How fast a fully weighted point springs back, cycles per second.
    pub frequency: f64,
    /// The spring's damping ratio: 0 swings on, 1 settles without
    /// overshooting.
    pub damping: f64,
    /// The weight map that says how strongly each point follows (1 moves
    /// exactly with the animation, lower swings looser, 0 is free).
    /// Missing from the mesh: every point is pulled by the full spring.
    pub map: String,
    /// Closed meshes that move with the rig (bones, a skull, a jaw):
    /// the flesh inside them, or within Bone Margin of them, moves
    /// exactly with them. Left out of the file while empty.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bones: Vec<u64>,
    /// How far outside a bone flesh is still held, metres.
    pub bone_margin: f64,
    /// How much a fully tensed Muscle bone's fibres shorten the flesh
    /// round them, as a share of its length; 0 leaves fibres off.
    pub fibres: f64,
    /// Another cloth item whose simulated surface the mesh follows in
    /// place of its own animation (a skin on a body of flesh); 0 for
    /// none.
    #[serde(skip_serializing_if = "is_none")]
    pub surface: u64,
    /// How freely the mesh slides along its animated surface, 0 to 1: a
    /// skin layer that rides out and in with the flesh under it but
    /// slides over it.
    pub slide: f64,
}

impl Default for FollowAnimation {
    fn default() -> Self {
        Self {
            on: false,
            frequency: FREQUENCY,
            damping: DAMPING,
            map: FOLLOW_MAP.to_string(),
            bones: Vec::new(),
            bone_margin: 0.0,
            fibres: 0.0,
            surface: 0,
            slide: 0.0,
        }
    }
}

fn is_none(id: &u64) -> bool {
    *id == 0
}

impl FollowAnimation {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// One change to a cloth's Follow Animation.
#[derive(Clone, Debug, PartialEq)]
pub enum FollowEdit {
    On(bool),
    Frequency(f64),
    Damping(f64),
    Map(String),
    Bones(Vec<u64>),
    BoneMargin(f64),
    Slide(f64),
    Fibres(f64),
    Surface(u64),
}

impl FollowEdit {
    pub fn label(&self) -> &'static str {
        match self {
            FollowEdit::On(_) => "Follow Animation",
            FollowEdit::Frequency(_) => "Follow Frequency",
            FollowEdit::Damping(_) => "Follow Damping",
            FollowEdit::Map(_) => "Follow Map",
            FollowEdit::Bones(_) => "Follow Bones",
            FollowEdit::BoneMargin(_) => "Bone Margin",
            FollowEdit::Slide(_) => "Follow Slide",
            FollowEdit::Fibres(_) => "Muscle Fibres",
            FollowEdit::Surface(_) => "Follow Surface",
        }
    }

    /// Refuses a value out of range, with what is allowed.
    pub fn check(&self) -> Result<()> {
        let between = |name: &str, v: f64, hi: f64| {
            if v.is_finite() && (0.0..=hi).contains(&v) {
                Ok(())
            } else {
                Err(format!("{name} must be between 0 and {hi}"))
            }
        };
        match self {
            FollowEdit::On(_) => Ok(()),
            FollowEdit::Frequency(v) => between("Follow Frequency", *v, MAX_FREQUENCY),
            FollowEdit::Damping(v) => between("Follow Damping", *v, MAX_DAMPING),
            FollowEdit::Map(name) if name.trim().is_empty() => {
                Err("Name the Follow weight map".into())
            }
            FollowEdit::Map(_) => Ok(()),
            FollowEdit::BoneMargin(v) => between("Bone Margin", *v, MAX_BONE_MARGIN),
            FollowEdit::Bones(_) => Ok(()),
            FollowEdit::Slide(v) => between("Follow Slide", *v, 1.0),
            FollowEdit::Fibres(v) => between("Muscle Fibres", *v, MAX_FIBRES),
            FollowEdit::Surface(_) => Ok(()),
        }
    }

    pub fn apply(&self, f: &mut FollowAnimation) {
        match self {
            FollowEdit::On(v) => f.on = *v,
            FollowEdit::Frequency(v) => f.frequency = *v,
            FollowEdit::Damping(v) => f.damping = *v,
            FollowEdit::Map(v) => f.map = v.trim().to_string(),
            FollowEdit::Bones(v) => {
                let mut v = v.clone();
                v.sort_unstable();
                v.dedup();
                f.bones = v;
            }
            FollowEdit::BoneMargin(v) => f.bone_margin = *v,
            FollowEdit::Slide(v) => f.slide = *v,
            FollowEdit::Fibres(v) => f.fibres = *v,
            FollowEdit::Surface(v) => f.surface = *v,
        }
    }

    /// The block as `operandi.physics.cloth.list` shows it.
    pub fn json(f: &FollowAnimation) -> serde_json::Value {
        serde_json::json!({
            "follow": f.on,
            "followFrequency": f.frequency,
            "followDamping": f.damping,
            "followMap": f.map,
            "followBones": f.bones,
            "followBoneMargin": f.bone_margin,
            "followSlide": f.slide,
            "followFibres": f.fibres,
            "followSurface": f.surface,
        })
    }
}

/// Whether the scene has a cloth with Follow Animation set
/// (`scene-features/follow_cloth.feature`).
pub(crate) fn has_follow_cloth(scene: &Scene) -> bool {
    scene
        .cloths()
        .filter_map(Item::cloth)
        .any(|c| !c.follow.is_default())
}

/// Per point of `mesh`, its weight in map `name`, 0 to 1; empty when the
/// mesh has no such map (every point follows fully).
pub fn follow_weights(mesh: &crate::Mesh, name: &str) -> Vec<f32> {
    let Some(map) = mesh.attributes.typed_maps.get(name) else {
        return Vec::new();
    };
    let mut out = vec![0.0; mesh.vertices.len()];
    for (v, w) in &map.points {
        if let (Some(slot), Some(&w)) = (out.get_mut(*v as usize), w.first()) {
            *slot = (w as f32).clamp(0.0, 1.0);
        }
    }
    out
}

/// The bone items of `followBones`'s value: an id, a list of ids, or
/// their text ("3, 5"); empty or null clears them.
pub(crate) fn bone_ids(a: &serde_json::Map<String, serde_json::Value>) -> Result<Vec<u64>> {
    item_ids(a, "followBones")
}

/// The items of attribute `name`'s value, as [`bone_ids`] reads them.
pub(crate) fn item_ids(
    a: &serde_json::Map<String, serde_json::Value>,
    name: &str,
) -> Result<Vec<u64>> {
    use serde_json::Value;
    let bad = || format!("{name} takes item ids");
    let one = |v: &Value| -> Result<u64> {
        match v {
            Value::Number(n) => n.as_u64().ok_or_else(bad),
            Value::String(s) => s.trim().parse().map_err(|_| bad()),
            _ => Err(bad()),
        }
    };
    match a.get("value") {
        None => Err("value is missing".into()),
        Some(Value::Null) => Ok(Vec::new()),
        // A command line spells "no bones" as text.
        Some(Value::String(s)) if matches!(s.trim(), "null" | "none") => Ok(Vec::new()),
        Some(Value::Array(list)) => list.iter().map(one).collect(),
        Some(Value::String(s)) => (s.split([',', ' ']))
            .filter(|p| !p.is_empty())
            .map(|p| p.parse().map_err(|_| bad()))
            .collect(),
        Some(v) => Ok(vec![one(v)?]),
    }
}

#[cfg(feature = "physics")]
pub(crate) use sampler::{add_follow, follow_surfaces};

#[cfg(feature = "physics")]
mod sampler {
    use operandi_physics as op;

    use super::{FollowAnimation, follow_weights};
    use crate::meshops::evaluate::{Purpose, evaluate};
    use crate::{Result, Scene};

    /// Gives cloth `cloth` (item `id`) its pull toward the item's own
    /// animation from frame `first` to `last`, and starts it from the
    /// shape at `first`. Listed after a solid, so the solid's added
    /// points follow too.
    pub(crate) fn add_follow(
        scene: &Scene,
        id: u64,
        follow: &FollowAnimation,
        cloth: &mut op::ClothDesc,
        range: (i32, i32),
    ) -> Result<()> {
        let item = scene.item(id).ok_or("the cloth item is gone")?;
        let weights = follow_weights(&item.mesh, &follow.map);
        let bone_ids: Vec<u64> = follow.bones.iter().copied().filter(|&b| b != id).collect();
        let mut shapes = animated(scene, id, &bone_ids, range)?;
        let own = shapes.remove(0);
        let (frames, triangles) = (own.frames, own.triangles);
        let fibres = if follow.fibres > 0.0 {
            (shapes.iter())
                .filter_map(|s| fibre(s, follow.fibres))
                .collect()
        } else {
            Vec::new()
        };
        let bones = (shapes.into_iter().zip(&bone_ids))
            .map(|(shape, &b)| bone(scene, b, shape, follow.bone_margin))
            .collect::<Result<Vec<_>>>()?;
        if frames.points() != cloth.points.len() {
            return Err("Follow Animation: the animation changes the mesh's points".into());
        }
        cloth.points = frames.frame(0).to_vec();
        let desc = op::FollowDesc {
            frequency: follow.frequency as f32,
            damping: follow.damping as f32,
            weights,
            first_frame: range.0,
            frames,
            bones,
            slide: follow.slide as f32,
            fibres,
            surface: None,
            triangles: if follow.slide > 0.0 {
                triangles
            } else {
                Vec::new()
            },
        };
        cloth.extensions.push(desc.extension());
        Ok(())
    }

    /// Gives each cloth of `cloths` whose Follow follows another cloth's
    /// surface that cloth's starting points and triangles; `follows` are
    /// (follower, followed) item ids. A followed item that isn't cloth on
    /// the same solver is a problem, named in the answer.
    pub(crate) fn follow_surfaces(
        scene: &Scene,
        cloths: &mut [op::ClothDesc],
        follows: &[(u64, u64)],
    ) -> Vec<String> {
        let mut problems = Vec::new();
        for &(skin, body) in follows {
            let name = |id: u64| scene.item(id).map_or_else(String::new, |i| i.name.clone());
            let found = (cloths.iter().find(|c| c.id.0 == body)).map(|c| op::FollowSurface {
                cloth: c.id,
                triangles: c.triangles.clone(),
                rest: c.points.clone(),
            });
            let Some(surface) = found.filter(|s| !s.triangles.is_empty()) else {
                problems.push(format!(
                    "{}: Follow Surface {} isn't a cloth with polygons on the same solver",
                    name(skin),
                    name(body)
                ));
                continue;
            };
            let Some(desc) = cloths.iter_mut().find(|c| c.id.0 == skin) else {
                continue;
            };
            for ext in desc
                .extensions
                .iter_mut()
                .filter(|e| e.kind == op::FOLLOW_KIND)
            {
                if let Ok(mut f) = op::FollowDesc::read(ext) {
                    f.surface = Some(surface.clone());
                    *ext = f.extension();
                }
            }
        }
        problems
    }

    /// How far from a muscle's line its fibres reach, in muscle radii.
    const FIBRE_REACH: f64 = 4.0;
    /// How fast fibres pull the flesh to its place, cycles per second.
    const FIBRE_FREQUENCY: f32 = 10.0;

    /// One item as its animation shapes it: its triangles at the first
    /// frame and its world-space points once per frame; for a Muscle,
    /// also its line, tension and radius once per frame.
    struct Shape {
        triangles: Vec<[u32; 3]>,
        frames: op::PackedFrames,
        line: Vec<Option<([op::Vec3; 2], f64, f64)>>,
    }

    /// A [`Shape`] while its frames are being sampled: `places` has every
    /// point of each frame so far, frame after frame.
    struct Sampled {
        triangles: Vec<[u32; 3]>,
        points: usize,
        places: Vec<op::Vec3>,
        line: Vec<Option<([op::Vec3; 2], f64, f64)>>,
    }

    impl Sampled {
        fn packed(self) -> Result<Shape> {
            if self.points == 0 {
                return Err("Follow Animation: a mesh has no points".into());
            }
            Ok(Shape {
                triangles: self.triangles,
                frames: op::PackedFrames::new(self.points, self.places)
                    .map_err(|e| e.to_string())?,
                line: self.line,
            })
        }
    }

    /// The fibres of a Muscle bone, shortening by `contraction` when
    /// fully tensed; none for another bone, or a muscle whose line is
    /// missing on some frame.
    fn fibre(shape: &Shape, contraction: f64) -> Option<op::FollowFibre> {
        let line: Vec<_> = shape.line.iter().copied().collect::<Option<_>>()?;
        let radius = line.first()?.2;
        Some(op::FollowFibre {
            ends: line.iter().map(|l| l.0).collect(),
            firing: line.iter().map(|l| l.1.clamp(0.0, 1.0) as f32).collect(),
            reach: (FIBRE_REACH * radius).max(1.0e-4) as f32,
            contraction: contraction as f32,
            frequency: FIBRE_FREQUENCY,
        })
    }

    /// Muscle `id`'s line (its ends moved in by its offsets), tension and
    /// radius in `posed`; None when it is no muscle or has no line.
    fn muscle_line(posed: &Scene, id: u64) -> Option<([op::Vec3; 2], f64, f64)> {
        let (_, v) = crate::muscle::muscle_op(posed, id)?;
        let (a, b) = crate::muscle::ends(posed, &v).ok()?;
        let d = b - a;
        let (a, b) = (a + d * v.offset_start, b - d * v.offset_end);
        let ends = [a.as_vec3().to_array(), b.as_vec3().to_array()];
        Some((ends, v.tension, v.radius))
    }

    /// Bone item `id` as the solver takes it. Its triangles come from
    /// the evaluated mesh, so a mesh made by its Mesh Stack (a Muscle,
    /// which swells and shortens as it plays) is a bone too.
    fn bone(scene: &Scene, id: u64, shape: Shape, margin: f64) -> Result<op::FollowBone> {
        if shape.triangles.is_empty() {
            let name = scene.item(id).map_or("", |i| i.name.as_str());
            return Err(format!("the Follow bone {name} has no polygons"));
        }
        Ok(op::FollowBone {
            triangles: shape.triangles,
            frames: shape.frames,
            margin: margin as f32,
        })
    }

    /// Item `id` and then each of `bones` as their animation, rig and
    /// Mesh Stack shape them from `first` to `last`, without the scene's
    /// simulated points (so the cloth doesn't read itself back). The
    /// scene is evaluated once per frame for all of them.
    fn animated(
        scene: &Scene,
        id: u64,
        bones: &[u64],
        (first, last): (i32, i32),
    ) -> Result<Vec<Shape>> {
        let runtime = crate::mesh_stack::Runtime::default();
        let eval = crate::eval_state::EvalState::default();
        let mut unsimulated = scene.clone();
        unsimulated.cloth_points = Default::default();
        let ids: Vec<u64> = std::iter::once(id).chain(bones.iter().copied()).collect();
        for &b in bones {
            scene.item(b).ok_or("a Follow bone is gone")?;
        }
        let mut shapes: Vec<Sampled> = Vec::new();
        let frames = (last.max(first) - first) as usize + 1;
        for frame in first..=last.max(first) {
            let tick = scene.time.rate.tick_of(frame.into());
            let posed = crate::animation::evaluate_at(&unsimulated, tick);
            let shown = evaluate(&posed, &runtime, &eval, tick, Purpose::Final);
            for (n, &item_id) in ids.iter().enumerate() {
                let world = shown.world_matrix(item_id)?;
                let mesh = &shown.item(item_id).ok_or("a Follow item is gone")?.mesh;
                let places =
                    (mesh.vertices.iter()).map(|p| world.transform_point3(*p).as_vec3().to_array());
                let line = if n > 0 {
                    muscle_line(&posed, item_id)
                } else {
                    None
                };
                if shapes.len() == n {
                    shapes.push(Sampled {
                        triangles: triangles(mesh),
                        points: mesh.vertices.len(),
                        places: Vec::with_capacity(mesh.vertices.len() * frames),
                        line: Vec::with_capacity(frames),
                    });
                }
                let shape = &mut shapes[n];
                if shape.points != mesh.vertices.len() {
                    return Err("Follow Animation: the animation changes a mesh's points".into());
                }
                let from = shape.places.len();
                shape.places.extend(places);
                if !shape.places[from..].iter().flatten().all(|v| v.is_finite()) {
                    return Err("Follow Animation: a point isn't finite".into());
                }
                shape.line.push(line);
            }
        }
        shapes.into_iter().map(Sampled::packed).collect()
    }

    /// `mesh`'s polygons as a fan of triangles; lines are left out.
    fn triangles(mesh: &crate::Mesh) -> Vec<[u32; 3]> {
        let mut out = Vec::new();
        for (f, face) in mesh.faces.iter().enumerate() {
            if mesh.is_polyline(f) || face.vertices.len() < 3 {
                continue;
            }
            let v = &face.vertices;
            out.extend(v[1..].windows(2).map(|pair| [v[0], pair[0], pair[1]]));
        }
        out
    }
}
