//! Image generation outputs (native v131): pictures made from the data
//! passes for conditioning image generators. Material ID (each material
//! one flat colour, from the Segment ID pass), Line Art (lines where
//! surfaces part, from Depth, Normal and Segment ID), normals in camera
//! space (Normal Space) and Depth normalized to the picture's nearest and
//! farthest surface. They only read passes every renderer makes (Cycles
//! and the Hydra kit's Storm alike), so they work the same with both.
use super::{Image, Pass};
use operandi_core::render_outputs::{NormalSpace, OutputSettings, material_color, segment_color};
use operandi_core::scene::Scene;

/// Two neighbouring Segment ID colours this far apart (squared, linear
/// RGB) belong to different surfaces. Segment colours are bright and
/// spread over the hues, so even close hues are much farther apart;
/// Cycles' antialiased edges blend, which only widens the line by a pixel.
const SEGMENT_STEP: f32 = 0.01;
/// A depth jump between neighbours bigger than this share of the nearer
/// depth draws a line (a surface in front of another).
const DEPTH_STEP: f32 = 0.05;
/// A Segment ID colour darker than this (its brightest channel) is
/// background: segment colours have a value of at least 0.5, and an edge
/// blended half with the background stays above it.
const BACKGROUND_VALUE: f32 = 0.2;
/// Normals shorter than this are nothing hit.
const NO_NORMAL: f32 = 1e-6;

/// Material ID's table: each Segment ID colour the scene can render and
/// its material's colour. Segment colours hash the item and its material
/// tag (`segment_color`), so every (item, tag) pair is listed.
pub fn material_colors(scene: &Scene) -> Vec<([f32; 3], [f32; 3])> {
    let mut out = Vec::new();
    for item in &scene.items {
        let mut tags: Vec<&str> = Vec::new();
        for face in &item.mesh.faces {
            let tag = face.material.as_str();
            if tags.last() != Some(&tag) && !tags.contains(&tag) {
                tags.push(tag);
            }
        }
        for tag in tags {
            out.push((segment_color(item.id, tag), material_color(tag)));
        }
    }
    out
}

/// The Material ID colour of a Segment ID pixel: the material of the
/// nearest segment colour, so a Cycles edge blended between two surfaces
/// still gets one flat colour; black for background or a colour the
/// table doesn't know.
pub fn material_pixel(segment: [f32; 3], table: &[([f32; 3], [f32; 3])]) -> [f32; 3] {
    if segment.iter().copied().fold(0., f32::max) < BACKGROUND_VALUE {
        return [0.; 3];
    }
    table
        .iter()
        .map(|(s, m)| (distance2(*s, segment), *m))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or([0.; 3], |(_, m)| m)
}

/// A world-space normal in `space`; `axes` are the camera's right, up and
/// into-the-scene directions. Nothing hit stays black.
pub fn normal_in_space(n: [f32; 3], space: NormalSpace, axes: Option<[[f32; 3]; 3]>) -> [f32; 3] {
    let Some([right, up, forward]) = axes else {
        return n;
    };
    if space == NormalSpace::World || dot(n, n) < NO_NORMAL {
        return n;
    }
    // Camera space: x right, y up, z toward the camera.
    let c = [dot(n, right), dot(n, up), -dot(n, forward)];
    match space {
        NormalSpace::ImageGeneration => {
            let l = dot(c, c).sqrt();
            let c = c.map(|v| v / l);
            // Red faces left, green up, blue toward the camera.
            [0.5 - 0.5 * c[0], 0.5 + 0.5 * c[1], 0.5 + 0.5 * c[2]]
        }
        _ => c,
    }
}

/// Depth with Normalize on (and Remap): white at the picture's nearest
/// surface, black at its farthest and behind everything. `hit[i]` says
/// whether pixel `i` shows a surface.
pub fn normalized_depth(depth: &[f32], hit: &[bool]) -> Vec<f32> {
    let (mut near, mut far) = (f32::MAX, f32::MIN);
    for (d, _) in depth.iter().zip(hit).filter(|(_, h)| **h) {
        near = near.min(*d);
        far = far.max(*d);
    }
    let range = far - near;
    depth
        .iter()
        .zip(hit)
        .map(|(d, h)| match (h, range > 0.) {
            (false, _) => 0.,
            (true, true) => 1. - (d - near) / range,
            (true, false) => 1.,
        })
        .collect()
}

/// Line Art: white lines on black where surfaces part (another Segment
/// ID, a jump in depth, or a crease sharper than the output's Crease
/// Angle), `line_width` pixels wide. One value per pixel, 0 or 1.
pub fn line_art(image: &Image, settings: &OutputSettings) -> Vec<f32> {
    let (w, h) = (image.width as usize, image.height as usize);
    let pass = |p: Pass| image.passes.iter().find(|(q, _)| *q == p).map(|(_, v)| v);
    let (Some(depth), Some(normal), Some(segment)) =
        (pass(Pass::Depth), pass(Pass::Normal), pass(Pass::Segment))
    else {
        return vec![0.; w * h];
    };
    let rgb = |v: &Vec<f32>, i: usize| [v[i * 4], v[i * 4 + 1], v[i * 4 + 2]];
    let hit =
        |i: usize| image.rgba[i * 4 + 3] > 0. || dot(rgb(normal, i), rgb(normal, i)) > NO_NORMAL;
    let crease = (settings.crease_angle.to_radians().cos()) as f32;
    // Whether a line runs between pixels a and b.
    let parts = |a: usize, b: usize| -> bool {
        let (ha, hb) = (hit(a), hit(b));
        if ha != hb {
            return true;
        }
        if !ha {
            return false;
        }
        if distance2(rgb(segment, a), rgb(segment, b)) > SEGMENT_STEP {
            return true;
        }
        let (da, db) = (depth[a * 4], depth[b * 4]);
        if (da - db).abs() > DEPTH_STEP * da.min(db).max(1e-6) {
            return true;
        }
        let (na, nb) = (unit(rgb(normal, a)), unit(rgb(normal, b)));
        dot(na, nb) < crease
    };
    // The line goes on the nearer pixel of each pair, so outlines sit on
    // the surface in front.
    let nearer = |a: usize, b: usize| !hit(b) || (hit(a) && depth[a * 4] <= depth[b * 4]);
    let mut lines = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            let a = y * w + x;
            for b in [(x + 1 < w).then(|| a + 1), (y + 1 < h).then(|| a + w)]
                .into_iter()
                .flatten()
            {
                if parts(a, b) {
                    lines[if nearer(a, b) { a } else { b }] = true;
                }
            }
        }
    }
    widen(&lines, w, h, settings.line_width)
}

/// `lines` drawn `width` pixels wide (a disc around each line pixel).
fn widen(lines: &[bool], w: usize, h: usize, width: f64) -> Vec<f32> {
    let r = ((width.max(1.) - 1.) * 0.5) as f32;
    let reach = r.ceil() as isize;
    let mut out = vec![0f32; w * h];
    for (i, _) in lines.iter().enumerate().filter(|(_, on)| **on) {
        let (x, y) = ((i % w) as isize, (i / w) as isize);
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let (px, py) = (x + dx, y + dy);
                if px < 0 || py < 0 || px >= w as isize || py >= h as isize {
                    continue;
                }
                if ((dx * dx + dy * dy) as f32) <= r * r + 0.25 {
                    out[py as usize * w + px as usize] = 1.;
                }
            }
        }
    }
    out
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn distance2(a: [f32; 3], b: [f32; 3]) -> f32 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    dot(d, d)
}

fn unit(v: [f32; 3]) -> [f32; 3] {
    let l = dot(v, v).sqrt();
    if l > 0. { v.map(|x| x / l) } else { v }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(w: u32, h: u32, passes: Vec<(Pass, Vec<f32>)>) -> Image {
        Image {
            width: w,
            height: h,
            rgba: vec![1.; (w * h * 4) as usize],
            device: String::new(),
            used_gpu: false,
            denoised: false,
            samples: 1,
            light_groups: Vec::new(),
            values: Vec::new(),
            passes,
            cryptomatte_manifests: Vec::new(),
        }
    }

    /// A picture of `w` x 1 pixels, each pixel's colour from `f`.
    fn row(w: usize, f: impl Fn(usize) -> [f32; 3]) -> Vec<f32> {
        (0..w)
            .flat_map(|i| {
                let c = f(i);
                [c[0], c[1], c[2], 1.]
            })
            .collect()
    }

    #[test]
    fn material_id_gives_every_segment_of_a_material_its_colour() {
        let table = vec![
            (segment_color(1, "Wood"), material_color("Wood")),
            (segment_color(2, "Wood"), material_color("Wood")),
            (segment_color(2, "Metal"), material_color("Metal")),
        ];
        assert_eq!(
            material_pixel(segment_color(1, "Wood"), &table),
            material_color("Wood")
        );
        assert_eq!(
            material_pixel(segment_color(2, "Wood"), &table),
            material_color("Wood")
        );
        assert_eq!(
            material_pixel(segment_color(2, "Metal"), &table),
            material_color("Metal")
        );
        assert_eq!(material_pixel([0.; 3], &table), [0.; 3], "background");
        assert_ne!(material_color("Wood"), material_color("Metal"));
    }

    #[test]
    fn camera_normals_face_the_camera_in_blue() {
        // Camera looking down -Z (forward), right +X, up +Y.
        let axes = Some([[1., 0., 0.], [0., 1., 0.], [0., 0., -1.]]);
        let facing = [0., 0., 1.];
        assert_eq!(
            normal_in_space(facing, NormalSpace::Camera, axes),
            [0., 0., 1.]
        );
        assert_eq!(
            normal_in_space(facing, NormalSpace::ImageGeneration, axes),
            [0.5, 0.5, 1.]
        );
        // Facing left is red; facing up is green.
        let left = normal_in_space([-1., 0., 0.], NormalSpace::ImageGeneration, axes);
        assert_eq!(left, [1., 0.5, 0.5]);
        let up = normal_in_space([0., 1., 0.], NormalSpace::ImageGeneration, axes);
        assert_eq!(up, [0.5, 1., 0.5]);
        assert_eq!(
            normal_in_space([0.; 3], NormalSpace::ImageGeneration, axes),
            [0.; 3]
        );
        assert_eq!(normal_in_space(left, NormalSpace::World, axes), left);
    }

    #[test]
    fn normalized_depth_runs_white_to_black_over_the_surfaces() {
        let d = normalized_depth(&[2., 4., 3., 9.], &[true, true, true, false]);
        assert_eq!(d, [1., 0., 0.5, 0.]);
        assert_eq!(normalized_depth(&[5.], &[true]), [1.]);
    }

    #[test]
    fn line_art_draws_segment_depth_and_crease_lines_only() {
        // Six pixels in a row: one surface (0-1), a crease (2), another
        // surface farther back (3-4), then nothing.
        let seg = |i: usize| {
            if i < 3 {
                segment_color(1, "A")
            } else {
                segment_color(2, "A")
            }
        };
        let depth = |i: usize| [if i < 3 { 2. } else { 5. }; 3];
        let normal = |i: usize| match i {
            0 | 1 => [0., 0., 1.],
            2 => [1., 0., 0.],
            3 | 4 => [0., 0., 1.],
            _ => [0.; 3],
        };
        let mut img = image(
            6,
            1,
            vec![
                (Pass::Depth, row(6, depth)),
                (Pass::Normal, row(6, normal)),
                (Pass::Segment, row(6, seg)),
            ],
        );
        img.rgba[5 * 4 + 3] = 0.;
        let lines = line_art(&img, &OutputSettings::default());
        // 1|2 crease on 1 (equal depth: the first), 2|3 segment and depth
        // on 2 (nearer), 4|5 the silhouette on 4.
        assert_eq!(lines, [0., 1., 1., 0., 1., 0.]);
        let flat = OutputSettings {
            crease_angle: 120.,
            ..Default::default()
        };
        assert_eq!(line_art(&img, &flat), [0., 0., 1., 0., 1., 0.]);
    }

    #[test]
    fn wider_lines_grow_around_each_line_pixel() {
        let mut lines = vec![false; 25];
        lines[12] = true;
        let one = widen(&lines, 5, 5, 1.);
        assert_eq!(one.iter().filter(|v| **v > 0.).count(), 1);
        let three = widen(&lines, 5, 5, 3.);
        assert_eq!(three.iter().filter(|v| **v > 0.).count(), 5);
    }
}
