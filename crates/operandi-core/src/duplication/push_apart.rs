//! Push Apart items (Replicators 2.0, RP2-Q07, provisional): a point
//! operator between a point source and an Instancer, so copies don't
//! overlap. Its **Input** is a generator, a mesh (its points) or another
//! Push Apart; an Instancer picks the Push Apart as its Point Source.
//!
//! The copies' shapes come from the Instancer it feeds (the first one in
//! the Items list that reads it): each point's copy as that Instancer
//! places it (variant pick, random rotation and scale, Base Scale), so a
//! big rock pushes harder than a pebble. Shapes:
//! - **Sphere**: the sphere round the prototype's bounding box.
//! - **Footprint**: the same centre, sized by the box's X and Z extent
//!   only, so tall copies (trees, posts) can stand close by their base.
//! - **Detailed**: up to 27 spheres covering the cells of a 3 x 3 x 3 grid
//!   the prototype's mesh passes through, so an L-shaped or hollow
//!   prototype can nestle closer than its bounding sphere allows.
//!
//! Modes:
//! - **Push Apart** moves overlapping points apart, a fixed number of
//!   rounds (Iterations); each round every overlapping pair moves half of
//!   its overlap each way. A point from a Surface Generator only slides on
//!   its polygon's plane, one from a Curve Generator only along its curve's
//!   direction. With **Remove Leftovers** on, points still overlapping
//!   after the last round are dropped, so no copies overlap.
//! - **Remove Overlaps** moves nothing and drops points instead.
//!
//! Dropping goes in instance-id order: a point is kept when it overlaps no
//! point kept before it. Everything depends only on the input points and
//! the settings, never on timing or thread order, and it is solved on the
//! points as the source makes them (its rest pose): an item's animated
//! transform moves the solved points as one, so copies don't jitter. The
//! result is remembered while its input doesn't change, so a drag or a
//! playback doesn't solve it again each frame.
use super::point_set::PointSet;
use crate::{Mesh, Result, Scene};
use glam::{DMat4, DVec3};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

/// The name of a new Push Apart item.
pub const PUSH_APART_NAME: &str = "Push Apart";
/// Most Iterations.
pub const MAX_ITERATIONS: u32 = 200;

/// The prototype's shape for overlap tests.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    #[default]
    Sphere,
    Footprint,
    Detailed,
}

impl Shape {
    pub const ALL: [Shape; 3] = [Shape::Sphere, Shape::Footprint, Shape::Detailed];
    pub fn label(self) -> &'static str {
        match self {
            Shape::Sphere => "Sphere",
            Shape::Footprint => "Footprint",
            Shape::Detailed => "Detailed",
        }
    }
}

/// What happens to overlapping points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    PushApart,
    RemoveOverlaps,
}

impl Mode {
    pub const ALL: [Mode; 2] = [Mode::PushApart, Mode::RemoveOverlaps];
    pub fn label(self) -> &'static str {
        match self {
            Mode::PushApart => "Push Apart",
            Mode::RemoveOverlaps => "Remove Overlaps",
        }
    }
}

/// A Push Apart item's settings, shown in Properties.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PushApart {
    /// The item whose points come in (0: none yet).
    pub input: u64,
    pub shape: Shape,
    pub mode: Mode,
    /// Extra room kept between copies, metres.
    pub padding: f64,
    /// Rounds of pushing (Push Apart mode).
    pub iterations: u32,
    /// Drop points still overlapping after the last round.
    pub remove_leftovers: bool,
}

impl Default for PushApart {
    fn default() -> Self {
        Self {
            input: 0,
            shape: Shape::Sphere,
            mode: Mode::PushApart,
            padding: 0.,
            iterations: 20,
            remove_leftovers: true,
        }
    }
}

impl PushApart {
    pub fn validate(&self) -> Result<()> {
        if !(self.padding.is_finite() && self.padding >= 0.) {
            return Err("Padding is a distance from 0 up".into());
        }
        if !(1..=MAX_ITERATIONS).contains(&self.iterations) {
            return Err(format!("Iterations go from 1 to {MAX_ITERATIONS}"));
        }
        Ok(())
    }
}

/// Whether item `input` may feed Push Apart `item`: a point source that
/// isn't `item` and doesn't read `item` back through other Push Aparts.
pub fn can_feed(scene: &Scene, item: u64, input: u64) -> bool {
    let mut at = input;
    for _ in 0..=scene.items.len() {
        if at == item {
            return false;
        }
        let Some(i) = scene.item(at) else {
            return false;
        };
        match i.push_apart.as_deref() {
            Some(p) => at = p.input,
            None => return i.is_mesh() || i.generator.is_some(),
        }
    }
    false
}

/// The Instancer whose prototypes give Push Apart `id` its shapes.
pub fn shaping_instancer(scene: &Scene, id: u64) -> Option<u64> {
    scene
        .items
        .iter()
        .find(|i| i.replicator.as_ref().is_some_and(|r| r.point_source == id))
        .map(|i| i.id)
}

/// Up to `limit` points of Push Apart item `id`; `None` when it has no
/// usable input.
pub fn pushed(scene: &Scene, id: u64, limit: usize) -> Option<PointSet> {
    let settings = scene.item(id)?.push_apart.as_deref()?;
    if !can_feed(scene, id, settings.input) {
        return None;
    }
    // The whole input: dropping copies past the limit first would change
    // what the others are pushed by.
    let input = super::point_set::of_item(scene, settings.input, super::replicator::MAX_COPIES)?;
    let bodies = match shaping_instancer(scene, id) {
        Some(rep) => bodies(scene, rep, &input, settings.shape),
        // Nothing reads it yet: points pass as they are.
        None => vec![None; input.len()],
    };
    let out = solve(&input, &bodies, settings);
    if out.len() > limit {
        let past: Vec<bool> = (0..out.len()).map(|i| i >= limit).collect();
        return Some(out.without(&past));
    }
    Some(out)
}

// ---------------------------------------------------------- shapes

/// One copy's shape in the point set's space: spheres as offsets from the
/// point (so they move with it) and radii.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Body {
    spheres: Vec<(DVec3, f64)>,
    /// Bounds every sphere: offset and radius.
    bound: (DVec3, f64),
}

impl Body {
    fn hash(&self, h: &mut impl Hasher) {
        for (c, r) in &self.spheres {
            hash_vec(h, *c);
            r.to_bits().hash(h);
        }
    }
}

/// A prototype mesh's shape in its own space.
struct Outline {
    /// Bounding box centre and the two radii (whole box; X and Z only).
    centre: DVec3,
    sphere: f64,
    footprint: f64,
    /// The Detailed spheres.
    cells: Vec<(DVec3, f64)>,
}

fn outline(mesh: &Mesh) -> Option<Outline> {
    let used = mesh.used_points();
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    for (v, p) in mesh.vertices.iter().enumerate() {
        if used.get(v).copied().unwrap_or(false) && p.is_finite() {
            lo = lo.min(*p);
            hi = hi.max(*p);
        }
    }
    if !(lo.is_finite() && hi.is_finite()) {
        return None;
    }
    let centre = (lo + hi) / 2.;
    let half = (hi - lo) / 2.;
    let sphere = half.length();
    let footprint = half.x.hypot(half.z);
    // Detailed: the cells of a 3 x 3 x 3 grid over the box that the mesh
    // passes through (its points, and samples across its polygons).
    const N: usize = 3;
    let size = (hi - lo).max(DVec3::splat(1e-9)) / N as f64;
    let mut hit = [false; N * N * N];
    let mut mark = |p: DVec3| {
        let c = ((p - lo) / size).floor();
        let at = |x: f64| (x.max(0.) as usize).min(N - 1);
        hit[at(c.x) + N * (at(c.y) + N * at(c.z))] = true;
    };
    let step = size.min_element().max(1e-9) / 2.;
    for f in 0..mesh.faces.len() {
        let Ok(tris) = mesh.surface_triangles(f) else {
            for &v in &mesh.faces[f].vertices {
                mark(mesh.vertices[v as usize]);
            }
            continue;
        };
        let face = &mesh.faces[f];
        for [a, b, c] in tris {
            let [a, b, c] = [a, b, c].map(|k| mesh.vertices[face.vertices[k] as usize]);
            let longest = a.distance(b).max(b.distance(c)).max(c.distance(a));
            let n = ((longest / step).ceil() as usize).clamp(1, 64);
            for i in 0..=n {
                for j in 0..=n - i {
                    let (u, v) = (i as f64 / n as f64, j as f64 / n as f64);
                    mark(a + (b - a) * u + (c - a) * v);
                }
            }
        }
    }
    let radius = (size / 2.).length();
    let cells = (0..N * N * N)
        .filter(|k| hit[*k])
        .map(|k| {
            let (x, y, z) = (k % N, (k / N) % N, k / (N * N));
            let corner = lo + size * DVec3::new(x as f64, y as f64, z as f64);
            (corner + size / 2., radius)
        })
        .collect();
    Some(Outline {
        centre,
        sphere,
        footprint,
        cells,
    })
}

fn outline_of(slot: &crate::MeshSlot) -> Arc<Option<Outline>> {
    slot.shared().derived(outline)
}

/// Each point's copy shape, as Instancer `rep` would place it; `None` for
/// a point it gives no copy.
fn bodies(scene: &Scene, rep: u64, set: &PointSet, shape: Shape) -> Vec<Option<Body>> {
    let placed = super::replicator::placements(scene, rep, set);
    let mut outlines: HashMap<u64, Arc<Option<Outline>>> = HashMap::new();
    placed
        .into_iter()
        .enumerate()
        .map(|(i, place)| {
            let (member, local) = place?;
            let outline = match outlines.get(&member) {
                Some(o) => o.clone(),
                None => {
                    let o = outline_of(&scene.item(member)?.mesh);
                    outlines.insert(member, o.clone());
                    o
                }
            };
            let outline = outline.as_ref().as_ref()?;
            // The copy's matrix in the set's space, and its point.
            let at = set.positions[i];
            let grow = max_scale(local);
            let spheres: Vec<(DVec3, f64)> = match shape {
                Shape::Sphere => vec![(outline.centre, outline.sphere)],
                Shape::Footprint => vec![(outline.centre, outline.footprint)],
                Shape::Detailed => outline.cells.clone(),
            }
            .into_iter()
            .map(|(c, r)| (local.transform_point3(c) - at, r * grow))
            .collect();
            let mid = spheres.iter().map(|s| s.0).sum::<DVec3>() / spheres.len().max(1) as f64;
            let reach = spheres
                .iter()
                .map(|(c, r)| c.distance(mid) + r)
                .fold(0., f64::max);
            (reach.is_finite() && reach > 0.).then_some(Body {
                spheres,
                bound: (mid, reach),
            })
        })
        .collect()
}

fn max_scale(m: DMat4) -> f64 {
    m.x_axis
        .truncate()
        .length()
        .max(m.y_axis.truncate().length())
        .max(m.z_axis.truncate().length())
}

// ---------------------------------------------------------- solving

/// How far bodies `a` at `pa` and `b` at `pb` overlap (plus `pad`), and
/// the direction from `a` to `b`; `None` when they don't.
fn overlap(a: &Body, pa: DVec3, b: &Body, pb: DVec3, pad: f64) -> Option<(f64, DVec3)> {
    let (ca, cb) = (pa + a.bound.0, pb + b.bound.0);
    if ca.distance(cb) >= a.bound.1 + b.bound.1 + pad {
        return None;
    }
    let mut best: Option<(f64, DVec3)> = None;
    for (oa, ra) in &a.spheres {
        for (ob, rb) in &b.spheres {
            let (sa, sb) = (pa + *oa, pb + *ob);
            let depth = ra + rb + pad - sa.distance(sb);
            if depth > 1e-12 && best.is_none_or(|(d, _)| depth > d) {
                best = Some((depth, sb - sa));
            }
        }
    }
    best
}

/// A repeatable direction for two points on the same spot.
fn tie_break(a: u64, b: u64) -> DVec3 {
    let h = super::surface_generator::mix(0, (a & 0xFFFF_FFFF) as u32, b, 0x9A27);
    let angle = (h >> 11) as f64 / (1u64 << 53) as f64 * std::f64::consts::TAU;
    DVec3::new(angle.cos(), 0.31, angle.sin())
}

/// The cell of a uniform grid holding `p`.
fn cell(p: DVec3, size: f64) -> (i64, i64, i64) {
    let c = (p / size).floor();
    (c.x as i64, c.y as i64, c.z as i64)
}

/// Every pair of bodies close enough to overlap, each once, lower index
/// first, in a fixed order.
fn pairs(
    set: &PointSet,
    bodies: &[Option<Body>],
    order: &[usize],
    pad: f64,
) -> Vec<(usize, usize)> {
    let reach = order
        .iter()
        .filter_map(|&i| bodies[i].as_ref().map(|b| b.bound.1))
        .fold(0., f64::max);
    let size = (2. * reach + pad).max(1e-6);
    let centre =
        |i: usize| set.positions[i] + bodies[i].as_ref().map_or(DVec3::ZERO, |b| b.bound.0);
    let mut grid: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
    for &i in order {
        if bodies[i].is_some() {
            grid.entry(cell(centre(i), size)).or_default().push(i);
        }
    }
    let mut out = Vec::new();
    for &i in order {
        if bodies[i].is_none() {
            continue;
        }
        let (x, y, z) = cell(centre(i), size);
        let mut near = Vec::new();
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(list) = grid.get(&(x + dx, y + dy, z + dz)) {
                        near.extend(list.iter().copied().filter(|&j| j > i));
                    }
                }
            }
        }
        near.sort_unstable();
        out.extend(near.into_iter().map(|j| (i, j)));
    }
    out
}

/// Keeps a moved point on what it slides on: its polygon's plane (normal)
/// or its curve's direction (tangent).
fn constrain(set: &PointSet, i: usize, d: DVec3) -> DVec3 {
    if let Some(n) = set.normals.get(i) {
        d - *n * d.dot(*n)
    } else if let Some(t) = set.tangents.get(i) {
        *t * d.dot(*t)
    } else {
        d
    }
}

/// The input's points pushed apart and thinned as `settings` say.
fn solve(input: &PointSet, bodies: &[Option<Body>], settings: &PushApart) -> PointSet {
    if bodies.iter().all(Option::is_none) {
        return input.clone();
    }
    let key = memo_key(input, bodies, settings);
    // The key leaves out the input's world matrix, so a moving source
    // reuses its solve; the answer takes the input's current one.
    if let Some(hit) = memo_get(key) {
        return PointSet {
            world: input.world,
            ..(*hit).clone()
        };
    }
    let mut set = input.clone();
    // Instance-id order, so the result doesn't depend on point order.
    let mut order: Vec<usize> = (0..set.len()).collect();
    order.sort_by_key(|&i| (set.ids[i], i));
    let pad = settings.padding;
    if settings.mode == Mode::PushApart {
        for _ in 0..settings.iterations {
            let mut moves = vec![DVec3::ZERO; set.len()];
            let mut any = false;
            for (i, j) in pairs(&set, bodies, &order, pad) {
                let (Some(a), Some(b)) = (&bodies[i], &bodies[j]) else {
                    continue;
                };
                let Some((depth, mut dir)) = overlap(a, set.positions[i], b, set.positions[j], pad)
                else {
                    continue;
                };
                if dir.length_squared() < 1e-24 {
                    dir = tie_break(set.ids[i], set.ids[j]);
                }
                let push = dir.normalize() * (depth / 2.);
                moves[i] -= push;
                moves[j] += push;
                any = true;
            }
            if !any {
                break;
            }
            for (i, m) in moves.into_iter().enumerate() {
                let m = constrain(&set, i, m);
                set.positions[i] += m;
            }
        }
    }
    if settings.mode == Mode::RemoveOverlaps || settings.remove_leftovers {
        let mut drop = vec![false; set.len()];
        let mut kept = vec![false; set.len()];
        // Each pair once, lower index first; walk in id order and drop a
        // point that overlaps one already kept.
        let mut rank = vec![0usize; set.len()];
        for (r, &i) in order.iter().enumerate() {
            rank[i] = r;
        }
        let mut neighbours: HashMap<usize, Vec<usize>> = HashMap::new();
        for (i, j) in pairs(&set, bodies, &order, pad) {
            let (Some(a), Some(b)) = (&bodies[i], &bodies[j]) else {
                continue;
            };
            if overlap(a, set.positions[i], b, set.positions[j], pad).is_some() {
                let (early, late) = if rank[i] < rank[j] { (i, j) } else { (j, i) };
                neighbours.entry(late).or_default().push(early);
            }
        }
        for &i in &order {
            if neighbours
                .get(&i)
                .is_some_and(|before| before.iter().any(|&e| kept[e]))
            {
                drop[i] = true;
            } else {
                kept[i] = true;
            }
        }
        set = set.without(&drop);
    }
    memo_put(key, Arc::new(set.clone()));
    set
}

// ---------------------------------------------------------- memo

fn hash_vec(h: &mut impl Hasher, v: DVec3) {
    v.x.to_bits().hash(h);
    v.y.to_bits().hash(h);
    v.z.to_bits().hash(h);
}

fn memo_key(input: &PointSet, bodies: &[Option<Body>], s: &PushApart) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    input.ids.hash(&mut h);
    for p in &input.positions {
        hash_vec(&mut h, *p);
    }
    for n in input.normals.iter().chain(&input.tangents) {
        hash_vec(&mut h, *n);
    }
    input.normals.len().hash(&mut h);
    for b in bodies {
        match b {
            Some(b) => b.hash(&mut h),
            None => 0u8.hash(&mut h),
        }
    }
    (s.shape, s.mode, s.iterations, s.remove_leftovers).hash(&mut h);
    s.padding.to_bits().hash(&mut h);
    h.finish()
}

/// The last few solves (a handful of Push Aparts in a scene).
static MEMO: Mutex<Vec<(u64, Arc<PointSet>)>> = Mutex::new(Vec::new());
const MEMO_SIZE: usize = 8;

fn memo_get(key: u64) -> Option<Arc<PointSet>> {
    let memo = MEMO.lock().ok()?;
    memo.iter().find(|(k, _)| *k == key).map(|(_, s)| s.clone())
}

fn memo_put(key: u64, set: Arc<PointSet>) {
    if let Ok(mut memo) = MEMO.lock() {
        memo.retain(|(k, _)| *k != key);
        if memo.len() >= MEMO_SIZE {
            memo.remove(0);
        }
        memo.push((key, set));
    }
}

// ---------------------------------------------------------- scene

impl Scene {
    /// Add Item > Particles > Push Apart: a new Push Apart at the end of the
    /// item list with no input yet (picked in Properties). The selection is
    /// left alone. Returns its id.
    pub fn add_push_apart(&mut self) -> Result<u64> {
        if self.next_id >= u64::MAX - 1 || self.items.len() >= crate::MAX_SCENE_ITEMS {
            return Err("Scene item/identity budget exhausted".into());
        }
        let name = self.free_name(PUSH_APART_NAME);
        let id = self.next_id;
        self.next_id += 1;
        let mut item = super::generator::blank_item(id, name);
        item.push_apart = Some(Box::default());
        self.items.push(crate::Item::from(item));
        Ok(id)
    }
}

impl crate::Editor {
    /// A Push Apart's settings (Properties), one undo step.
    pub(crate) fn set_push_apart(&mut self, item: u64, settings: PushApart) -> Result<()> {
        self.require_idle()?;
        settings.validate()?;
        if settings.input != 0 && !can_feed(&self.scene, item, settings.input) {
            return Err(
                "Push Apart's input is a generator, a mesh or another Push Apart, not itself"
                    .into(),
            );
        }
        let before = self.scene.clone();
        let mut scene = self.scene.clone();
        let target = scene
            .item_mut(item)
            .filter(|i| i.push_apart.is_some())
            .ok_or("That item isn't a Push Apart")?;
        if target.push_apart.as_deref() == Some(&settings) {
            return Ok(());
        }
        target.push_apart = Some(Box::new(settings));
        self.commit_replicator_edit(scene, before, "Push Apart Settings")
    }
}
