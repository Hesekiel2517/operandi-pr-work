//! Shatter (physics stage 8, fracture): breaks a closed mesh into Voronoi
//! pieces ahead of the simulation and bonds the pieces that share a face,
//! so the body moves as one until a hit's force at a bond passes its
//! Break Force (stage 8b: on Rapier the bonded pieces are one compound
//! body, and a hit breaks the bonds near it; see the physics crate's
//! `rapier_bonds.rs`).
//!
//! Each piece is one Voronoi cell of seeds scattered inside the mesh: the
//! mesh is trimmed by the half-way plane to every other seed that reaches
//! it (Manifold's plane trim, so every cut is exact and every piece is
//! closed). A cell that falls apart into islands (a concave mesh) gives one
//! piece per island. Pieces become mesh items under a new group, each
//! centred on its own middle, made Dynamic bodies with a convex hull, and
//! every two pieces that share a cut face are joined by a Bond Dynamics
//! Constraint under a Bonds group. The source mesh is hidden and
//! keeps its own settings, so Undo or deleting the pieces brings it back.
//!
//! Operandi's own design after the common practice of DCC fracture tools
//! (pre-broken pieces glued together); names, defaults and the patterns
//! are *provisional* (PHYS-Q18).
use std::collections::BTreeMap;

use glam::{DMat4, DVec3};
use serde_json::{Map, Value};

use crate::physics::physics_shatter_look::{Look, faces_of};
use crate::physics_commands::{PhysicsCommand, boolean, id_arg, number, vector};
use crate::physics_constraints::ConstraintType;
use crate::physics_items::{PhysicsBody, PhysicsData};
use crate::{Command, Editor, Mesh, Result, Scene};

type Args = Map<String, Value>;

/// The most pieces one Shatter makes.
pub const MAX_PIECES: u32 = 500;
/// The most grains one breaking bond throws off.
pub const MAX_CRUMBS: u32 = 1000;
/// The most levels of Secondary Shatter.
pub const MAX_LEVELS: u32 = 3;
/// The most pieces one piece breaks into on a deeper level.
pub const MAX_SUB_PIECES: u32 = 50;
/// The material tag of the faces a cut makes.
pub const INSIDE_MATERIAL: &str = "Shatter Inside";
/// The name of a bond between two pieces.
pub const BOND_NAME: &str = "Bond";
/// Points this close to a cut's plane lie on it, metres.
const ON_PLANE: f64 = 1.0e-6;
/// Random tries per piece to place its seed inside the mesh: a thin or
/// hollow mesh refuses most, and past this Shatter makes fewer pieces.
const SEED_TRIES: u32 = 200;
/// Two seeds closer than this share of the mesh's size are one seed (their
/// half-way plane would be undefined).
const SEED_GAP: f64 = 1.0e-6;

/// Where the seeds of the pieces go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShatterPattern {
    /// Evenly through the mesh: pieces of about one size.
    #[default]
    Uniform,
    /// Crowded around the impact point: small pieces there, large ones
    /// away from it.
    Impact,
}

impl ShatterPattern {
    pub fn parse(word: &str) -> Result<Self> {
        match word {
            "uniform" => Ok(Self::Uniform),
            "impact" => Ok(Self::Impact),
            other => Err(format!(
                "Unknown shatter pattern {other}: uniform or impact"
            )),
        }
    }
}

/// What Shatter does.
#[derive(Clone, Debug, PartialEq)]
pub struct ShatterOptions {
    pub pieces: u32,
    pub seed: u32,
    pub pattern: ShatterPattern,
    /// Where the Impact pattern crowds its seeds (world space); the mesh's
    /// middle when `None`.
    pub impact: Option<DVec3>,
    /// How tightly the Impact pattern crowds its seeds: the seed's distance
    /// is the reach times a random share to this power (3 by default;
    /// lower spreads them further).
    pub crowding: i32,
    /// Aim the Impact pattern where the mesh is first hit hard in the
    /// simulation (physics_shatter_hit.rs); wins over `impact`.
    pub at_hit: bool,
    /// Bond neighbouring pieces.
    pub glue: bool,
    /// The bonds' Break Force, newtons of impact past the body's weight;
    /// `None` never breaks.
    pub break_force: Option<f64>,
    /// Pieces smaller than this share of the mesh's volume are left out.
    pub min_volume: f64,
    /// The pieces' density, kg/m³; a new body's default when `None`.
    pub density: Option<f64>,
    /// Secondary Shatter: 1 breaks the mesh once; 2 or 3 break every
    /// piece again into `sub_pieces` bonded pieces, level by level
    /// (physics_shatter_levels.rs).
    pub levels: u32,
    /// How many pieces each piece breaks into on the next level.
    pub sub_pieces: u32,
    /// Grains thrown off where a bond breaks (physics_shatter_crumbs.rs);
    /// 0 adds none.
    pub crumbs: u32,
}

impl Default for ShatterOptions {
    fn default() -> Self {
        Self {
            pieces: 20,
            seed: 1,
            pattern: ShatterPattern::Uniform,
            impact: None,
            crowding: 3,
            at_hit: false,
            glue: true,
            break_force: Some(500.0),
            min_volume: 0.0001,
            density: None,
            levels: 1,
            sub_pieces: 6,
            crumbs: 0,
        }
    }
}

/// One piece: its closed triangles in world space and the cell it came
/// from.
#[derive(Clone, Debug)]
pub struct Piece {
    pub points: Vec<DVec3>,
    /// Triangles, each with the face data of the polygon it came from.
    pub triangles: Vec<([u32; 3], Look)>,
    pub cell: usize,
    pub volume: f64,
}

/// The pieces of a mesh and the pairs of them that share a cut face (with
/// a point on that face).
#[derive(Clone, Debug, Default)]
pub struct Shattered {
    pub pieces: Vec<Piece>,
    pub bonds: Vec<(usize, usize, DVec3)>,
    /// Per bond, the level whose cut it glues: 0 for the first break, 1
    /// inside a piece broken again, and so on. Deeper bonds are stronger.
    pub bond_levels: Vec<u32>,
    /// Per bond, the cut's plane (`normal · p = offset`).
    pub(crate) bond_planes: Vec<(DVec3, f64)>,
}

/// A small, fixed random sequence (SplitMix64), so a seed always gives
/// the same pieces on every machine.
struct Random(u64);

impl Random {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// `mesh` (placed by `world`) broken into pieces as `o` says.
pub fn shatter_mesh(mesh: &Mesh, world: DMat4, o: &ShatterOptions) -> Result<Shattered> {
    if !(2..=MAX_PIECES).contains(&o.pieces) {
        return Err(format!("Pieces must be between 2 and {MAX_PIECES}"));
    }
    let soup = triangles_of(mesh, world)?;
    let solid = solid_of(&soup)?;
    let volume = solid.volume();
    if solid.is_empty() || volume <= 0.0 {
        return Err("Shatter needs a closed mesh (one that holds a volume)".into());
    }
    let seeds = seeds(&soup, o);
    if seeds.len() < 2 {
        return Err("Couldn't place seeds inside the mesh: is it closed?".into());
    }
    let mut out = Shattered::default();
    // Per cell, its pieces' indices and the planes that cut it.
    let mut cells: Vec<Vec<usize>> = Vec::with_capacity(seeds.len());
    for (i, &seed) in seeds.iter().enumerate() {
        let cell = cell_of(&solid, &seeds, i, seed);
        let mut mine = Vec::new();
        for island in cell.decompose() {
            let v = island.volume();
            if v <= volume * o.min_volume {
                continue;
            }
            mine.push(out.pieces.len());
            out.pieces.push(piece_of(&island, &soup, &seeds, i, v));
        }
        cells.push(mine);
    }
    if out.pieces.len() < 2 {
        return Err("The mesh didn't break into pieces: try more pieces".into());
    }
    for (a, b, at, cut) in bonds(&out.pieces, &cells, &seeds) {
        out.bonds.push((a, b, at));
        out.bond_levels.push(0);
        out.bond_planes.push(cut);
    }
    crate::physics::physics_shatter_levels::break_again(out, o)
}

/// The mesh's polygons as world-space triangles with their face data.
fn triangles_of(mesh: &Mesh, world: DMat4) -> Result<Vec<([DVec3; 3], Look)>> {
    let tris = crate::static_mesh::triangulated(mesh)?;
    let mut out = Vec::with_capacity(tris.faces.len());
    for (f, face) in tris.faces.iter().enumerate() {
        if face.vertices.len() != 3 || tris.is_polyline(f) {
            continue;
        }
        let p = face
            .vertices
            .iter()
            .map(|&v| world.transform_point3(tris.vertices[v as usize]))
            .collect::<Vec<_>>();
        out.push(([p[0], p[1], p[2]], Look::of_face(&tris, f)));
    }
    if out.is_empty() {
        return Err("Shatter needs a mesh with polygons".into());
    }
    Ok(out)
}

/// The triangles as one Manifold solid, each source triangle its own run
/// so pieces keep their outside faces' materials.
fn solid_of(soup: &[([DVec3; 3], Look)]) -> Result<manifold_csg::Manifold> {
    // Weld equal points so Manifold sees a closed surface.
    let mut index: BTreeMap<[u64; 3], u32> = BTreeMap::new();
    let mut pos: Vec<f64> = Vec::new();
    let mut idx: Vec<u64> = Vec::new();
    for (tri, _) in soup {
        for p in tri {
            let key = p.to_array().map(f64::to_bits);
            let n = *index.entry(key).or_insert_with(|| {
                pos.extend_from_slice(&p.to_array());
                (pos.len() / 3 - 1) as u32
            });
            idx.push(u64::from(n));
        }
    }
    let starts: Vec<u64> = (0..=soup.len() as u64).map(|t| 3 * t).collect();
    let ids: Vec<u32> = (0..soup.len() as u32).map(|t| RUN_BASE + t).collect();
    let gl = manifold_csg::MeshGL64::new_with_options(
        &pos,
        3,
        &idx,
        manifold_csg::MeshGL64Options::new().runs(&starts, &ids),
    )
    .map_err(|e| format!("Shatter needs a closed mesh: {e}"))?;
    manifold_csg::Manifold::from_meshgl64(&gl)
        .map_err(|e| format!("Shatter needs a closed mesh: {e}"))
}

/// Source triangle run ids start here, far above Manifold's own.
const RUN_BASE: u32 = 1 << 30;

/// Whether `p` is inside the triangles (a ray along +X crosses them an
/// odd number of times).
fn inside(soup: &[([DVec3; 3], Look)], p: DVec3) -> bool {
    let mut crossings = 0;
    for ([a, b, c], _) in soup {
        // The ray p + t·X meets the triangle's plane where the YZ
        // barycentric weights are all of one sign.
        let (ay, az) = (a.y - p.y, a.z - p.z);
        let (by, bz) = (b.y - p.y, b.z - p.z);
        let (cy, cz) = (c.y - p.y, c.z - p.z);
        let w0 = by * cz - bz * cy;
        let w1 = cy * az - cz * ay;
        let w2 = ay * bz - az * by;
        if !((w0 > 0.0 && w1 > 0.0 && w2 > 0.0) || (w0 < 0.0 && w1 < 0.0 && w2 < 0.0)) {
            continue;
        }
        let x = (w0 * a.x + w1 * b.x + w2 * c.x) / (w0 + w1 + w2);
        if x > p.x {
            crossings += 1;
        }
    }
    crossings % 2 == 1
}

/// The seeds: `o.pieces` points inside the mesh, placed by the pattern.
fn seeds(soup: &[([DVec3; 3], Look)], o: &ShatterOptions) -> Vec<DVec3> {
    let (lo, hi) = soup.iter().flat_map(|(t, _)| t.iter()).fold(
        (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    );
    let size = hi - lo;
    let middle = (lo + hi) * 0.5;
    let impact = o.impact.unwrap_or(middle);
    let reach = size.length();
    let mut random = Random(u64::from(o.seed));
    let mut out = Vec::with_capacity(o.pieces as usize);
    let mut tries = 0;
    while out.len() < o.pieces as usize && tries < o.pieces * SEED_TRIES {
        tries += 1;
        let p = match o.pattern {
            ShatterPattern::Uniform => {
                lo + size * DVec3::new(random.next(), random.next(), random.next())
            }
            ShatterPattern::Impact => {
                let z = 2.0 * random.next() - 1.0;
                let turn = std::f64::consts::TAU * random.next();
                let r = (1.0 - z * z).sqrt();
                let along = DVec3::new(r * turn.cos(), z, r * turn.sin());
                // Cubed by default: most seeds close to the impact.
                impact + along * reach * random.next().powi(o.crowding)
            }
        };
        if inside(soup, p) && out.iter().all(|q: &DVec3| q.distance(p) > reach * SEED_GAP) {
            out.push(p);
        }
    }
    out
}

/// Seed `i`'s Voronoi cell of the solid: trimmed by the half-way plane to
/// every other seed whose plane still crosses what is left.
fn cell_of(
    solid: &manifold_csg::Manifold,
    seeds: &[DVec3],
    i: usize,
    seed: DVec3,
) -> manifold_csg::Manifold {
    // Nearest seeds first: their planes cut the most, so later ones are
    // mostly skipped by the bounding-box test.
    let mut order: Vec<usize> = (0..seeds.len()).filter(|&j| j != i).collect();
    order.sort_by(|&a, &b| {
        seed.distance_squared(seeds[a])
            .total_cmp(&seed.distance_squared(seeds[b]))
            .then(a.cmp(&b))
    });
    let mut cell = solid.clone();
    for j in order {
        let (normal, offset) = plane(seed, seeds[j]);
        let Some(bb) = cell.bounding_box() else {
            break;
        };
        let (lo, hi) = (DVec3::from(bb.min()), DVec3::from(bb.max()));
        // Every corner on the kept side: this plane doesn't cut.
        let corners = (0..8).map(|k| {
            DVec3::new(
                if k & 1 == 0 { lo.x } else { hi.x },
                if k & 2 == 0 { lo.y } else { hi.y },
                if k & 4 == 0 { lo.z } else { hi.z },
            )
        });
        if corners.into_iter().all(|c| normal.dot(c) >= offset) {
            continue;
        }
        cell = cell.trim_by_plane(normal.to_array(), offset);
        if cell.is_empty() {
            break;
        }
    }
    cell
}

/// The half-way plane between seeds `a` and `b`, facing `a`:
/// `normal · p = offset`.
pub(crate) fn plane(a: DVec3, b: DVec3) -> (DVec3, f64) {
    let normal = (a - b).normalize();
    (normal, normal.dot((a + b) * 0.5))
}

/// An island of cell `cell` as a piece: its triangles keep their source
/// polygon's face data; faces on a cut plane get the inside material.
fn piece_of(
    island: &manifold_csg::Manifold,
    soup: &[([DVec3; 3], Look)],
    seeds: &[DVec3],
    cell: usize,
    volume: f64,
) -> Piece {
    let gl = island.to_meshgl64();
    let props = gl.num_prop();
    let points: Vec<DVec3> = gl
        .vert_properties()
        .chunks(props)
        .map(|c| DVec3::new(c[0], c[1], c[2]))
        .collect();
    let verts = gl.tri_verts();
    let starts = gl.run_index();
    let ids = gl.run_original_id();
    let mut triangles = Vec::with_capacity(verts.len() / 3);
    for (r, &id) in ids.iter().enumerate() {
        let (from, to) = (starts[r] as usize, starts[r + 1] as usize);
        for t in verts[from..to].chunks(3) {
            let tri = [t[0] as u32, t[1] as u32, t[2] as u32];
            let at = tri.map(|v| points[v as usize]);
            let source = id.checked_sub(RUN_BASE).and_then(|s| soup.get(s as usize));
            let look = match source {
                Some((corners, look)) if !on_a_cut(&at, seeds, cell) => look.on(corners, at),
                _ => Look::inside(),
            };
            triangles.push((tri, look));
        }
    }
    Piece {
        points,
        triangles,
        cell,
        volume,
    }
}

/// Whether a triangle lies on a half-way plane of cell `cell`'s seed.
fn on_a_cut(tri: &[DVec3; 3], seeds: &[DVec3], cell: usize) -> bool {
    let seed = seeds[cell];
    seeds.iter().enumerate().any(|(j, &other)| {
        if j == cell {
            return false;
        }
        let (normal, offset) = plane(seed, other);
        tri.iter()
            .all(|p| (normal.dot(*p) - offset).abs() <= ON_PLANE * (1.0 + offset.abs()))
    })
}

/// Pairs of pieces from neighbouring cells that share a cut face: each has
/// a triangle on the cells' half-way plane, and those faces overlap.
fn bonds(
    pieces: &[Piece],
    cells: &[Vec<usize>],
    seeds: &[DVec3],
) -> Vec<(usize, usize, DVec3, (DVec3, f64))> {
    let mut out = Vec::new();
    for (i, mine) in cells.iter().enumerate() {
        for (j, theirs) in cells.iter().enumerate().skip(i + 1) {
            let (normal, offset) = plane(seeds[i], seeds[j]);
            for &a in mine {
                let Some(face_a) = face_on(&pieces[a], normal, offset) else {
                    continue;
                };
                for &b in theirs {
                    let Some(face_b) = face_on(&pieces[b], normal, offset) else {
                        continue;
                    };
                    if overlap(&face_a, &face_b) {
                        let at = (face_a.0 + face_a.1 + face_b.0 + face_b.1) * 0.25;
                        out.push((a, b, at, (normal, offset)));
                    }
                }
            }
        }
    }
    out
}

/// The bounding box of a piece's triangles on a plane, if it has any.
pub(crate) fn face_on(piece: &Piece, normal: DVec3, offset: f64) -> Option<(DVec3, DVec3)> {
    let tol = ON_PLANE * (1.0 + offset.abs());
    let mut found: Option<(DVec3, DVec3)> = None;
    for (tri, _) in &piece.triangles {
        let p = tri.map(|v| piece.points[v as usize]);
        if p.iter().all(|q| (normal.dot(*q) - offset).abs() <= tol) {
            for q in p {
                found = Some(match found {
                    Some((lo, hi)) => (lo.min(q), hi.max(q)),
                    None => (q, q),
                });
            }
        }
    }
    found
}

/// Whether two boxes overlap by more than a sliver.
pub(crate) fn overlap(a: &(DVec3, DVec3), b: &(DVec3, DVec3)) -> bool {
    let lo = a.0.max(b.0);
    let hi = a.1.min(b.1);
    let d = hi - lo;
    // On a plane one extent is about 0; the other two must overlap.
    let mut sides = [d.x, d.y, d.z];
    sides.sort_by(f64::total_cmp);
    sides[0] > -1.0e-6 && sides[1] > 1.0e-6
}

/// A piece as a mesh centred on its own middle, and that middle.
pub(crate) fn piece_mesh(piece: &Piece) -> (Mesh, DVec3) {
    let centre = piece.points.iter().copied().sum::<DVec3>() / piece.points.len().max(1) as f64;
    let (faces, uv_maps) = faces_of(&piece.triangles);
    let mesh = Mesh {
        vertices: piece.points.iter().map(|p| *p - centre).collect(),
        faces: faces.into(),
        uv_maps: uv_maps.into(),
        ..Default::default()
    };
    (mesh, centre)
}

impl Editor {
    /// Shatter mesh item `item` as `o` says: one undo step.
    pub(crate) fn physics_shatter(&mut self, item: u64, mut o: ShatterOptions) -> Result<()> {
        let source = self.scene.item(item).ok_or("There is no such item")?;
        if !source.is_mesh() || source.is_particles() || source.replicator.is_some() {
            return Err("Select a closed mesh to shatter".into());
        }
        let name = source.name.clone();
        let world = self.scene.world_matrix(item)?;
        if o.at_hit {
            o.impact = Some(self.physics_shatter_hit(item)?);
        }
        let shattered = shatter_mesh(&source.mesh, world, &o)?;
        let before = self.scene.clone();
        let group = add_pieces(&mut self.scene, &name, &shattered, &o)?;
        let source = self.scene.item_mut(item).expect("checked");
        source.visible = false;
        if matches!(source.common.physics.as_deref(), Some(PhysicsData::Body(_))) {
            source.common.physics = None;
        }
        self.scene.select_item(Some(group));
        self.record("Shatter".into(), before);
        Ok(())
    }
}

/// Adds the pieces under a new group (and their glue under a Bonds group
/// in it); returns the group.
fn add_pieces(scene: &mut Scene, name: &str, s: &Shattered, o: &ShatterOptions) -> Result<u64> {
    if scene.dynamics_solvers().next().is_none() {
        scene.add_dynamics_solver()?;
    }
    let group = scene.add_group_locator_named(Some(scene.free_name(&format!("{name} Pieces"))))?;
    let mut ids = Vec::with_capacity(s.pieces.len());
    for (k, piece) in s.pieces.iter().enumerate() {
        let (mesh, centre) = piece_mesh(piece);
        let piece_name = scene.free_name(&format!("{name} Piece {:03}", k + 1));
        scene.new_mesh_named(Some(piece_name))?;
        let item = scene.active_mut().ok_or("the new piece went missing")?;
        item.mesh = mesh.into();
        item.transform.translation = centre;
        item.parent = Some(group);
        let mut body = PhysicsBody::default();
        if let Some(density) = o.density {
            body.density = density;
        }
        item.common.physics = Some(Box::new(PhysicsData::Body(body)));
        ids.push(item.id);
    }
    if o.glue && !s.bonds.is_empty() {
        let bonds = scene.add_group_locator_named(Some(scene.free_name("Bonds")))?;
        scene.item_mut(bonds).expect("just added").parent = Some(group);
        for (k, &(a, b, at)) in s.bonds.iter().enumerate() {
            let level = s.bond_levels.get(k).copied().unwrap_or(0);
            let id = scene.add_physics_constraint(
                ConstraintType::Bond,
                ids[a],
                Some(ids[b]),
                at,
                BOND_NAME,
            )?;
            let item = scene.item_mut(id).expect("just added");
            item.parent = Some(bonds);
            if let Some(PhysicsData::Constraint(c)) = item.common.physics.as_deref_mut() {
                c.break_force = o
                    .break_force
                    .map(|f| crate::physics::physics_shatter_levels::level_force(f, level));
            }
        }
    }
    if o.crumbs > 0 {
        crate::physics::physics_shatter_crumbs::add_crumbs(scene, group, name, s, o)?;
    }
    Ok(group)
}

/// `operandi.physics.shatter`'s options from its arguments.
fn options(a: &Args) -> Result<ShatterOptions> {
    let mut o = match a.get("preset") {
        None => ShatterOptions::default(),
        Some(Value::String(word)) => crate::physics_shatter_presets::shatter_preset(word)
            .ok_or_else(|| format!("no Shatter preset is called {word}"))?
            .options(),
        Some(_) => return Err("preset is a word, such as glass".into()),
    };
    if a.contains_key("pieces") {
        let v = number_named(a, "pieces")?;
        if v.fract() != 0.0 || !(2.0..=f64::from(MAX_PIECES)).contains(&v) {
            return Err(format!("pieces is a whole number from 2 to {MAX_PIECES}"));
        }
        o.pieces = v as u32;
    }
    if a.contains_key("seed") {
        let v = number_named(a, "seed")?;
        if v.fract() != 0.0 || !(0.0..=f64::from(u32::MAX)).contains(&v) {
            return Err("seed is a whole number".into());
        }
        o.seed = v as u32;
    }
    if let Some(Value::String(p)) = a.get("pattern") {
        o.pattern = ShatterPattern::parse(p)?;
    }
    match a.get("impact") {
        None => {}
        Some(Value::String(s)) if s.eq_ignore_ascii_case("hit") => {
            o.at_hit = true;
            if !a.contains_key("pattern") {
                o.pattern = ShatterPattern::Impact;
            }
        }
        Some(_) => o.impact = Some(vector_named(a, "impact")?),
    }
    if a.contains_key("glue") {
        o.glue = boolean_named(a, "glue")?;
    }
    match a.get("breakForce") {
        None => {}
        Some(Value::String(s)) if s.eq_ignore_ascii_case("none") => o.break_force = None,
        Some(_) => {
            let v = number_named(a, "breakForce")?;
            if !(v.is_finite() && v > 0.0) {
                return Err("breakForce is above 0 newtons, or none".into());
            }
            o.break_force = Some(v);
        }
    }
    if a.contains_key("levels") {
        let v = number_named(a, "levels")?;
        if v.fract() != 0.0 || !(1.0..=f64::from(MAX_LEVELS)).contains(&v) {
            return Err(format!("levels is a whole number from 1 to {MAX_LEVELS}"));
        }
        o.levels = v as u32;
    }
    if a.contains_key("subPieces") {
        let v = number_named(a, "subPieces")?;
        if v.fract() != 0.0 || !(2.0..=f64::from(MAX_SUB_PIECES)).contains(&v) {
            return Err(format!(
                "subPieces is a whole number from 2 to {MAX_SUB_PIECES}"
            ));
        }
        o.sub_pieces = v as u32;
    }
    if a.contains_key("crumbs") {
        let v = number_named(a, "crumbs")?;
        if v.fract() != 0.0 || !(0.0..=f64::from(MAX_CRUMBS)).contains(&v) {
            return Err(format!("crumbs is a whole number from 0 to {MAX_CRUMBS}"));
        }
        o.crumbs = v as u32;
    }
    if a.contains_key("minVolume") {
        let v = number_named(a, "minVolume")?;
        if !(0.0..=0.5).contains(&v) {
            return Err("minVolume is a share of the mesh's volume, 0 to 0.5".into());
        }
        o.min_volume = v;
    }
    Ok(o)
}

/// The shared argument readers read `value`; Shatter's arguments have
/// their own names, so each is read as if it were `value`.
fn as_value(a: &Args, key: &str) -> Args {
    let mut one = Map::new();
    if let Some(v) = a.get(key) {
        one.insert("value".into(), v.clone());
    }
    one
}

fn number_named(a: &Args, key: &str) -> Result<f64> {
    number(&as_value(a, key)).map_err(|_| format!("{key} is a number"))
}

fn boolean_named(a: &Args, key: &str) -> Result<bool> {
    boolean(&as_value(a, key)).map_err(|_| format!("{key} is on or off"))
}

fn vector_named(a: &Args, key: &str) -> Result<DVec3> {
    vector(&as_value(a, key)).map_err(|_| format!("{key} is [x, y, z] in metres"))
}

/// The handler of `operandi.physics.shatter`.
pub fn run(e: &mut Editor, a: &Args) -> Result<Option<Command>> {
    let item = match id_arg(a, "item")? {
        Some(id) => id,
        None => e
            .scene
            .selection
            .item
            .or_else(|| e.scene.active().map(|i| i.id))
            .ok_or("Select a closed mesh to shatter")?,
    };
    Ok(Some(Command::Physics(PhysicsCommand::Shatter {
        item,
        options: options(a)?,
    })))
}
