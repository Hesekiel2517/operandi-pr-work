//! Close Holes (BOOL-19's second button): turns the inputs a Boolean would
//! refuse into closed solids, on the copies it cuts with. In order:
//!
//! 1. points on open edges join the points in the same place;
//! 2. a polygon on the same points as an earlier one goes;
//! 3. polygons facing against their neighbours turn round;
//! 4. what is still open gets a patch;
//! 5. a piece that is inside out turns round.
//!
//! Nothing else moves. What this doesn't make sound stays refused.
use crate::boolean::{Gathered, Input, bbox, plural};
use crate::boolean_pieces;
use crate::geometry::mesh_carry::{NO_NEW_POINTS, OutFace, rebuilt_blending};
use crate::slicing::boolean_retry::{engine_triangles, simple_loops};
use crate::topology::edge_key;
use crate::{Mesh, Result};
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Points nearer than this share of the mesh's size are in the same place.
/// Files with single precision numbers put them about that far apart.
const SAME_PLACE: f64 = 1e-6;
/// A hole whose edge leaves its plane by less than this share of its size
/// gets one flat polygon.
const FLAT: f64 = 1e-6;
/// The work for a hole that isn't flat grows with the cube of its edges.
/// Longer ones are split as seen from their front.
const SMALL_HOLE: usize = 600;

/// How much was repaired, for the status line.
#[derive(Default)]
struct Done {
    joined: usize,
    doubled: usize,
    turned: usize,
    holes: usize,
}

impl Done {
    fn told(&self) -> String {
        let mut parts = Vec::new();
        let mut add = |n: usize, verb: &str, one: &str, many: &str| {
            if n > 0 {
                parts.push(format!("{verb} {}", plural(n, one, many)));
            }
        };
        add(self.holes, "closed", "hole", "holes");
        add(self.joined, "joined", "point", "points");
        add(
            self.doubled,
            "left out",
            "doubled polygon",
            "doubled polygons",
        );
        add(self.turned, "turned", "polygon", "polygons");
        parts.join(", ")
    }
}

/// A polygon of the repaired mesh: the source polygon it is or takes its
/// tags from, and its points, each with its source corner. A patch's
/// corners have none.
struct Outline {
    template: usize,
    corners: Vec<(u32, Option<usize>)>,
    turned: bool,
}

/// `g` with its inputs repaired, and what was done. `None` when there was
/// nothing to do or it can't work.
pub(crate) fn repaired(g: &Gathered, what: &str) -> Result<Option<(Gathered, String)>> {
    let mut done = Done::default();
    let mut root: Vec<u32> = (0..g.combined.vertices.len() as u32).collect();
    let mut inputs = Vec::new();
    for input in std::iter::once(&g.target).chain(&g.drivers) {
        let Some(outlines) = repair(&g.combined, input, &mut root, &mut done) else {
            return Ok(None);
        };
        inputs.push(outlines);
    }
    let mut g = rebuilt(g, inputs, &root, what)?;
    let inside_out = turn_inside_out(&g);
    let Some(inside_out) = inside_out else {
        return Ok(None);
    };
    if !inside_out.is_empty() {
        done.turned += inside_out.len();
        let same: Vec<u32> = (0..g.combined.vertices.len() as u32).collect();
        let outlines = |input: &Input| {
            let of = |&f: &usize| {
                let mut o = Outline::of(&g.combined, f, &same);
                o.turned = inside_out.contains(&f);
                o
            };
            input.faces.iter().map(of).collect()
        };
        let inputs = std::iter::once(&g.target)
            .chain(&g.drivers)
            .map(outlines)
            .collect();
        g = rebuilt(&g, inputs, &same, what)?;
    }
    let told = done.told();
    Ok((!told.is_empty()).then_some((g, told)))
}

/// The polygons of the pieces that are inside out. `None` when a piece has
/// nothing inside, such as a flat sheet: cutting would lose it.
fn turn_inside_out(g: &Gathered) -> Option<HashSet<usize>> {
    let mut found = HashSet::new();
    for input in std::iter::once(&g.target).chain(&g.drivers) {
        let (inside_out, flat) = boolean_pieces::unsound(g, input);
        let mut flat = flat.iter().flatten();
        if flat.any(|&f| g.combined.normal(f) != DVec3::ZERO) {
            return None;
        }
        found.extend(inside_out.into_iter().flatten());
    }
    Some(found)
}

impl Outline {
    /// Polygon `f`, with its points joined as `root` says.
    fn of(mesh: &Mesh, f: usize, root: &[u32]) -> Self {
        let mut corners: Vec<(u32, Option<usize>)> = Vec::new();
        for (c, &v) in mesh.faces[f].vertices.iter().enumerate() {
            let v = root[v as usize];
            if corners.last().is_none_or(|l| l.0 != v) {
                corners.push((v, Some(c)));
            }
        }
        while corners.len() > 1 && corners[0].0 == corners[corners.len() - 1].0 {
            corners.pop();
        }
        Self {
            template: f,
            corners,
            turned: false,
        }
    }

    /// Its edges, the way it goes round now.
    fn edges(&self) -> impl Iterator<Item = (u32, u32)> {
        let n = self.corners.len();
        (0..n).map(move |i| {
            let (a, b) = (self.corners[i].0, self.corners[(i + 1) % n].0);
            if self.turned { (b, a) } else { (a, b) }
        })
    }

    fn out_face(self) -> OutFace {
        let mut corners = self.corners;
        if self.turned {
            // As Flip: the first corner stays first.
            corners[1..].reverse();
        }
        let donor = |c: &(u32, Option<usize>)| c.1.map(|c| (self.template, c));
        OutFace {
            template: self.template,
            donors: corners.iter().map(donor).collect(),
            vertices: corners.into_iter().map(|c| c.0).collect(),
            blends: Vec::new(),
        }
    }
}

/// `input`'s polygons repaired, all but step 5. `root` says which point each
/// point joined.
fn repair(mesh: &Mesh, input: &Input, root: &mut [u32], done: &mut Done) -> Option<Vec<Outline>> {
    if input.faces.iter().any(|&f| mesh.is_polyline(f)) {
        return None;
    }
    // Zero-area polygons take no part (BOOL-20).
    let (faces, flat): (Vec<usize>, Vec<usize>) =
        (input.faces.iter()).partition(|&&f| mesh.normal(f) != DVec3::ZERO);
    done.joined += join_points(mesh, &faces, root);
    let mut seen = HashSet::new();
    let mut outlines: Vec<Outline> = Vec::with_capacity(faces.len());
    for f in faces {
        let outline = Outline::of(mesh, f, root);
        if outline.corners.len() < 3 {
            continue;
        }
        let mut points: Vec<u32> = outline.corners.iter().map(|c| c.0).collect();
        points.sort_unstable();
        if seen.insert(points) {
            outlines.push(outline);
        } else {
            done.doubled += 1;
        }
    }
    done.turned += face_alike(&mut outlines);
    let (patches, holes) = patches(mesh, &outlines)?;
    done.holes += holes;
    outlines.extend(patches);
    outlines.extend(flat.into_iter().map(|f| Outline::of(mesh, f, root)));
    Some(outlines)
}

/// Joins each point on an open edge to the first point in the same place.
/// Returns how many went.
fn join_points(mesh: &Mesh, faces: &[usize], root: &mut [u32]) -> usize {
    let mut uses: HashMap<(u32, u32), usize> = HashMap::new();
    let mut points = BTreeSet::new();
    for &f in faces {
        let v = &mesh.faces[f].vertices;
        points.extend(v);
        for i in 0..v.len() {
            *uses
                .entry(edge_key(v[i], v[(i + 1) % v.len()]))
                .or_default() += 1;
        }
    }
    let open: BTreeSet<u32> = (uses.iter())
        .filter(|(_, n)| **n == 1)
        .flat_map(|(&(a, b), _)| [a, b])
        .collect();
    if open.is_empty() {
        return 0;
    }
    let at = |v: u32| mesh.vertices[v as usize];
    let places: Vec<DVec3> = points.iter().map(|&v| at(v)).collect();
    let (lo, hi) = bbox(&places);
    let near = ((hi - lo).length() * SAME_PLACE).max(f64::MIN_POSITIVE);
    let cell = |p: DVec3| ((p - lo) / near).floor().to_array().map(|x| x as i64);
    let mut cells: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
    for &v in &points {
        cells.entry(cell(at(v))).or_default().push(v);
    }
    fn find(root: &[u32], mut v: u32) -> u32 {
        while root[v as usize] != v {
            v = root[v as usize];
        }
        v
    }
    for &v in &open {
        let [x, y, z] = cell(at(v));
        let round =
            (-1..=1).flat_map(|i| (-1..=1).flat_map(move |j| (-1..=1).map(move |k| [i, j, k])));
        for [i, j, k] in round {
            for &w in cells.get(&[x + i, y + j, z + k]).into_iter().flatten() {
                let apart = w != v && !uses.contains_key(&edge_key(v, w));
                if apart && at(v).distance(at(w)) <= near {
                    let (a, b) = (find(root, v), find(root, w));
                    root[a.max(b) as usize] = a.min(b);
                }
            }
        }
    }
    let mut joined = 0;
    for &v in &points {
        root[v as usize] = find(root, v);
        joined += usize::from(root[v as usize] != v);
    }
    joined
}

/// Turns polygons so that all that hang together face the same way: the way
/// most of them do. Returns how many turned.
fn face_alike(outlines: &mut [Outline]) -> usize {
    let mut sides: HashMap<(u32, u32), Vec<(usize, bool)>> = HashMap::new();
    for (i, o) in outlines.iter().enumerate() {
        for (a, b) in o.edges() {
            sides.entry(edge_key(a, b)).or_default().push((i, a < b));
        }
    }
    let mut seen = vec![false; outlines.len()];
    let mut count = 0;
    for start in 0..outlines.len() {
        if std::mem::replace(&mut seen[start], true) {
            continue;
        }
        let mut piece = vec![start];
        let mut next = 0;
        while let Some(&i) = piece.get(next) {
            next += 1;
            let edges: Vec<(u32, u32)> = outlines[i].edges().collect();
            for (a, b) in edges {
                // As found: neither has its turn in it yet.
                let [x, y] = sides[&edge_key(a, b)][..] else {
                    continue;
                };
                let other = if x.0 == i { y.0 } else { x.0 };
                if !std::mem::replace(&mut seen[other], true) {
                    outlines[other].turned = outlines[i].turned ^ (x.1 == y.1);
                    piece.push(other);
                }
            }
        }
        let turned = piece.iter().filter(|&&i| outlines[i].turned).count();
        let most = turned * 2 > piece.len();
        for &i in &piece {
            outlines[i].turned ^= most;
        }
        count += if most { piece.len() - turned } else { turned };
    }
    count
}

/// Polygons that close every hole, and how many holes there were. `None`
/// when the open edges don't go round.
fn patches(mesh: &Mesh, outlines: &[Outline]) -> Option<(Vec<Outline>, usize)> {
    let mut uses: HashMap<(u32, u32), usize> = HashMap::new();
    for (a, b) in outlines.iter().flat_map(Outline::edges) {
        *uses.entry(edge_key(a, b)).or_default() += 1;
    }
    // A patch runs along the open edges the other way.
    let mut ways: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    let mut beside: HashMap<(u32, u32), usize> = HashMap::new();
    for o in outlines {
        for (a, b) in o.edges().filter(|&(a, b)| uses[&edge_key(a, b)] == 1) {
            ways.entry(b).or_default().push(a);
            beside.insert((b, a), o.template);
        }
    }
    let mut out = Vec::new();
    let mut holes = 0;
    while let Some(first) = ways.first_entry() {
        if first.get().is_empty() {
            first.remove();
            continue;
        }
        let start = *first.key();
        let mut round = vec![start];
        loop {
            let here = round[round.len() - 1];
            let to = ways.get_mut(&here).and_then(Vec::pop)?;
            if to == start {
                break;
            }
            round.push(to);
        }
        for hole in simple_loops(round) {
            holes += 1;
            let template = beside.get(&(hole[0], hole[1]));
            let template = *template.or_else(|| beside.get(&(hole[1], hole[2])))?;
            let places: Vec<DVec3> = hole.iter().map(|&v| mesh.vertices[v as usize]).collect();
            let taken = |a: usize, b: usize| uses.contains_key(&edge_key(hole[a], hole[b]));
            for patch in cover(&places, taken)? {
                out.push(Outline {
                    template,
                    corners: patch.into_iter().map(|i| (hole[i], None)).collect(),
                    turned: false,
                });
            }
        }
    }
    Some((out, holes))
}

/// The polygons that cover a hole with the corners `points`: one when it is
/// flat, else triangles. `taken` says which two corners have an edge already.
fn cover(points: &[DVec3], taken: impl Fn(usize, usize) -> bool) -> Option<Vec<Vec<usize>>> {
    let n = points.len();
    if n == 3 {
        return Some(vec![vec![0, 1, 2]]);
    }
    let (lo, hi) = bbox(points);
    let size = (hi - lo).length();
    let from = points[0];
    let area: DVec3 = (1..n - 1)
        .map(|i| (points[i] - from).cross(points[i + 1] - from))
        .sum();
    if let Some(normal) = area.try_normalize() {
        let off = |p: &DVec3| (*p - from).dot(normal).abs() <= size * FLAT;
        let whole = crate::polygon_triple::triangulate_polygon(points, |_, _| false).is_ok();
        if whole && points.iter().all(off) {
            return Some(vec![(0..n).collect()]);
        }
    }
    let triangles = if n <= SMALL_HOLE {
        least_area(points, taken)
    } else {
        engine_triangles(points)
    };
    Some(triangles?.into_iter().map(|t| t.to_vec()).collect())
}

/// The triangles over `points` with the least area together, none of them
/// flat and none on an edge that is `taken`.
fn least_area(points: &[DVec3], taken: impl Fn(usize, usize) -> bool) -> Option<Vec<[usize; 3]>> {
    let n = points.len();
    let mut best = vec![vec![(0., 0usize); n]; n];
    for span in 2..n {
        for i in 0..n - span {
            let j = i + span;
            let side = span == n - 1;
            let mut least = (f64::INFINITY, 0);
            if side || !taken(i, j) {
                for k in i + 1..j {
                    let (a, b, c) = (points[i], points[k], points[j]);
                    let area = (b - a).cross(c - a).length();
                    let sum = best[i][k].0 + best[k][j].0 + area;
                    if area > 0. && sum < least.0 {
                        least = (sum, k);
                    }
                }
            }
            best[i][j] = least;
        }
    }
    if !best[0][n - 1].0.is_finite() {
        return None;
    }
    let mut triangles = Vec::with_capacity(n - 2);
    let mut left = vec![(0, n - 1)];
    while let Some((i, j)) = left.pop() {
        if j - i > 1 {
            let k = best[i][j].1;
            triangles.push([i, k, j]);
            left.extend([(i, k), (k, j)]);
        }
    }
    Some(triangles)
}

/// `g` with each input made of its `outlines` (the target's first), and the
/// joined points gone.
fn rebuilt(g: &Gathered, inputs: Vec<Vec<Outline>>, root: &[u32], what: &str) -> Result<Gathered> {
    let source = joined_data(&g.combined, root);
    let mut faces: Vec<OutFace> = Vec::new();
    let mut turned = Vec::new();
    // A polygon that takes no part stays between its neighbours.
    let before = g.target.faces.first().copied().unwrap_or(usize::MAX);
    let (first, last) = g.aside.split_at(g.aside.partition_point(|&f| f < before));
    let copy = |&f: &usize| OutFace::copy(&g.combined, f, g.combined.faces[f].vertices.clone());
    faces.extend(first.iter().map(copy));
    let mut aside: Vec<usize> = (0..faces.len()).collect();
    let mut ranges = Vec::new();
    for outlines in inputs {
        let start = faces.len();
        for o in outlines {
            if o.turned {
                turned.push(faces.len());
            }
            faces.push(o.out_face());
        }
        ranges.push((start..faces.len()).collect::<Vec<usize>>());
    }
    let start = faces.len();
    faces.extend(last.iter().map(copy));
    aside.extend(start..faces.len());
    let vertices = source.vertices.clone();
    let mut mesh = rebuilt_blending(&source, vertices, faces, NO_NEW_POINTS, what)?;
    turn_normals(&mut mesh, &turned);
    mesh.attributes.extrude_edge_uses.clear();
    mesh.attributes.extrude_edge_uses = crate::interchange::edge_exceptions(&mesh);
    let gone: BTreeSet<u32> = (0..root.len() as u32)
        .filter(|&v| root[v as usize] != v)
        .collect();
    let combined = crate::mesh_cleanup::remove_unreferenced(&mesh, Some(&gone))?.mesh;
    let mut ranges = ranges.into_iter();
    let mut input = |old: &Input| Input {
        // A refusal names the edges of the mesh as it was, not of this one.
        point_offset: 0,
        ..old.with_faces(ranges.next().unwrap_or_default())
    };
    Ok(Gathered {
        target: input(&g.target),
        drivers: g.drivers.iter().map(input).collect(),
        aside,
        combined,
        to_world: g.to_world,
    })
}

/// `mesh` with the data of points that join moved along: edges to the points
/// they join, and values that differ to the corners that had them.
fn joined_data(mesh: &Mesh, root: &[u32]) -> Mesh {
    let mut out = mesh.clone();
    if (0u32..).zip(root).all(|(v, &r)| v == r) {
        return out;
    }
    let a = &mut *out.attributes;
    for crease in &mut a.creases {
        let ends = edge_key(root[crease.a as usize], root[crease.b as usize]);
        (crease.a, crease.b) = ends;
    }
    let mut seen = HashSet::new();
    a.creases.retain(|c| c.a != c.b && seen.insert((c.a, c.b)));
    for set in a.edge_sets.values_mut() {
        *set = (set.iter())
            .map(|&(a, b)| edge_key(root[a as usize], root[b as usize]))
            .filter(|(a, b)| a != b)
            .collect();
    }
    for set in a.vertex_sets.values_mut() {
        set.extend(set.clone().iter().map(|&v| root[v as usize]));
    }
    keep_apart(mesh, root, &a.point_weights, &mut a.corner_weights);
    keep_apart(mesh, root, &a.point_colors, &mut a.corner_colors);
    out
}

fn keep_apart<T: Copy + PartialEq>(
    mesh: &Mesh,
    root: &[u32],
    points: &BTreeMap<String, BTreeMap<u32, T>>,
    corners: &mut BTreeMap<String, Vec<Vec<Option<T>>>>,
) {
    for (name, map) in points {
        let mut own = Vec::new();
        for (f, face) in mesh.faces.iter().enumerate() {
            for (c, v) in face.vertices.iter().enumerate() {
                let value = map.get(v).copied();
                if value.is_some() && value != map.get(&root[*v as usize]).copied() {
                    own.push((f, c, value));
                }
            }
        }
        if own.is_empty() {
            continue;
        }
        let rows = corners.entry(name.clone()).or_default();
        if rows.len() != mesh.faces.len() {
            *rows = (mesh.faces.iter())
                .map(|f| vec![None; f.vertices.len()])
                .collect();
        }
        for (f, c, value) in own {
            rows[f][c] = rows[f][c].or(value);
        }
    }
}

/// Vertex normals of polygons that turned round point the other way.
fn turn_normals(mesh: &mut Mesh, turned: &[usize]) {
    if turned.is_empty() {
        return;
    }
    for rows in mesh.attributes.corner_normals.values_mut() {
        for &f in turned {
            for n in rows[f].iter_mut() {
                if let Some(up) = n.get() {
                    *n = Some(-up).into();
                }
            }
        }
    }
}
