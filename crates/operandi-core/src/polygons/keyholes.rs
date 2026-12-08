//! No keyhole polygons (Jason 2026-11-29). A keyhole is one polygon whose
//! point list fakes holes with doubled "bridge" edges, so its bridge points
//! repeat. Some files (LXO, OBJ and others) bring them in; Operandi splits
//! each into ordinary polygons on import:
//!
//! 1. The doubled edges are dropped, leaving the outer loop and its holes.
//! 2. Each hole is cut out of the piece it sits in by two straight bridges
//!    between existing corners (nearest visible corner first, the second
//!    as far round the hole as possible), as Path Slice (PS-13) and Merge
//!    split their holes: a polygon with one hole becomes two ordinary
//!    polygons, and each further hole adds one.
//!
//! When no such bridges exist the polygon becomes triangles (its own points
//! only); when it can't be read as an outline with holes it is left out.
//! No point is added or moved. Corner data (UVs, weights, colours, normals)
//! comes from the keyhole's own corners.
use crate::edge_commands::{OutFace, rebuild};
use crate::{Face, Mesh, Result};
use glam::{DVec2, DVec3};
use std::collections::{BTreeMap, BTreeSet};

/// What [`split_keyholes`] did, in polygons of the source mesh.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyholeSplit {
    /// Keyholes split into a few ordinary polygons.
    pub split: usize,
    /// Keyholes that became triangles (the pieces couldn't be joined).
    pub triangulated: usize,
    /// Keyholes left out (not readable as an outline with holes).
    pub dropped: usize,
}

impl KeyholeSplit {
    pub fn any(&self) -> bool {
        self.split + self.triangulated + self.dropped > 0
    }
    /// One import note, e.g. "2 polygon(s) with holes split into ordinary
    /// polygons".
    pub fn note(&self, name: &str) -> Option<String> {
        let mut parts = Vec::new();
        if self.split > 0 {
            parts.push(format!("{} split into ordinary polygons", self.split));
        }
        if self.triangulated > 0 {
            parts.push(format!("{} split into triangles", self.triangulated));
        }
        if self.dropped > 0 {
            parts.push(format!("{} left out (unreadable outline)", self.dropped));
        }
        (!parts.is_empty()).then(|| {
            format!(
                "{name}: polygon(s) with holes (keyholes): {}",
                parts.join(", ")
            )
        })
    }
}

/// Polygons with at most this many corners are checked for a repeated
/// point pair by pair, without building a set: nearly every polygon of
/// an imported scan is a triangle or quad, and a set per polygon was a
/// fifth of importing one.
const PAIRWISE_MOST: usize = 16;
/// From this many polygons on, the keyhole scan runs on every core.
const PARALLEL_SCAN: usize = 1 << 15;

/// Does this polygon repeat a point (a keyhole, or a broken polygon)?
pub fn repeats_a_point(face: &Face) -> bool {
    repeats(&face.vertices)
}

/// Does this list hold some value twice?
pub(crate) fn repeats(values: &[u32]) -> bool {
    if values.len() <= PAIRWISE_MOST {
        values
            .iter()
            .enumerate()
            .any(|(i, v)| values[i + 1..].contains(v))
    } else {
        values.iter().collect::<BTreeSet<_>>().len() != values.len()
    }
}

/// The polygons `split_keyholes` would split: non-line polygons that
/// repeat a point, in order.
fn keyholes(mesh: &Mesh) -> Vec<usize> {
    let keyhole = |&f: &usize| !mesh.is_polyline(f) && repeats_a_point(&mesh.faces[f]);
    if mesh.faces.len() >= PARALLEL_SCAN {
        use rayon::prelude::*;
        (0..mesh.faces.len())
            .into_par_iter()
            .filter(keyhole)
            .collect()
    } else {
        (0..mesh.faces.len()).filter(keyhole).collect()
    }
}

/// Does the mesh hold a polygon `split_keyholes` would split?
pub fn has_keyholes(mesh: &Mesh) -> bool {
    let keyhole = |f: usize| !mesh.is_polyline(f) && repeats_a_point(&mesh.faces[f]);
    if mesh.faces.len() >= PARALLEL_SCAN {
        use rayon::prelude::*;
        (0..mesh.faces.len()).into_par_iter().any(keyhole)
    } else {
        (0..mesh.faces.len()).any(keyhole)
    }
}

/// Split every non-line polygon that repeats a point into ordinary polygons.
/// Polygons keep their order; each keyhole's pieces take its place. Returns
/// the mesh unchanged (and an empty report) when there is none.
pub fn split_keyholes(mesh: &Mesh) -> Result<(Mesh, KeyholeSplit)> {
    let mut report = KeyholeSplit::default();
    let targets = keyholes(mesh);
    if targets.is_empty() {
        return Ok((mesh.clone(), report));
    }
    let mut pieces: BTreeMap<usize, Vec<Vec<usize>>> = BTreeMap::new();
    for &f in &targets {
        match split_one(mesh, f) {
            Some((polygons, joined)) => {
                if joined {
                    report.split += 1;
                } else {
                    report.triangulated += 1;
                }
                pieces.insert(f, polygons);
            }
            None => {
                report.dropped += 1;
                pieces.insert(f, Vec::new());
            }
        }
    }
    let mut faces = Vec::with_capacity(mesh.faces.len() + targets.len());
    for (f, face) in mesh.faces.iter().enumerate() {
        let corners: Vec<Vec<usize>> = match pieces.get(&f) {
            Some(p) => p.clone(),
            None => vec![(0..face.vertices.len()).collect()],
        };
        for c in corners {
            faces.push(OutFace {
                template: f,
                vertices: c.iter().map(|&c| face.vertices[c]).collect(),
                donors: c.iter().map(|&c| Some((f, c))).collect(),
                blends: vec![None; c.len()],
            });
        }
    }
    // Rebuild drops the degenerate mark of every polygon with area, so
    // the pieces are ordinary polygons.
    let out = rebuild(mesh, mesh.vertices.clone(), faces, &[], "Keyhole split")?;
    Ok((out, report))
}

/// One keyhole's polygons as corner ordinals of `f`, and whether they were
/// joined into hole-free pieces (false: triangles). `None` when the polygon
/// isn't an outline with holes joined by doubled edges.
fn split_one(mesh: &Mesh, f: usize) -> Option<(Vec<Vec<usize>>, bool)> {
    let vs = &mesh.faces[f].vertices;
    // Corners, dropping any that repeat the next corner's point.
    let n = vs.len();
    let corners: Vec<usize> = (0..n).filter(|&c| vs[c] != vs[(c + 1) % n]).collect();
    if corners.len() < 3 {
        return None;
    }
    let m = corners.len();
    let point = |k: usize| vs[corners[k % m]];
    // Directed edges by corner; an edge whose reverse is also in the
    // polygon is a bridge.
    let mut edges: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
    for k in 0..m {
        edges.entry((point(k), point(k + 1))).or_default().push(k);
    }
    let mut next: BTreeMap<u32, (u32, usize)> = BTreeMap::new();
    for (k, &corner) in corners.iter().enumerate() {
        let (a, b) = (point(k), point(k + 1));
        if edges.contains_key(&(b, a)) {
            continue;
        }
        if edges[&(a, b)].len() > 1 || next.insert(a, (b, corner)).is_some() {
            return None;
        }
    }
    // Loops of corner ordinals.
    let mut on_loop: BTreeSet<u32> = BTreeSet::new();
    let mut loops: Vec<Vec<usize>> = Vec::new();
    for &first in next.keys() {
        if on_loop.contains(&first) {
            continue;
        }
        let mut cycle = Vec::new();
        let mut v = first;
        loop {
            if !on_loop.insert(v) {
                return None;
            }
            let &(to, c) = next.get(&v)?;
            cycle.push(c);
            v = to;
            if v == first {
                break;
            }
        }
        if cycle.len() < 3 {
            return None;
        }
        loops.push(cycle);
    }
    if loops.is_empty() {
        return None;
    }
    // Project onto the polygon's plane.
    let at = |c: usize| mesh.vertices[vs[c] as usize];
    let newell = |cycle: &[usize]| {
        (0..cycle.len()).fold(DVec3::ZERO, |s, i| {
            s + at(cycle[i]).cross(at(cycle[(i + 1) % cycle.len()]))
        })
    };
    let outer = (0..loops.len()).max_by(|&a, &b| {
        newell(&loops[a])
            .length()
            .total_cmp(&newell(&loops[b]).length())
    })?;
    loops.swap(0, outer);
    let normal = newell(&loops[0]).normalize_or_zero();
    if normal == DVec3::ZERO {
        return None;
    }
    let u = normal.any_orthonormal_vector();
    let w = normal.cross(u);
    let flat = |c: usize| DVec2::new(at(c).dot(u), at(c).dot(w));
    // The outer loop runs counter-clockwise in this plane; holes clockwise.
    let signed = |l: &[usize]| {
        (0..l.len())
            .map(|i| flat(l[i]).perp_dot(flat(l[(i + 1) % l.len()])))
            .sum::<f64>()
    };
    for l in &mut loops[1..] {
        if signed(l) > 0. {
            l.reverse();
        }
    }
    // Cut each hole out of the piece it sits in with two straight bridges,
    // one simple polygon and one hole at a time.
    let mut pieces: Vec<Vec<usize>> = vec![loops[0].clone()];
    let mut cut_all = true;
    for h in 1..loops.len() {
        let hole = &loops[h];
        let inside_piece = pieces.iter().position(|p| {
            contains(
                &p.iter().map(|&c| flat(c)).collect::<Vec<_>>(),
                flat(hole[0]),
            )
        });
        let later: Vec<Vec<DVec2>> = loops[h + 1..]
            .iter()
            .map(|l| l.iter().map(|&c| flat(c)).collect())
            .collect();
        match inside_piece.and_then(|i| Some((i, bridge(&pieces[i], hole, &later, &flat)?))) {
            Some((i, (a, b))) => {
                pieces.splice(i..=i, [a, b]);
            }
            None => {
                cut_all = false;
                break;
            }
        }
    }
    if cut_all {
        return Some((pieces, true));
    }
    // Fallback: triangles, when they cover the polygon exactly.
    let ring: Vec<usize> = loops.iter().flatten().copied().collect();
    let mut holes: Vec<u32> = Vec::new();
    let mut start = 0;
    for l in &loops[..loops.len() - 1] {
        start += l.len();
        holes.push(start as u32);
    }
    let mut triangles: Vec<u32> = Vec::new();
    earcut::Earcut::new().earcut(
        ring.iter().map(|&c| flat(c).to_array()),
        &holes,
        &mut triangles,
    );
    let area = |p: &[usize]| {
        (0..p.len())
            .map(|i| flat(p[i]).perp_dot(flat(p[(i + 1) % p.len()])))
            .sum::<f64>()
            / 2.
    };
    let want: f64 = loops.iter().map(|l| area(l)).sum();
    let mut tris: Vec<Vec<usize>> = Vec::new();
    for t in triangles.as_chunks::<3>().0 {
        let mut t: Vec<usize> = t.iter().map(|&i| ring[i as usize]).collect();
        let a = area(&t);
        if a.abs() <= 1e-14 * want.abs().max(1.) {
            continue;
        }
        if a < 0. {
            t.swap(1, 2);
        }
        tris.push(t);
    }
    let got: f64 = tris.iter().map(|t| area(t)).sum();
    ((got - want).abs() <= 1e-9 * want.abs().max(1.) && !tris.is_empty()).then_some((tris, false))
}

/// Is `p` strictly inside the simple polygon `poly` (even-odd)?
fn contains(poly: &[DVec2], p: DVec2) -> bool {
    let mut inside = false;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            inside = !inside;
        }
    }
    inside
}

/// Do the segments pq and rs cross or touch, other than at a shared end?
fn hits(p: DVec2, q: DVec2, r: DVec2, s: DVec2) -> bool {
    if p == r || p == s || q == r || q == s {
        return false;
    }
    let side = |a: DVec2, b: DVec2, c: DVec2| (b - a).perp_dot(c - a);
    let (d1, d2) = (side(r, s, p), side(r, s, q));
    let (d3, d4) = (side(p, q, r), side(p, q, s));
    let on = |a: DVec2, b: DVec2, c: DVec2| {
        c.x >= a.x.min(b.x) && c.x <= a.x.max(b.x) && c.y >= a.y.min(b.y) && c.y <= a.y.max(b.y)
    };
    ((d1 > 0.) != (d2 > 0.)
        && (d3 > 0.) != (d4 > 0.)
        && d1 != 0.
        && d2 != 0.
        && d3 != 0.
        && d4 != 0.)
        || (d1 == 0. && on(r, s, p))
        || (d2 == 0. && on(r, s, q))
        || (d3 == 0. && on(p, q, r))
        || (d4 == 0. && on(p, q, s))
}

/// Split simple polygon `piece` (counter-clockwise) around `hole`
/// (clockwise, inside it) into two simple polygons with two bridges: from a
/// hole corner to its nearest piece corner it can see, and from the hole
/// corner as far round as possible to another. `later` are holes still to
/// cut, which no bridge may cross.
fn bridge(
    piece: &[usize],
    hole: &[usize],
    later: &[Vec<DVec2>],
    flat: &dyn Fn(usize) -> DVec2,
) -> Option<(Vec<usize>, Vec<usize>)> {
    let pp: Vec<DVec2> = piece.iter().map(|&c| flat(c)).collect();
    let hp: Vec<DVec2> = hole.iter().map(|&c| flat(c)).collect();
    let edges = |poly: &[DVec2]| -> Vec<(DVec2, DVec2)> {
        (0..poly.len())
            .map(|i| (poly[i], poly[(i + 1) % poly.len()]))
            .collect()
    };
    let mut walls = edges(&pp);
    walls.extend(edges(&hp));
    for l in later {
        walls.extend(edges(l));
    }
    let open = |h: usize, o: usize, extra: Option<(DVec2, DVec2)>| {
        let (p, q) = (hp[h], pp[o]);
        let mid = (p + q) / 2.;
        p != q
            && contains(&pp, mid)
            && !contains(&hp, mid)
            && !later.iter().any(|l| contains(l, mid))
            && !walls.iter().any(|&(r, s)| hits(p, q, r, s))
            && extra.is_none_or(|(r, s)| !hits(p, q, r, s) && p != r && p != s && q != r && q != s)
    };
    let nearest = |h: usize, extra: Option<(DVec2, DVec2)>, not: Option<usize>| {
        let mut order: Vec<usize> = (0..pp.len()).filter(|&o| Some(o) != not).collect();
        order.sort_by(|&a, &b| hp[h].distance(pp[a]).total_cmp(&hp[h].distance(pp[b])));
        order.into_iter().find(|&o| open(h, o, extra))
    };
    let n = hole.len();
    let (h1, o1) = (0..n).find_map(|h| Some((h, nearest(h, None, None)?)))?;
    let mut round: Vec<usize> = (1..n).collect();
    round.sort_by_key(|&k| std::cmp::Reverse(k.min(n - k)));
    let (h2, o2) = round.into_iter().find_map(|k| {
        let h = (h1 + k) % n;
        Some((h, nearest(h, Some((hp[h1], pp[o1])), Some(o1))?))
    })?;
    let along = |l: &[usize], from: usize, to: usize| -> Vec<usize> {
        let mut out = vec![l[from]];
        let mut i = from;
        while i != to {
            i = (i + 1) % l.len();
            out.push(l[i]);
        }
        out
    };
    // Piece corners o1..o2 then hole corners h2..h1, and the other side.
    let mut a = along(piece, o1, o2);
    a.extend(along(hole, h2, h1));
    let mut b = along(piece, o2, o1);
    b.extend(along(hole, h1, h2));
    Some((a, b))
}
