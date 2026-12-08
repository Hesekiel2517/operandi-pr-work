//! Slim fill corners (graphics memory review O4, 2026-12-04).
//!
//! A full fill corner is 52 bytes (gpu.rs `fill_vertex`): position,
//! normal, colour, vertex-map colour, UVs, material program and two tints.
//! Most meshes of a big imported model use none of the last five: no
//! material program, no vertex map, no Checker, no weight or distortion
//! tint. Such a mesh's corners all carry the same "nothing" there, so it
//! goes to the card as 20-byte corners instead: position (12), the normal
//! packed in 4 and the colour (4). The shader (`vs_fill_slim`) puts back
//! the values it left out, so the picture is the same.
//!
//! Whether a mesh is slim is read from its built corners (`all_plain`), not
//! worked out from settings, so a corner that carries anything else (a
//! selected polygon's tinted map, a weight, UVs for the Checker) keeps the
//! mesh full. A drag patch that would bring such a corner into a slim mesh
//! uploads the mesh again instead (gpu.rs `patch_fits`).

use crate::gpu_scene::{Tint, WorldVertex};
use eframe::egui::Color32;
use egui_wgpu::wgpu;

/// Bytes per slim fill corner: position, packed normal, colour.
pub(crate) const SLIM_STRIDE: u64 = 20;
/// A slim corner's attributes, at the full corner's locations for the
/// position and normal (the colour is location 2 in both).
pub(crate) const SLIM_ATTRIBUTES: [wgpu::VertexAttribute; 3] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Uint32, 2 => Unorm8x4];

/// The packed normal of a corner without a smooth normal of its own (a
/// faceted polygon's: the shader then uses the polygon's). Both halves are
/// -32768, which the packing never makes (it rounds into ±32767).
pub(crate) const NO_NORMAL: u32 = 0x8000_8000;

/// How far a smooth normal's squared length may be from 1 for the mesh to
/// go slim. The packing keeps only the direction; the full corner keeps the
/// length too, and an unnormalized normal would interpolate differently.
/// Corner normals are normalized in doubles and stored as floats, so they
/// are within a few float steps of 1.
const UNIT_SLACK: f32 = 1e-4;

/// Fewer corners than this are checked on one core.
const PARALLEL_CHECK: usize = 1 << 15;

#[cfg(test)]
thread_local! {
    /// Tests: keep every fill full (fill_slim_tests.rs draws both ways).
    static FULL_ONLY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
/// Tests: keep every fill in full corners (`on`) or let plain ones go slim.
#[cfg(test)]
pub(crate) fn set_full_only(on: bool) {
    FULL_ONLY.with(|c| c.set(on));
}
/// Whether plain fills may go slim (always, outside tests).
pub(crate) fn allowed() -> bool {
    #[cfg(test)]
    if FULL_ONLY.with(std::cell::Cell::get) {
        return false;
    }
    true
}

/// The full corner's vertex-map colour for a polygon with no vertex map and
/// no highlight: the theme's No Vertex Map colour, opaque (gpu_scene.rs
/// `marked` with no highlight).
pub(crate) fn plain_map() -> Color32 {
    let [r, g, b, _] = crate::theme::viewport::vertex_map_none().to_array();
    Color32::from_rgba_premultiplied(r, g, b, 255)
}

/// Whether corner `v` loses nothing as a slim corner.
pub(crate) fn plain(v: &WorldVertex, map: Color32) -> bool {
    v.map == map
        && v.uv == crate::uv_checker::NO_UV
        && v.program == 0
        && v.tint == Tint::default()
        && packable(v.normal)
}

fn packable(n: [f32; 3]) -> bool {
    n == [0.; 3] || {
        let l2 = n[0] * n[0] + n[1] * n[1] + n[2] * n[2];
        l2.is_finite() && (l2 - 1.).abs() <= UNIT_SLACK
    }
}

/// Whether every corner of `fill` is `plain` (with `map` the plain
/// vertex-map colour), so the whole fill can go slim.
pub(crate) fn all_plain(fill: &[WorldVertex], map: Color32) -> bool {
    use rayon::prelude::*;
    if fill.len() < PARALLEL_CHECK {
        fill.iter().all(|v| plain(v, map))
    } else {
        fill.par_iter().all(|v| plain(v, map))
    }
}

/// A unit normal as two 16-bit signed numbers (octahedral: the direction
/// projected onto the octahedron |x|+|y|+|z| = 1, the lower half folded
/// out), x in the low half; `NO_NORMAL` for none. The shader's
/// `slim_normal` undoes it (WGSL `unpack2x16snorm`). The largest error is
/// about 3e-5 radians, far under what moves a shaded pixel's colour.
pub(crate) fn pack_normal(n: [f32; 3]) -> u32 {
    if n == [0.; 3] {
        return NO_NORMAL;
    }
    let [x, y, z] = n;
    let l1 = x.abs() + y.abs() + z.abs();
    let (u, v) = (x / l1, y / l1);
    let sign = |a: f32| if a >= 0. { 1. } else { -1. };
    let (u, v) = if z < 0. {
        ((1. - v.abs()) * sign(u), (1. - u.abs()) * sign(v))
    } else {
        (u, v)
    };
    let q = |a: f32| u32::from((a.clamp(-1., 1.) * 32767.).round() as i16 as u16);
    q(u) | (q(v) << 16)
}

/// `pack_normal` undone, as the shader does (tests).
#[cfg(test)]
pub(crate) fn unpack_normal(k: u32) -> [f32; 3] {
    if k == NO_NORMAL {
        return [0.; 3];
    }
    let s = |h: u32| (f32::from(h as u16 as i16) / 32767.).max(-1.);
    let (u, v) = (s(k & 0xffff), s(k >> 16));
    let z = 1. - u.abs() - v.abs();
    let t = (-z).max(0.);
    let x = u + if u >= 0. { -t } else { t };
    let y = v + if v >= 0. { -t } else { t };
    let l = (x * x + y * y + z * z).sqrt();
    [x / l, y / l, z / l]
}

/// The WGSL that unpacks a slim corner's normal (`pack_normal`).
pub(crate) const SLIM_NORMAL_WGSL: &str = r#"
// A slim fill corner's normal (fill_slim.rs pack_normal): octahedral in
// two 16-bit halves; 0x80008000 for none (a faceted polygon's corner).
fn slim_normal(k: u32) -> vec3<f32> {
  if (k == 0x80008000u) { return vec3<f32>(0.0); }
  let e = unpack2x16snorm(k);
  var n = vec3<f32>(e.x, e.y, 1.0 - abs(e.x) - abs(e.y));
  let t = max(-n.z, 0.0);
  n.x = n.x + select(t, -t, n.x >= 0.0);
  n.y = n.y + select(t, -t, n.y >= 0.0);
  return normalize(n);
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn corner(normal: [f32; 3]) -> WorldVertex {
        WorldVertex {
            position: [1., 2., 3.],
            normal,
            color: Color32::from_rgb(10, 20, 30),
            map: plain_map(),
            uv: crate::uv_checker::NO_UV,
            program: 0,
            tint: Tint::default(),
        }
    }

    #[test]
    fn normals_come_back_within_a_hair() {
        let mut worst = 0f32;
        let steps = 64;
        for i in 0..=steps {
            for j in 0..steps {
                let theta = std::f32::consts::PI * i as f32 / steps as f32;
                let phi = std::f32::consts::TAU * j as f32 / steps as f32;
                let n = [
                    theta.sin() * phi.cos(),
                    theta.sin() * phi.sin(),
                    theta.cos(),
                ];
                let k = pack_normal(n);
                assert_ne!(k, NO_NORMAL, "a real normal never reads as none");
                let m = unpack_normal(k);
                // The chord between them: the angle, for angles this small
                // (acos near 1 is too coarse in floats).
                let chord = (0..3).map(|i| (n[i] - m[i]).powi(2)).sum::<f32>().sqrt();
                worst = worst.max(chord);
            }
        }
        assert!(worst < 1e-4, "worst error {worst} radians");
        for axis in [[1., 0., 0.], [0., -1., 0.], [0., 0., -1.], [0., 0., 1.]] {
            let m = unpack_normal(pack_normal(axis));
            for k in 0..3 {
                assert!((m[k] - axis[k]).abs() < 1e-6, "{axis:?} came back {m:?}");
            }
        }
        assert_eq!(unpack_normal(pack_normal([0.; 3])), [0.; 3]);
    }

    #[test]
    fn only_corners_that_lose_nothing_are_plain() {
        let map = plain_map();
        assert!(plain(&corner([0., 0., 1.]), map));
        assert!(plain(&corner([0.; 3]), map), "faceted corners pack too");
        let not = |change: &dyn Fn(&mut WorldVertex)| {
            let mut v = corner([0., 1., 0.]);
            change(&mut v);
            !plain(&v, map)
        };
        assert!(not(&|v| v.map = Color32::RED));
        assert!(not(
            &|v| v.map = Color32::from_rgba_premultiplied(map.r(), map.g(), map.b(), 0)
        ));
        assert!(not(&|v| v.uv = [0., 0.]));
        assert!(not(&|v| v.program = 3));
        assert!(not(&|v| v.tint.weight = Tint::weight(0.5)));
        assert!(not(&|v| v.tint.distortion = [1, 2, 3, 255]));
        assert!(not(&|v| v.normal = [0., 2., 0.]), "only directions pack");
        assert!(not(&|v| v.normal = [f32::NAN, 0., 0.]));
        let fill = vec![corner([1., 0., 0.]); 3];
        assert!(all_plain(&fill, map));
        let mut big = vec![corner([1., 0., 0.]); PARALLEL_CHECK * 2];
        assert!(all_plain(&big, map));
        big[PARALLEL_CHECK + 7].program = 1;
        assert!(!all_plain(&big, map));
    }
}
