//! Junctions and roles of cable paths (Cable Geometry).
//!
//! Ported from qkCableKit `libs/qkcable/geo/topology.py` (MIT, Copyright (c)
//! 2026 Leonard Billeke; notice in `docs/licenses/qkcablekit/LICENSE`).
//!
//! At every junction (path ends that coincide):
//! - one thick path ends and thinner ones start: a sheath end with wires
//!   (a mouth);
//! - two equally thick, optionally thinner ones: the same sheath split in
//!   two (by Cable Sim), welded back; the thinner ones are side branches;
//! - more than two equally thick: no build-up, one tube each, with a note.
//!
//! A path end lying on the inside of a thicker path is a side branch.
//! "Equally thick" is a median radius (without junction points) less than
//! 5% apart. Roles depend only on radii and point identity, the order only
//! on input indices and the slot order.
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet};

const EQUAL: f64 = 0.05;

/// The median radius, leaving out the end points when there are more.
pub fn median_radius(r: &[f64]) -> f64 {
    let inner = if r.len() > 2 { &r[1..r.len() - 1] } else { r };
    if inner.is_empty() {
        return 0.;
    }
    let mut v = inner.to_vec();
    v.sort_by(f64::total_cmp);
    let m = v.len();
    if m % 2 == 1 {
        v[m / 2]
    } else {
        0.5 * (v[m / 2 - 1] + v[m / 2])
    }
}

fn tol(a: f64, b: f64) -> f64 {
    (0.25 * a.min(b)).max(1e-6)
}

/// What a tube is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// A single cable.
    Plain,
    /// A sheath with wires coming out of a mouth.
    Jacket,
    /// A wire starting inside a sheath.
    Core,
    /// A side branch starting hidden inside a thicker path.
    Branch,
}

/// How a tube ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Cap,
    /// A hollow sheath end that wires come out of.
    Mouth,
    /// A wire end inside a sheath.
    Insert,
}

/// One path of the input as the planner sees it.
#[derive(Clone, Debug, Default)]
pub struct PathIn {
    pub points: Vec<DVec3>,
    pub radius: Vec<f64>,
    pub normals: Option<Vec<DVec3>>,
}

/// One tube, as it will be built.
#[derive(Clone, Debug)]
pub struct Plan {
    /// Input indices along the tube.
    pub sources: Vec<usize>,
    pub points: Vec<DVec3>,
    pub radius: Vec<f64>,
    pub normals: Option<Vec<DVec3>>,
    pub role: Role,
    pub ends: [End; 2],
    /// Per end: the sheath plan and its end this wire starts in.
    pub insert: [Option<(usize, usize)>; 2],
    /// Per mouth: the wires' plans in slot order.
    pub cores: [Vec<usize>; 2],
    /// Junction position per end.
    pub node: [DVec3; 2],
    /// Start angle of the slots per mouth, degrees.
    pub slot_start: [f64; 2],
    /// The end is hidden inside a thicker path.
    pub hidden: [bool; 2],
    /// Packing slot (rho, theta) per wire plan, per mouth (filled by build).
    pub slot_geo: [BTreeMap<usize, (f64, f64)>; 2],
}

impl Plan {
    /// The tube's own path index: its first input path.
    pub fn index(&self) -> usize {
        self.sources[0]
    }

    fn reverse(&mut self) {
        self.points.reverse();
        self.radius.reverse();
        if let Some(n) = &mut self.normals {
            n.reverse();
        }
        self.ends.swap(0, 1);
        self.insert.swap(0, 1);
        self.cores.swap(0, 1);
        self.node.swap(0, 1);
        self.slot_start.swap(0, 1);
        self.hidden.swap(0, 1);
        self.sources.reverse();
    }
}

/// `"3,1,2@15; 7,6"` → `[([3, 1, 2], Some(15)), ([7, 6], None)]`.
pub fn parse_slot_order(text: &str) -> Vec<(Vec<i64>, Option<f64>)> {
    let mut groups = Vec::new();
    for part in text.split(';') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (ids, angle) = match part.split_once('@') {
            Some((ids, a)) => (ids, a.trim().parse::<f64>().ok()),
            None => (part, None),
        };
        let ids: Vec<i64> = ids
            .split(',')
            .filter_map(|t| t.trim().parse::<i64>().ok())
            .collect();
        if !ids.is_empty() {
            groups.push((ids, angle));
        }
    }
    groups
}

/// The smallest distance from `p` to the polyline `pts`.
fn segment_distance(p: DVec3, pts: &[DVec3]) -> f64 {
    pts.windows(2)
        .map(|w| {
            let (a, ab) = (w[0], w[1] - w[0]);
            let u = ((p - a).dot(ab) / ab.dot(ab).max(1e-300)).clamp(0., 1.);
            (a + u * ab - p).length()
        })
        .fold(f64::INFINITY, f64::min)
}

#[derive(Clone, Debug)]
enum Spec {
    Mouth,
    Insert,
    Weld((usize, usize)),
    Hidden,
}

type EndId = (usize, usize);

/// Tube plans for `paths`, plus a report and notes. Returns (plans,
/// report, notes).
pub fn plan(
    paths: &[PathIn],
    slot_order: &str,
    open_ends: bool,
    structure: bool,
) -> (Vec<Plan>, Vec<String>, Vec<String>) {
    let n = paths.len();
    let pts: Vec<&[DVec3]> = paths.iter().map(|p| p.points.as_slice()).collect();
    let med: Vec<f64> = paths.iter().map(|p| median_radius(&p.radius)).collect();
    let mut report = Vec::new();
    let mut notes = Vec::new();

    // Junctions: coinciding ends (union-find).
    let ends: Vec<EndId> = (0..n).flat_map(|k| [(k, 0), (k, 1)]).collect();
    let pos = |e: EndId| -> DVec3 {
        let q = pts[e.0];
        if e.1 == 0 { q[0] } else { q[q.len() - 1] }
    };
    let mut parent: BTreeMap<EndId, EndId> = ends.iter().map(|&e| (e, e)).collect();
    fn find(parent: &mut BTreeMap<EndId, EndId>, mut e: EndId) -> EndId {
        while parent[&e] != e {
            let up = parent[&parent[&e]];
            parent.insert(e, up);
            e = up;
        }
        e
    }
    if structure {
        for (i, &ei) in ends.iter().enumerate() {
            for &ej in &ends[i + 1..] {
                if ei.0 == ej.0 || pts[ei.0].len() < 2 || pts[ej.0].len() < 2 {
                    continue;
                }
                if (pos(ei) - pos(ej)).length() <= tol(med[ei.0], med[ej.0]) {
                    let (a, b) = (find(&mut parent, ei), find(&mut parent, ej));
                    parent.insert(a, b);
                }
            }
        }
    }
    let mut groups: BTreeMap<EndId, Vec<EndId>> = BTreeMap::new();
    for &e in &ends {
        let root = find(&mut parent, e);
        groups.entry(root).or_default().push(e);
    }
    let mut nodes: Vec<Vec<EndId>> = groups
        .into_values()
        .filter(|g| g.len() >= 2)
        .map(|mut g| {
            g.sort();
            g
        })
        .collect();
    nodes.sort();

    let mut spec: BTreeMap<EndId, Spec> = BTreeMap::new();
    let mut hidden_host: BTreeMap<EndId, usize> = BTreeMap::new();
    for node in &nodes {
        let ks: Vec<usize> = node.iter().map(|e| e.0).collect();
        if ks.iter().collect::<BTreeSet<_>>().len() < ks.len() {
            notes.push(format!(
                "Path {} loops back on itself: no cable build-up at this junction",
                ks[0]
            ));
            continue;
        }
        let rmax = ks.iter().map(|&k| med[k]).fold(f64::MIN, f64::max);
        let thick: Vec<EndId> = node
            .iter()
            .copied()
            .filter(|e| med[e.0] >= (1. - EQUAL) * rmax)
            .collect();
        let thin: Vec<EndId> = node
            .iter()
            .copied()
            .filter(|e| !thick.contains(e))
            .collect();
        let p = pos(node[0]) * 1e3;
        match thick.len() {
            1 => {
                spec.insert(thick[0], Spec::Mouth);
                for e in thin {
                    spec.insert(e, Spec::Insert);
                }
            }
            2 => {
                let (a, b) = (thick[0], thick[1]);
                spec.insert(a, Spec::Weld(b));
                spec.insert(b, Spec::Weld(a));
                for e in thin {
                    spec.insert(e, Spec::Hidden);
                    hidden_host.insert(e, a.0);
                }
            }
            count => notes.push(format!(
                "Junction at ({:.1}, {:.1}, {:.1}) mm: {count} equally thick paths, no cable \
                 build-up recognizable; every path becomes its own tube (for a sheath with \
                 wires set Wire Radius, or give the wires a smaller radius in the \
                 cable_radius map)",
                p.x, p.y, p.z
            )),
        }
    }

    // Side branches: an end on the inside of another path.
    if structure {
        for &e in &ends {
            let (k, _w) = e;
            if spec.contains_key(&e) || pts[k].len() < 2 || nodes.iter().any(|nd| nd.contains(&e)) {
                continue;
            }
            let p = pos(e);
            for host in 0..n {
                if host == k || pts[host].len() < 3 {
                    continue;
                }
                let t = tol(med[k], med[host]);
                let h = pts[host];
                if (p - h[0]).length().min((p - h[h.len() - 1]).length()) <= t {
                    continue;
                }
                if segment_distance(p, h) <= t {
                    if med[k] < (1. - EQUAL) * med[host] {
                        spec.insert(e, Spec::Hidden);
                        hidden_host.insert(e, host);
                    } else {
                        notes.push(format!(
                            "Path {k} ends on path {host} but is not thinner: no branch"
                        ));
                    }
                    break;
                }
            }
        }
    }

    // Welding: chains of paths whose ends are welds.
    let mut used = BTreeSet::new();
    let mut chains: Vec<Vec<(usize, usize)>> = Vec::new();
    let chain_from = |k: usize, w_in: usize, used: &mut BTreeSet<usize>| {
        let mut seq = Vec::new();
        let (mut cur, mut enter) = (k, w_in);
        loop {
            seq.push((cur, enter));
            used.insert(cur);
            match spec.get(&(cur, 1 - enter)) {
                Some(Spec::Weld(next)) if !used.contains(&next.0) => {
                    cur = next.0;
                    enter = next.1;
                }
                _ => break,
            }
        }
        seq
    };
    for k in 0..n {
        if used.contains(&k) {
            continue;
        }
        for w in 0..2 {
            if !matches!(spec.get(&(k, w)), Some(Spec::Weld(_))) {
                chains.push(chain_from(k, w, &mut used));
                break;
            }
        }
    }
    for k in 0..n {
        if !used.contains(&k) {
            notes.push(format!(
                "Path {k} belongs to a closed ring of equally thick paths: left open at one point"
            ));
            chains.push(chain_from(k, 0, &mut used));
        }
    }

    let mut out: Vec<Plan> = Vec::new();
    for seq in &chains {
        let mut p = Plan {
            sources: Vec::new(),
            points: Vec::new(),
            radius: Vec::new(),
            normals: Some(Vec::new()),
            role: Role::Plain,
            ends: [End::Cap; 2],
            insert: [None; 2],
            cores: [Vec::new(), Vec::new()],
            node: [DVec3::ZERO; 2],
            slot_start: [0.; 2],
            hidden: [false; 2],
            slot_geo: [BTreeMap::new(), BTreeMap::new()],
        };
        for (i, &(k, enter)) in seq.iter().enumerate() {
            let mut q = paths[k].points.clone();
            let mut r = paths[k].radius.clone();
            let mut nn = paths[k].normals.clone();
            if enter == 1 {
                q.reverse();
                r.reverse();
                if let Some(nn) = &mut nn {
                    nn.reverse();
                }
            }
            let skip = usize::from(i > 0);
            p.points.extend_from_slice(&q[skip.min(q.len())..]);
            p.radius.extend_from_slice(&r[skip.min(r.len())..]);
            match (&mut p.normals, nn) {
                (Some(all), Some(nn)) => all.extend_from_slice(&nn[skip.min(nn.len())..]),
                (normals, _) => *normals = None,
            }
            p.sources.push(k);
        }
        let first = (seq[0].0, seq[0].1);
        let last = (seq[seq.len() - 1].0, 1 - seq[seq.len() - 1].1);
        for (slot, e) in [(0, first), (1, last)] {
            p.node[slot] = pos(e);
            match spec.get(&e) {
                None | Some(Spec::Weld(_)) => p.ends[slot] = End::Cap,
                Some(Spec::Mouth) => p.ends[slot] = End::Mouth,
                Some(Spec::Insert) => p.ends[slot] = End::Insert,
                Some(Spec::Hidden) => {
                    p.ends[slot] = End::Cap;
                    p.hidden[slot] = true;
                    p.role = Role::Branch;
                }
            }
        }
        if seq.len() > 1 {
            let ids: Vec<String> = seq.iter().map(|(k, _)| k.to_string()).collect();
            report.push(format!("Paths {} welded into one tube", ids.join("+")));
        }
        out.push(p);
    }

    // Roles and direction: trunk to leaf.
    for p in &mut out {
        if p.ends.contains(&End::Mouth) {
            p.role = Role::Jacket;
        } else if p.ends.contains(&End::Insert) {
            p.role = Role::Core;
        }
    }
    for p in &mut out {
        if p.role == Role::Core && p.ends[0] != End::Insert {
            p.reverse(); // a wire starts at the sheath
        } else if p.role == Role::Jacket && p.ends[0] == End::Mouth && p.ends[1] == End::Cap {
            p.reverse(); // a sheath starts at its free end
        }
        if p.role == Role::Jacket && open_ends {
            for e in &mut p.ends {
                if *e == End::Cap {
                    *e = End::Mouth;
                }
            }
        }
    }
    out.sort_by_key(Plan::index);

    // Behind Cable Sim a wire's junction point carries the sheath radius: at
    // every end inside a thicker path the neighbouring point's radius
    // applies, or the wire would start with a funnel out of the sheath.
    for p in &mut out {
        let m = p.radius.len();
        if m < 2 {
            continue;
        }
        for slot in 0..2 {
            if p.ends[slot] == End::Insert || p.hidden[slot] {
                let (i, nb) = if slot == 0 { (0, 1) } else { (m - 1, m - 2) };
                p.radius[i] = p.radius[nb];
            }
        }
    }

    // Wires to mouths, in slot order.
    let orders = parse_slot_order(slot_order);
    for pi in 0..out.len() {
        for slot in 0..2 {
            if out[pi].ends[slot] != End::Mouth {
                continue;
            }
            let mut found = Vec::new();
            for (ci, c) in out.iter().enumerate() {
                for cs in 0..2 {
                    if c.ends[cs] == End::Insert
                        && (c.node[cs] - out[pi].node[slot]).length() <= 1e-9
                    {
                        found.push((ci, cs));
                    }
                }
            }
            if found.is_empty() {
                continue; // an open end without wires
            }
            let srcs: BTreeMap<usize, (usize, usize)> = found
                .iter()
                .map(|&(ci, cs)| (out[ci].index(), (ci, cs)))
                .collect();
            let mut ranked: Vec<usize> = srcs.keys().copied().collect();
            let mut angle = None;
            for (ids, a) in &orders {
                if ids
                    .iter()
                    .any(|&i| i >= 0 && srcs.contains_key(&(i as usize)))
                {
                    let named: Vec<usize> = ids
                        .iter()
                        .filter(|&&i| i >= 0 && srcs.contains_key(&(i as usize)))
                        .map(|&i| i as usize)
                        .collect();
                    let rest: Vec<usize> = srcs
                        .keys()
                        .copied()
                        .filter(|i| !ids.contains(&(*i as i64)))
                        .collect();
                    ranked = named.into_iter().chain(rest).collect();
                    angle = *a;
                    break;
                }
            }
            out[pi].cores[slot] = ranked.iter().map(|i| srcs[i].0).collect();
            out[pi].slot_start[slot] = angle.unwrap_or(0.);
            for i in &ranked {
                let (ci, cs) = srcs[i];
                out[ci].insert[cs] = Some((pi, slot));
            }
            let ids: Vec<String> = ranked.iter().map(ToString::to_string).collect();
            report.push(format!(
                "Path {}: sheath, mouth at the {} with {} wire(s), slot order {}",
                out[pi].index(),
                if slot == 0 { "start" } else { "end" },
                ranked.len(),
                ids.join(",")
            ));
        }
    }
    for p in &out {
        match p.role {
            Role::Branch => report.push(format!(
                "Path {}: side branch (starts hidden inside the sheath)",
                p.index()
            )),
            Role::Plain => report.push(format!("Path {}: single tube", p.index())),
            Role::Core => report.push(format!("Path {}: wire", p.index())),
            Role::Jacket => {}
        }
    }
    let _ = hidden_host;
    (out, report, notes)
}

/// Packing slots for wires of radii `radii` in a sheath of inner radius
/// `r_inner`: a ring at rho = r_inner − r_max, the angle shared in
/// proportion to the radius; from seven wires on the first sits in the
/// centre; a single wire is centred. Returns (rho, theta in radians) per
/// wire and whether they fit.
pub fn slots(radii: &[f64], r_inner: f64, start_deg: f64) -> (Vec<f64>, Vec<f64>, bool) {
    let k = radii.len();
    let mut rho = vec![0.; k];
    let mut theta = vec![0.; k];
    if k == 0 {
        return (rho, theta, true);
    }
    if k == 1 {
        return (rho, theta, radii[0] <= r_inner);
    }
    let ring: Vec<usize> = if k >= 7 {
        (1..k).collect()
    } else {
        (0..k).collect()
    };
    let rr: Vec<f64> = ring.iter().map(|&i| radii[i]).collect();
    let rr_max = rr.iter().copied().fold(f64::MIN, f64::max);
    let ring_rho = (r_inner - rr_max).max(0.);
    let total: f64 = rr.iter().sum();
    let mut ang = Vec::with_capacity(rr.len());
    let mut acc = start_deg.to_radians();
    for &r in &rr {
        let share = r / total * std::f64::consts::TAU;
        acc += share;
        ang.push(acc - 0.5 * share);
    }
    for (j, &i) in ring.iter().enumerate() {
        rho[i] = ring_rho;
        theta[i] = ang[j];
    }
    let mut fits = rr_max <= r_inner;
    let m = ring.len();
    for i in 0..m {
        let j = (i + 1) % m;
        let gap = if j != 0 {
            (ang[j] - ang[i]).abs()
        } else {
            std::f64::consts::TAU - (ang[i] - ang[0])
        };
        let gap = gap.min(std::f64::consts::TAU - gap);
        let chord = 2. * ring_rho * (0.5 * gap).sin();
        if chord < rr[i] + rr[j] - 1e-12 {
            fits = false;
        }
    }
    if k >= 7 && ring_rho < radii[0] + rr_max - 1e-12 {
        fits = false;
    }
    (rho, theta, fits)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(points: &[[f64; 3]], r: f64) -> PathIn {
        PathIn {
            points: points.iter().map(|p| DVec3::from_array(*p)).collect(),
            radius: vec![r; points.len()],
            normals: None,
        }
    }

    #[test]
    fn a_thick_end_with_thin_starts_is_a_mouth() {
        let paths = vec![
            path(&[[0., 0., 0.], [0., 0., 0.1], [0., 0., 0.2]], 0.004),
            path(&[[0., 0., 0.2], [0.01, 0., 0.25], [0.02, 0., 0.3]], 0.001),
            path(&[[0., 0., 0.2], [-0.01, 0., 0.25], [-0.02, 0., 0.3]], 0.001),
        ];
        let (plans, _report, notes) = plan(&paths, "", false, true);
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(plans[0].role, Role::Jacket);
        assert_eq!(plans[0].ends, [End::Cap, End::Mouth]);
        assert_eq!(plans[0].cores[1], vec![1, 2]);
        assert_eq!(plans[1].role, Role::Core);
        assert_eq!(plans[1].insert[0], Some((0, 1)));
    }

    #[test]
    fn slot_order_reorders_the_wires() {
        let paths = vec![
            path(&[[0., 0., 0.], [0., 0., 0.1], [0., 0., 0.2]], 0.004),
            path(&[[0., 0., 0.2], [0.01, 0., 0.25], [0.02, 0., 0.3]], 0.001),
            path(&[[0., 0., 0.2], [-0.01, 0., 0.25], [-0.02, 0., 0.3]], 0.001),
        ];
        let (plans, _, _) = plan(&paths, "2,1@40", false, true);
        assert_eq!(plans[0].cores[1], vec![2, 1]);
        assert_eq!(plans[0].slot_start[1], 40.);
    }

    #[test]
    fn two_equal_halves_weld() {
        let paths = vec![
            path(&[[0., 0., 0.], [0., 0., 0.1], [0., 0., 0.2]], 0.002),
            path(&[[0., 0., 0.4], [0., 0., 0.3], [0., 0., 0.2]], 0.002),
        ];
        let (plans, report, _) = plan(&paths, "", false, true);
        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0].points.len(), 5);
        assert!(report[0].contains("welded"));
    }

    #[test]
    fn slots_fit_three_wires() {
        let (rho, theta, fits) = slots(&[0.001; 3], 0.003, 0.);
        assert!(fits);
        assert!((rho[0] - 0.002).abs() < 1e-12);
        assert!(theta[1] > theta[0]);
        let (_, _, fits) = slots(&[0.002; 6], 0.003, 0.);
        assert!(!fits);
    }

    #[test]
    fn slot_order_text_parses() {
        let g = parse_slot_order("3,1,2@15; 7,6");
        assert_eq!(g, vec![(vec![3, 1, 2], Some(15.)), (vec![7, 6], None)]);
    }
}
