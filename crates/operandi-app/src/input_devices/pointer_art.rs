//! Drawing for Operandi's own pointers (`nav_pointer.rs`,
//! `mode_pointer.rs`): a few lines, rings and filled shapes become a small
//! white picture with a dark outline, so they read on any background.
/// Dark outline around each shape, in pixels.
const OUTLINE: f32 = 1.3;
/// Samples per pixel side, for smooth edges.
const SAMPLES: u16 = 4;
/// The outline's darkness: near black, slightly see-through.
const OUTLINE_ALPHA: f32 = 0.9;

/// One stroke or filled shape of a pointer, in pixel coordinates (y down).
pub(super) enum Part {
    /// A line from `a` to `b`, `width` thick.
    Line([f32; 2], [f32; 2], f32),
    /// An arc about `center`, from angle `from` counter-clockwise to `to`
    /// (radians, 0 = right, y up), `width` thick.
    Arc([f32; 2], f32, f32, f32, f32),
    /// A ring about `center`, `width` thick.
    Ring([f32; 2], f32, f32),
    /// A filled dot about a point, of this radius.
    Dot([f32; 2], f32),
    /// A filled triangle.
    Triangle([[f32; 2]; 3]),
}

impl Part {
    /// How far `p` is outside the part (negative inside).
    fn distance(&self, p: [f32; 2]) -> f32 {
        match *self {
            Part::Line(a, b, w) => segment_distance(p, a, b) - w / 2.,
            Part::Dot(c, r) => length(sub(p, c)) - r,
            Part::Ring(c, r, w) => (length(sub(p, c)) - r).abs() - w / 2.,
            Part::Arc(c, r, from, to, w) => {
                let d = sub(p, c);
                // y down on screen, so the angle flips to keep "y up".
                let angle = (-d[1]).atan2(d[0]);
                let within = angle_within(angle, from, to);
                let edge = if within {
                    (length(d) - r).abs()
                } else {
                    let end = |t: f32| [c[0] + r * t.cos(), c[1] - r * t.sin()];
                    length(sub(p, end(from))).min(length(sub(p, end(to))))
                };
                edge - w / 2.
            }
            Part::Triangle(t) => {
                if inside_triangle(p, t) {
                    0.
                } else {
                    (0..3)
                        .map(|i| segment_distance(p, t[i], t[(i + 1) % 3]))
                        .fold(f32::MAX, f32::min)
                }
            }
        }
    }
}

fn sub(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] - b[0], a[1] - b[1]]
}
fn length(a: [f32; 2]) -> f32 {
    a[0].hypot(a[1])
}
fn segment_distance(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (ab, ap) = (sub(b, a), sub(p, a));
    let t = ((ap[0] * ab[0] + ap[1] * ab[1]) / (ab[0] * ab[0] + ab[1] * ab[1])).clamp(0., 1.);
    length([ap[0] - ab[0] * t, ap[1] - ab[1] * t])
}
fn inside_triangle(p: [f32; 2], t: [[f32; 2]; 3]) -> bool {
    let side =
        |a: [f32; 2], b: [f32; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    let s = [side(t[0], t[1]), side(t[1], t[2]), side(t[2], t[0])];
    s.iter().all(|&v| v >= 0.) || s.iter().all(|&v| v <= 0.)
}
fn angle_within(angle: f32, from: f32, to: f32) -> bool {
    let turn = std::f32::consts::TAU;
    (angle - from).rem_euclid(turn) <= (to - from).rem_euclid(turn)
}

/// `parts` as straight RGBA, `size` × `size` pixels.
pub(super) fn raster(parts: &[Part], size: u16) -> Vec<u8> {
    let distance = |p: [f32; 2]| parts.iter().map(|s| s.distance(p)).fold(f32::MAX, f32::min);
    let n = usize::from(size);
    let mut rgba = vec![0; n * n * 4];
    let step = 1. / f32::from(SAMPLES);
    let count = f32::from(SAMPLES * SAMPLES);
    for y in 0..n {
        for x in 0..n {
            let (mut fill, mut outline) = (0., 0.);
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let p = [
                        x as f32 + (f32::from(sx) + 0.5) * step,
                        y as f32 + (f32::from(sy) + 0.5) * step,
                    ];
                    let d = distance(p);
                    fill += f32::from(u8::from(d <= 0.));
                    outline += f32::from(u8::from(d <= OUTLINE));
                }
            }
            let (fill, outline) = (fill / count, outline / count);
            // White over a dark rim: the rim covers at least the fill.
            let alpha = (fill + (outline - fill) * OUTLINE_ALPHA).clamp(0., 1.);
            let white = if alpha > 0. { fill / alpha } else { 0. };
            let at = (y * n + x) * 4;
            let grey = (white * 255.).round() as u8;
            rgba[at..at + 4].copy_from_slice(&[grey, grey, grey, (alpha * 255.).round() as u8]);
        }
    }
    rgba
}
