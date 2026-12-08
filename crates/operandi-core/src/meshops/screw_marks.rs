//! The Screw op's raised head markings (`meshop_screw.rs`), e.g. "A2-70"
//! and a maker's mark.
//!
//! Ported from Leonard's own Modo kit (Quadratkollektiv) "qk screws"
//! (`screw_marks.py`), contributed by its author (GitHub #185). Its own
//! stroke font (0-9, A-Z, - . / and space) on a 4 × 6 grid, no font
//! files. Each stroke becomes a small closed band on the head's top that
//! follows its curve. Text 1 sits on top (letter tops outwards), text 2
//! opposite (readable from the other side).
use crate::screw_heads::top_height;
use std::f64::consts::PI;

type P2 = (f64, f64);

/// The strokes of a character on the 4 × 6 grid.
fn glyph(c: char) -> Option<&'static [&'static [P2]]> {
    const O: &[P2] = &[
        (1., 0.),
        (3., 0.),
        (4., 1.),
        (4., 5.),
        (3., 6.),
        (1., 6.),
        (0., 5.),
        (0., 1.),
        (1., 0.),
    ];
    Some(match c {
        '0' | 'O' => &[O],
        '1' => &[&[(1., 5.), (2., 6.), (2., 0.)], &[(1., 0.), (3., 0.)]],
        '2' => &[&[
            (0., 5.),
            (1., 6.),
            (3., 6.),
            (4., 5.),
            (4., 4.),
            (0., 0.),
            (4., 0.),
        ]],
        '3' => &[
            &[
                (0., 5.),
                (1., 6.),
                (3., 6.),
                (4., 5.),
                (4., 4.),
                (3., 3.),
                (1.5, 3.),
            ],
            &[(3., 3.), (4., 2.), (4., 1.), (3., 0.), (1., 0.), (0., 1.)],
        ],
        '4' => &[&[(3., 0.), (3., 6.), (0., 2.), (4., 2.)]],
        '5' => &[&[
            (4., 6.),
            (0., 6.),
            (0., 3.5),
            (3., 3.5),
            (4., 2.5),
            (4., 1.),
            (3., 0.),
            (1., 0.),
            (0., 1.),
        ]],
        '6' => &[&[
            (3.5, 6.),
            (1., 6.),
            (0., 5.),
            (0., 1.),
            (1., 0.),
            (3., 0.),
            (4., 1.),
            (4., 2.5),
            (3., 3.5),
            (0., 3.5),
        ]],
        '7' => &[&[(0., 6.), (4., 6.), (1.5, 0.)]],
        '8' => &[&[
            (1., 3.),
            (0., 4.),
            (0., 5.),
            (1., 6.),
            (3., 6.),
            (4., 5.),
            (4., 4.),
            (3., 3.),
            (1., 3.),
            (0., 2.),
            (0., 1.),
            (1., 0.),
            (3., 0.),
            (4., 1.),
            (4., 2.),
            (3., 3.),
        ]],
        '9' => &[&[
            (4., 2.5),
            (1., 2.5),
            (0., 3.5),
            (0., 5.),
            (1., 6.),
            (3., 6.),
            (4., 5.),
            (4., 1.),
            (3., 0.),
            (0.5, 0.),
        ]],
        'A' => &[
            &[(0., 0.), (0., 4.), (2., 6.), (4., 4.), (4., 0.)],
            &[(0., 3.), (4., 3.)],
        ],
        'B' => &[
            &[
                (0., 0.),
                (0., 6.),
                (3., 6.),
                (4., 5.),
                (4., 4.),
                (3., 3.),
                (0., 3.),
            ],
            &[(3., 3.), (4., 2.), (4., 1.), (3., 0.), (0., 0.)],
        ],
        'C' => &[&[
            (4., 5.),
            (3., 6.),
            (1., 6.),
            (0., 5.),
            (0., 1.),
            (1., 0.),
            (3., 0.),
            (4., 1.),
        ]],
        'D' => &[&[
            (0., 0.),
            (0., 6.),
            (3., 6.),
            (4., 5.),
            (4., 1.),
            (3., 0.),
            (0., 0.),
        ]],
        'E' => &[
            &[(4., 6.), (0., 6.), (0., 0.), (4., 0.)],
            &[(0., 3.), (3., 3.)],
        ],
        'F' => &[&[(4., 6.), (0., 6.), (0., 0.)], &[(0., 3.), (3., 3.)]],
        'G' => &[&[
            (4., 5.),
            (3., 6.),
            (1., 6.),
            (0., 5.),
            (0., 1.),
            (1., 0.),
            (3., 0.),
            (4., 1.),
            (4., 3.),
            (2., 3.),
        ]],
        'H' => &[
            &[(0., 0.), (0., 6.)],
            &[(4., 0.), (4., 6.)],
            &[(0., 3.), (4., 3.)],
        ],
        'I' => &[
            &[(2., 0.), (2., 6.)],
            &[(1., 0.), (3., 0.)],
            &[(1., 6.), (3., 6.)],
        ],
        'J' => &[&[(4., 6.), (4., 0.), (0., 0.), (0., 2.)]],
        'K' => &[&[(0., 0.), (0., 6.)], &[(4., 6.), (0., 3.), (4., 0.)]],
        'L' => &[&[(0., 6.), (0., 0.), (4., 0.)]],
        'M' => &[&[(0., 0.), (0., 6.), (2., 3.), (4., 6.), (4., 0.)]],
        'N' => &[&[(0., 0.), (0., 6.), (4., 0.), (4., 6.)]],
        'P' => &[&[(0., 0.), (0., 6.), (4., 6.), (4., 3.), (0., 3.)]],
        'Q' => &[O, &[(2.5, 1.5), (4., 0.)]],
        'R' => &[
            &[(0., 0.), (0., 6.), (4., 6.), (4., 3.), (0., 3.)],
            &[(1.5, 3.), (4., 0.)],
        ],
        'S' => &[&[
            (4., 5.),
            (3., 6.),
            (1., 6.),
            (0., 5.),
            (0., 4.),
            (1., 3.),
            (3., 3.),
            (4., 2.),
            (4., 1.),
            (3., 0.),
            (1., 0.),
            (0., 1.),
        ]],
        'T' => &[&[(0., 6.), (4., 6.)], &[(2., 6.), (2., 0.)]],
        'U' => &[&[(0., 6.), (0., 1.), (1., 0.), (3., 0.), (4., 1.), (4., 6.)]],
        'V' => &[&[(0., 6.), (2., 0.), (4., 6.)]],
        'W' => &[&[(0., 6.), (1., 0.), (2., 3.), (3., 0.), (4., 6.)]],
        'X' => &[&[(0., 0.), (4., 6.)], &[(0., 6.), (4., 0.)]],
        'Y' => &[&[(0., 6.), (2., 3.), (4., 6.)], &[(2., 3.), (2., 0.)]],
        'Z' => &[&[(0., 6.), (4., 6.), (0., 0.), (4., 0.)]],
        '-' => &[&[(0.5, 3.), (3.5, 3.)]],
        '.' => &[&[(1.5, 0.), (2.5, 0.)]],
        '/' => &[&[(0., 0.), (4., 6.)]],
        ' ' => &[],
        _ => return None,
    })
}

/// Character advance in grid units.
const ADVANCE: f64 = 5.6;
/// Stroke width in grid units.
const STROKE: f64 = 0.85;

/// Whether `c` (upper case) has a glyph.
pub fn supported_char(c: char) -> bool {
    glyph(c).is_some()
}

/// The text's strokes in grid units, starting at x = 0, and its width.
fn layout(text: &str) -> (Vec<Vec<P2>>, f64) {
    let mut strokes = Vec::new();
    let mut x = 0.;
    for c in text.to_uppercase().chars() {
        for pl in glyph(c).unwrap_or(&[]) {
            strokes.push(pl.iter().map(|&(px, py)| (x + px, py)).collect());
        }
        x += ADVANCE;
    }
    (strokes, (x - (ADVANCE - 4.)).max(0.))
}

/// Points and polygons of up to two texts on a head. `top`, `band` and
/// `slot_half` come from the head builder.
pub fn build_marks(
    texts: [&str; 2],
    top: &[P2],
    band: P2,
    slot_half: Option<f64>,
    d: f64,
) -> (Vec<[f64; 3]>, Vec<Vec<u32>>) {
    let emboss = 0.022;
    let depth_in = 0.012;
    let (r_in, r_out) = band;
    let mut pts = Vec::new();
    let mut polys = Vec::new();
    let emb = emboss * d;
    let pen = depth_in * d;
    for (side, text) in texts.iter().enumerate() {
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        let (strokes, width) = layout(text);
        if width <= 0. {
            continue;
        }
        let mut h = 0.62 * (r_out - r_in);
        let mut unit = h / 6.;
        let r_mid = 0.5 * (r_in + r_out);
        // The angle available: at most 150°, leaving the slot (along x)
        // free.
        let mut span_max = 150f64.to_radians();
        if let Some(sh) = slot_half.filter(|s| *s != 0.) {
            let s = (1.3 * sh / r_in.max(1e-9)).min(1.);
            span_max = span_max.min(PI - 2. * s.asin() - 0.1);
        }
        let mut span = width * unit / r_mid;
        if span > span_max {
            unit *= span_max / span;
            h = 6. * unit;
            span = span_max;
        }
        let sw = STROKE * unit;
        let place = |u: f64, v: f64| -> P2 {
            // u along the text (grid x × unit), v up (grid y × unit).
            if side == 0 {
                // On top: letter tops outwards, reading clockwise.
                (r_mid - 0.5 * h + v, 0.5 * PI + 0.5 * span - u / r_mid)
            } else {
                // Opposite: letter tops inwards, reading anticlockwise.
                (r_mid + 0.5 * h - v, 1.5 * PI - 0.5 * span + u / r_mid)
            }
        };
        for pl in &strokes {
            strip(pl, unit, sw, &place, top, emb, pen, &mut pts, &mut polys);
        }
    }
    (pts, polys)
}

/// One stroke as a continuous closed band with mitred corners.
#[allow(clippy::too_many_arguments, clippy::needless_range_loop)]
fn strip(
    pl: &[P2],
    unit: f64,
    sw: f64,
    place: &dyn Fn(f64, f64) -> P2,
    top: &[P2],
    emb: f64,
    pen: f64,
    pts: &mut Vec<[f64; 3]>,
    polys: &mut Vec<Vec<u32>>,
) {
    let mut p: Vec<P2> = pl.iter().map(|&(x, y)| (x * unit, y * unit)).collect();
    let closed = p.len() > 2
        && (p[0].0 - p[p.len() - 1].0).abs() < 1e-12
        && (p[0].1 - p[p.len() - 1].1).abs() < 1e-12;
    if closed {
        p.pop();
    }
    // Subdivide finely so the band follows the head's curve.
    let mut q: Vec<P2> = Vec::new();
    let n_seg = if closed { p.len() } else { p.len() - 1 };
    for i in 0..n_seg {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        let l = (b.0 - a.0).hypot(b.1 - a.1);
        let n = ((l / (1.5 * unit)).ceil() as usize).max(1);
        for k in 0..n {
            let t = k as f64 / n as f64;
            q.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
        }
    }
    if !closed {
        q.push(p[p.len() - 1]);
    }
    let m = q.len();
    if m < 2 {
        return;
    }
    let half = 0.5 * sw;
    let seg_dir = |i: usize| {
        let (a, b) = (q[i], q[(i + 1) % m]);
        let l = (b.0 - a.0).hypot(b.1 - a.1);
        let l = if l == 0. { 1e-12 } else { l };
        ((b.0 - a.0) / l, (b.1 - a.1) / l)
    };
    let mut left = Vec::with_capacity(m);
    let mut right = Vec::with_capacity(m);
    for i in 0..m {
        let (d0, d1) = if closed {
            (seg_dir((i + m - 1) % m), seg_dir(i))
        } else {
            (
                if i > 0 { seg_dir(i - 1) } else { seg_dir(0) },
                seg_dir(i.min(m - 2)),
            )
        };
        let n0 = (-d0.1, d0.0);
        let n1 = (-d1.1, d1.0);
        let (mut nx, mut ny) = (n0.0 + n1.0, n0.1 + n1.1);
        let mut ln = nx.hypot(ny);
        if ln < 1e-9 {
            (nx, ny, ln) = (n1.0, n1.1, 1.);
        }
        (nx, ny) = (nx / ln, ny / ln);
        let sc = 1. / (nx * n1.0 + ny * n1.1).max(0.4);
        let (mut px, mut py) = q[i];
        if !closed && i == 0 {
            (px, py) = (px - d1.0 * half, py - d1.1 * half);
        }
        if !closed && i == m - 1 {
            (px, py) = (px + d0.0 * half, py + d0.1 * half);
        }
        left.push((px + nx * half * sc, py + ny * half * sc));
        right.push((px - nx * half * sc, py - ny * half * sc));
    }
    let mut vert = |p2: P2, up: bool| {
        let (r, th) = place(p2.0, p2.1);
        let ys = top_height(top, r).unwrap_or(top[top.len() - 1].1);
        pts.push([
            r * th.cos(),
            if up { ys + emb } else { ys - pen },
            -r * th.sin(),
        ]);
        pts.len() as u32 - 1
    };
    let lt: Vec<u32> = left.iter().map(|&p| vert(p, true)).collect();
    let rt: Vec<u32> = right.iter().map(|&p| vert(p, true)).collect();
    let lb: Vec<u32> = left.iter().map(|&p| vert(p, false)).collect();
    let rb: Vec<u32> = right.iter().map(|&p| vert(p, false)).collect();
    let mut faces: Vec<Vec<u32>> = Vec::new();
    let segs = if closed { m } else { m - 1 };
    for i in 0..segs {
        let j = (i + 1) % m;
        faces.push(vec![lt[i], lt[j], rt[j], rt[i]]); // top
        faces.push(vec![lb[i], rb[i], rb[j], lb[j]]); // bottom
        faces.push(vec![lb[i], lb[j], lt[j], lt[i]]); // left side
        faces.push(vec![rb[j], rb[i], rt[i], rt[j]]); // right side
    }
    if !closed {
        faces.push(vec![lb[0], lt[0], rt[0], rb[0]]); // ends
        faces.push(vec![lb[m - 1], rb[m - 1], rt[m - 1], lt[m - 1]]);
    }
    let mut vol = 0.;
    for f in &faces {
        let a0 = pts[f[0] as usize];
        for k in 1..f.len() - 1 {
            let (a1, a2) = (pts[f[k] as usize], pts[f[k + 1] as usize]);
            vol += a0[0] * (a1[1] * a2[2] - a1[2] * a2[1])
                - a0[1] * (a1[0] * a2[2] - a1[2] * a2[0])
                + a0[2] * (a1[0] * a2[1] - a1[1] * a2[0]);
        }
    }
    if vol < 0. {
        faces.iter_mut().for_each(|f| f.reverse());
    }
    polys.extend(faces);
}
