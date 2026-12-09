//! Breaks on Impact (physics stage 8d, PHYS-Q18d): a whole mesh body that
//! breaks where it is hit, with no Shatter beforehand and nothing added to
//! the scene.
//!
//! When the solver's setup is built, the mesh is broken into Voronoi
//! pieces in memory (Shatter's own cut, `shatter_mesh`, Uniform pattern),
//! and the pieces go to the solver as bodies glued by bonds. On Rapier the
//! bonded pieces are one compound body (stage 8b), so the mesh flies as
//! one until a hit's force at a bond passes the Break Force; then the
//! bonds near the hit let go and the pieces there fly apart. The shown
//! scene draws the item's mesh as its pieces wherever the solver placed
//! them (`with_breakables`, in `meshops/evaluate.rs`); at and before the
//! start frame it is the mesh itself.
//!
//! The pieces are memoised by mesh, placement and settings, so a scene
//! edit elsewhere doesn't cut the mesh again. Operandi's own design after
//! the dynamic shatter of DCC tools; names and defaults are
//! *provisional* (PHYS-Q18d).
//!
//! The pieces' types and the shown scene are always built; cutting and
//! the solver's setup need the `physics` feature.
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use glam::{DMat4, DVec3};

use crate::{Mesh, Scene};

#[cfg(feature = "physics")]
pub(crate) use with_solver::add_breakable;

#[cfg(feature = "physics")]
/// Pieces' body ids start here, out of the document's and the
/// Replicators' reach (copies use bit 62).
const PIECE_BASE: u64 = 1 << 61;
#[cfg(feature = "physics")]
/// The bonds' constraint ids start here.
const BOND_BASE: u64 = 1 << 60;
#[cfg(feature = "physics")]
/// Pieces (and bonds) per item in the id space.
const PIECE_BITS: u32 = 20;

#[cfg(feature = "physics")]
/// The body id of piece `k` of item `item`.
pub fn piece_id(item: u64, k: usize) -> u64 {
    PIECE_BASE | (item << PIECE_BITS) | (k as u64 & ((1 << PIECE_BITS) - 1))
}

/// A mesh broken for Breaks on Impact: every piece's points around its
/// own middle, joined into one mesh, and which points are whose.
#[derive(Debug)]
pub struct Breakable {
    /// All pieces in one mesh, each piece's points relative to its middle.
    pub mesh: Mesh,
    /// Per piece, its body id and its points' range in `mesh`.
    pub pieces: Vec<(u64, Range<usize>)>,
    /// Per piece, its middle at the start frame (world; the solver starts
    /// it there unturned).
    pub middles: Vec<DVec3>,
    /// The item's world placement at the start frame.
    pub start_world: DMat4,
}

/// Pieces this close (metres, and in the turn's quaternion) to where the
/// first piece carries them are still together.
const TOGETHER: f64 = 1.0e-4;

impl Breakable {
    /// While no bond has broken, how the whole mesh moved since the start
    /// frame (world); `None` once its pieces have parted or one isn't shown.
    fn moved_whole(&self, poses: &crate::physics_items::PhysicsPoses) -> Option<DMat4> {
        let first = poses.get(self.pieces.first()?.0)?;
        let moved = first * DMat4::from_translation(-*self.middles.first()?);
        let (_, turn, _) = moved.to_scale_rotation_translation();
        for ((piece, _), middle) in self.pieces.iter().zip(&self.middles) {
            let at = poses.get(*piece)?;
            let (_, t, p) = at.to_scale_rotation_translation();
            let expected = moved.transform_point3(*middle);
            if p.distance(expected) > TOGETHER || t.dot(turn).abs() < 1.0 - TOGETHER {
                return None;
            }
        }
        Some(moved)
    }
}

/// Each breaking item's pieces, by item (`Scene::breakable_pieces`).
/// Shared by scene copies, never saved, and equal to any other: like
/// `PhysicsPoses`, a view of the solver's setup.
#[derive(Clone, Default)]
pub struct BreakablePieces(Arc<BTreeMap<u64, Arc<Breakable>>>);

impl BreakablePieces {
    pub fn new(pieces: BTreeMap<u64, Arc<Breakable>>) -> Self {
        Self(Arc::new(pieces))
    }
    pub fn get(&self, id: u64) -> Option<&Arc<Breakable>> {
        self.0.get(&id)
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn iter(&self) -> impl Iterator<Item = (u64, &Arc<Breakable>)> + '_ {
        self.0.iter().map(|(&id, b)| (id, b))
    }
}

impl PartialEq for BreakablePieces {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for BreakablePieces {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "BreakablePieces({} items)", self.0.len())
    }
}

/// The scene with every breaking item drawn as its simulated pieces, or
/// as the whole mesh carried along while no bond has broken; `None` when
/// no piece is simulated at this frame (`meshops/evaluate.rs`).
pub fn with_breakables(scene: &Scene) -> Option<Scene> {
    if scene.breakable_pieces.is_empty() || scene.physics_poses.is_empty() {
        return None;
    }
    let mut out: Option<Scene> = None;
    for (id, broken) in scene.breakable_pieces.iter() {
        let Some(&(first, _)) = broken.pieces.first() else {
            continue;
        };
        if scene.physics_poses.get(first).is_none() {
            continue;
        }
        let Ok(world) = scene.world_matrix(id) else {
            continue;
        };
        let into_item = world.inverse();
        if let Some(moved) = broken.moved_whole(&scene.physics_poses) {
            // Still whole: the mesh itself, smooth across the cuts.
            let to_item = into_item * moved * broken.start_world;
            let s = out.get_or_insert_with(|| scene.clone());
            if let Some(item) = s.items.iter_mut().find(|i| i.id == id) {
                let mut mesh = (*item.mesh).clone();
                for p in &mut mesh.vertices {
                    *p = to_item.transform_point3(*p);
                }
                item.mesh = mesh.into();
            }
            continue;
        }
        let mut mesh = broken.mesh.clone();
        for (piece, range) in &broken.pieces {
            let Some(at) = scene.physics_poses.get(*piece) else {
                continue;
            };
            let to_item = into_item * at;
            for p in &mut mesh.vertices[range.clone()] {
                *p = to_item.transform_point3(*p);
            }
        }
        let s = out.get_or_insert_with(|| scene.clone());
        if let Some(item) = s.items.iter_mut().find(|i| i.id == id) {
            item.mesh = mesh.into();
        }
    }
    out
}

#[cfg(feature = "physics")]
mod with_solver {
    use std::hash::{Hash, Hasher};
    use std::sync::{Arc, Mutex};

    use glam::{DMat4, DQuat, DVec3};
    use operandi_physics as op;

    use super::{BOND_BASE, Breakable, PIECE_BITS, piece_id};
    use crate::physics::physics_shatter::{
        ShatterOptions, ShatterPattern, piece_mesh, shatter_mesh,
    };
    use crate::physics_adapter::{SolverSetup, pose, push_body, shape_from_points};
    use crate::physics_items::{BodyRole, ColliderChoice, PhysicsBody};
    use crate::{Editor, Item, Mesh, Result, Scene};

    /// The highest item id whose pieces get ids.
    const MAX_ITEM: u64 = (1 << (60 - PIECE_BITS)) - 1;
    /// Broken meshes and hits kept in the memos; the oldest go first.
    const MEMO_SIZE: usize = 16;

    fn bond_id(item: u64, k: usize) -> u64 {
        BOND_BASE | (item << PIECE_BITS) | (k as u64 & ((1 << PIECE_BITS) - 1))
    }

    /// One cut mesh: the pieces as the solver gets them (world middle and
    /// hull points around it), their bonds, and the shown mesh.
    struct Cut {
        middles: Vec<DVec3>,
        hulls: Vec<Vec<op::Vec3>>,
        bonds: Vec<(usize, usize, DVec3)>,
        shown: Arc<Breakable>,
    }

    /// Adds the pieces of breaking item `item` (a Dynamic mesh body) and the
    /// bonds between them. `scene` is the scene at the solver's start
    /// frame, `document` the scene itself (simulated whole for the hit).
    pub(crate) fn add_breakable(
        scene: &Scene,
        document: &Scene,
        item: &Item,
        body: &PhysicsBody,
        out: &mut SolverSetup,
    ) -> Result<()> {
        if body.role != BodyRole::Dynamic {
            return Err("only a Dynamic body breaks on impact".into());
        }
        if !item.is_mesh() || item.is_particles() {
            return Err("only a closed mesh breaks on impact".into());
        }
        if item.id > MAX_ITEM {
            return Err("its id is too large to break it into pieces".into());
        }
        let world = scene.world_matrix(item.id)?;
        let hit = hit_of(document, item.id);
        let cut = cut_of(item, world, body, hit)?;
        let mut ids = Vec::with_capacity(cut.middles.len());
        for (k, (middle, hull)) in cut.middles.iter().zip(&cut.hulls).enumerate() {
            let (shape, offset) =
                shape_from_points(ColliderChoice::ConvexHull, true, hull.clone(), Vec::new())?;
            let id = piece_id(item.id, k);
            push_body(id, body, pose(*middle, DQuat::IDENTITY), shape, offset, out);
            out.scales.insert(id, DVec3::ONE);
            ids.push(id);
        }
        for (k, &(a, b, at)) in cut.bonds.iter().enumerate() {
            out.setup.constraints.push(op::ConstraintDesc {
                id: op::ConstraintId(bond_id(item.id, k)),
                body_a: op::BodyId(ids[a]),
                body_b: Some(op::BodyId(ids[b])),
                frame: pose(at, DQuat::IDENTITY),
                kind: op::ConstraintKind::Bond,
                break_force: Some(body.break_force as f32),
                break_torque: None,
                collide_connected: false,
            });
        }
        // A force or goal that names the item pushes all its pieces.
        out.replicas.insert(item.id, ids);
        out.breakables.insert(item.id, cut.shown.clone());
        Ok(())
    }

    /// The cut of `item`'s mesh at `world` for `body`'s settings, from the
    /// memo when it was cut the same way before.
    fn cut_of(
        item: &Item,
        world: DMat4,
        body: &PhysicsBody,
        hit: Option<DVec3>,
    ) -> Result<Arc<Cut>> {
        static MEMO: Mutex<Vec<(u64, Arc<Cut>)>> = Mutex::new(Vec::new());
        let key = key_of(item, world, body, hit);
        if let Some((_, cut)) = MEMO
            .lock()
            .ok()
            .and_then(|m| m.iter().find(|(k, _)| *k == key).cloned())
        {
            return Ok(cut);
        }
        let options = ShatterOptions {
            pieces: body.break_pieces,
            seed: body.break_seed,
            // Small pieces where it is hit, large ones away from it.
            pattern: if hit.is_some() {
                ShatterPattern::Impact
            } else {
                ShatterPattern::Uniform
            },
            impact: hit,
            // Squared: smaller pieces near the hit without slivers there.
            crowding: 2,
            ..ShatterOptions::default()
        };
        let shattered = shatter_mesh(&item.mesh, world, &options)?;
        let mut middles = Vec::with_capacity(shattered.pieces.len());
        let mut hulls = Vec::with_capacity(shattered.pieces.len());
        let mut shown = Mesh::default();
        let mut pieces = Vec::with_capacity(shattered.pieces.len());
        for (k, piece) in shattered.pieces.iter().enumerate() {
            let (mesh, middle) = piece_mesh(piece);
            let points: Vec<op::Vec3> = mesh
                .vertices
                .iter()
                .map(|p| p.as_vec3().to_array())
                .collect();
            hulls.push(op::fit::hull_points(&points));
            middles.push(middle);
            let from = shown.vertices.len();
            crate::append_mesh(&mut shown, mesh)?;
            pieces.push((piece_id(item.id, k), from..shown.vertices.len()));
        }
        let cut = Arc::new(Cut {
            middles: middles.clone(),
            hulls,
            bonds: shattered.bonds,
            shown: Arc::new(Breakable {
                mesh: shown,
                pieces,
                middles,
                start_world: world,
            }),
        });
        if let Ok(mut memo) = MEMO.lock() {
            if memo.len() >= MEMO_SIZE {
                memo.remove(0);
            }
            memo.push((key, cut.clone()));
        }
        Ok(cut)
    }

    /// Where item `item` is first hit hard (world, where it is in
    /// `scene`, the document):
    /// a scratch copy of the scene with every mesh whole is simulated
    /// (Shatter's `impact:hit`, physics_shatter_hit.rs). Memoised by that
    /// copy's setup, so it is simulated again only when what moves or hits
    /// the mesh changes; `None` when nothing hits it.
    fn hit_of(scene: &Scene, item: u64) -> Option<DVec3> {
        static MEMO: Mutex<Vec<(u64, Option<DVec3>)>> = Mutex::new(Vec::new());
        let mut whole = scene.clone();
        whole.physics_poses = Default::default();
        for i in &mut whole.items {
            if let Some(b) = i.physics_body_mut() {
                b.breaks = false;
            }
        }
        let solver = whole.solver_of(whole.item(item)?)?;
        let setup = crate::physics_adapter::build_setup(&whole, solver).ok()??;
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (item, setup.setup.setup_hash()).hash(&mut h);
        let key = h.finish();
        if let Some((_, hit)) = MEMO
            .lock()
            .ok()
            .and_then(|m| m.iter().find(|(k, _)| *k == key).cloned())
        {
            return hit;
        }
        let probe = Editor {
            scene: whole,
            ..Editor::default()
        };
        let hit = probe.physics_shatter_hit(item).ok();
        if let Ok(mut memo) = MEMO.lock() {
            if memo.len() >= MEMO_SIZE {
                memo.remove(0);
            }
            memo.push((key, hit));
        }
        hit
    }

    /// What a cut depends on, hashed: the item (its pieces' ids), the mesh,
    /// where it is, the break settings and the hit.
    fn key_of(item: &Item, world: DMat4, body: &PhysicsBody, hit: Option<DVec3>) -> u64 {
        let mesh = &item.mesh;
        let mut h = std::collections::hash_map::DefaultHasher::new();
        item.id.hash(&mut h);
        hit.map(|p| p.to_array().map(f64::to_bits)).hash(&mut h);
        for p in &mesh.vertices {
            p.to_array().map(f64::to_bits).hash(&mut h);
        }
        for face in mesh.faces.iter() {
            face.vertices.hash(&mut h);
            face.material.hash(&mut h);
            face.smooth.hash(&mut h);
            face.uv
                .as_ref()
                .map(|uv| {
                    uv.iter()
                        .map(|c| c.to_array().map(f64::to_bits))
                        .collect::<Vec<_>>()
                })
                .hash(&mut h);
        }
        format!("{:?}", mesh.uv_maps).hash(&mut h);
        world.to_cols_array().map(f64::to_bits).hash(&mut h);
        (body.break_pieces, body.break_seed).hash(&mut h);
        h.finish()
    }
}
