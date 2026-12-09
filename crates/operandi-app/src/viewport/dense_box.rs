//! Dense meshes drawn as boxes: when a mesh is too dense for its wireframe,
//! and the box or box-corner strokes drawn instead.
use super::*;

/// The 12 edges of `mesh`'s bounding box through `matrix`, as wire strokes
/// (Bounding Box Threshold), in `color` (the item's plain wire: boxes
/// draw in the shared overlay, so the inactive colour is baked here).
/// Only heavy meshes get the dense-mesh box corners (Operandi's choice,
/// provisional): a crowd of small objects, each a few points across, would
/// otherwise all be boxed.
pub(super) const DENSE_BOX_POLYGONS: usize = 10_000;

/// Whether a mesh's polygons draw smaller on screen than Fade Wireframe on
/// Small Polygons keeps full wire for: its box's screen area shared out
/// among its polygons, as squares. Not when the box reaches behind the
/// eye.
pub(super) fn too_dense_for_wire(
    projector: &crate::camera::Projector,
    lo: DVec3,
    hi: DVec3,
    matrix: glam::DMat4,
    polygons: usize,
) -> bool {
    if polygons == 0 {
        return false;
    }
    let mut screen = Rect::NOTHING;
    for i in 0..8 {
        let corner = DVec3::new(
            if i & 1 == 0 { lo.x } else { hi.x },
            if i & 2 == 0 { lo.y } else { hi.y },
            if i & 4 == 0 { lo.z } else { hi.z },
        );
        let Some((p, _)) = projector.project(matrix.transform_point3(corner)) else {
            return false;
        };
        screen.extend_with(p);
    }
    let side = (f64::from(screen.area()) / polygons as f64).sqrt();
    side < f64::from(crate::gpu::WIRE_FADE_FULL)
}

/// The corners of a box (`lo`..`hi` placed by `matrix`): a fifth of each
/// edge from each end, in `color`.
pub(super) fn box_corner_strokes(
    lo: DVec3,
    hi: DVec3,
    matrix: glam::DMat4,
    color: Color32,
    out: &mut Vec<crate::gpu_scene::EdgeVertex>,
) {
    let corner = |i: usize| {
        matrix.transform_point3(DVec3::new(
            if i & 1 == 0 { lo.x } else { hi.x },
            if i & 2 == 0 { lo.y } else { hi.y },
            if i & 4 == 0 { lo.z } else { hi.z },
        ))
    };
    for i in 0..8 {
        for bit in [1, 2, 4] {
            // Each box edge once, from its lower-numbered corner.
            if i & bit != 0 {
                continue;
            }
            let (a, b) = (corner(i), corner(i | bit));
            // Width 1 point (not the plain wire's 0), so the overlay keeps
            // the colour instead of taking the view's wire colour.
            crate::gpu_scene::stroke_width(out, a, a.lerp(b, 0.2), 1., color);
            crate::gpu_scene::stroke_width(out, b, b.lerp(a, 0.2), 1., color);
        }
    }
}

/// The width, in points, of a box's strokes. A width of its own, so the
/// box keeps its colour and opacity: a plain stroke (width 0) takes the
/// view's overlay colour and fades with it, and with the wireframe overlay
/// off or black over a dark background a scene drawn as boxes looked
/// empty (1,542 boxes nobody could see, 2026-12-04).
const BOX_WIDTH: f32 = 1.;

/// The colour of a box drawn in `wire`, an item's plain wire. A box has
/// no surface under it, so the wire colour meant to sit over a filled
/// style (Shaded Wireframe, black by default) gives way to the Wireframe
/// colour, which is chosen to show over the view's background.
pub(super) fn box_colour(wire: Color32) -> Color32 {
    box_colour_from(
        wire,
        theme::viewport::shaded_wireframe(),
        theme::viewport::wireframe(),
    )
}

fn box_colour_from(wire: Color32, over_fill: Color32, over_background: Color32) -> Color32 {
    if wire == over_fill {
        over_background
    } else {
        wire
    }
}

/// The 12 edges of the box `bounds` through `matrix`, in `color`
/// (`box_colour`), `BOX_WIDTH` wide. Nothing for a mesh with no points.
pub(super) fn box_strokes(
    bounds: Option<(DVec3, DVec3)>,
    matrix: glam::DMat4,
    color: Color32,
    out: &mut Vec<crate::gpu_scene::EdgeVertex>,
) {
    for [a, b] in bounds
        .into_iter()
        .flat_map(|bounds| box_edges(bounds, matrix))
    {
        crate::gpu_scene::stroke_width(out, a, b, BOX_WIDTH, color);
    }
}

pub(super) fn box_edges((lo, hi): (DVec3, DVec3), matrix: glam::DMat4) -> [[DVec3; 2]; 12] {
    let corner = |i: usize| {
        matrix.transform_point3(DVec3::new(
            if i & 1 == 0 { lo.x } else { hi.x },
            if i & 2 == 0 { lo.y } else { hi.y },
            if i & 4 == 0 { lo.z } else { hi.z },
        ))
    };
    [
        (0, 1),
        (2, 3),
        (4, 5),
        (6, 7),
        (0, 2),
        (1, 3),
        (4, 6),
        (5, 7),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ]
    .map(|(a, b)| [corner(a), corner(b)])
}

/// A muscle's wire colour: its own Draw Options colour whether or not
/// it is selected (the view's "active" look also covers the last mesh
/// touched, and its wire can be near black), lifted halfway to white
/// while it is selected. Without a colour of its own, the view's wire.
pub(super) fn muscle_wire_color(
    own: Option<Color32>,
    selected: bool,
    plain: impl FnOnce() -> Color32,
) -> Color32 {
    match own {
        Some(c) if selected => {
            let lift = |v: u8| v + (255 - v) / 2;
            Color32::from_rgb(lift(c.r()), lift(c.g()), lift(c.b()))
        }
        Some(c) => c,
        None => plain(),
    }
}

/// Every edge of `mesh` as a plain stroke: an item shown as wire only
/// (a muscle, MU-41).
pub(super) fn wire_strokes(
    mesh: &operandi_core::Mesh,
    matrix: glam::DMat4,
    color: Color32,
    out: &mut Vec<crate::gpu_scene::EdgeVertex>,
) {
    let at = |v: u32| {
        mesh.vertices
            .get(v as usize)
            .map(|p| matrix.transform_point3(*p))
    };
    for &(a, b) in mesh.edges().iter() {
        if let (Some(a), Some(b)) = (at(a), at(b)) {
            // A stroke with a width of its own keeps its colour and
            // opacity. A plain one (width 0) is recoloured by the view's
            // look: over a shaded style it takes the overlay's black, or
            // fades out with the overlay, whatever colour it was given.
            crate::gpu_scene::stroke_width(out, a, b, WIRE_ONLY_WIDTH, color);
        }
    }
}

/// The width, in points, of a wire-only item's strokes.
const WIRE_ONLY_WIDTH: f32 = 1.;

#[cfg(test)]
mod dense_mesh_box_tests {
    use super::*;

    /// A muscle keeps its own colour, selected or not, and never falls
    /// back to the view's active wire while it has one.
    #[test]
    fn a_muscle_keeps_its_wire_colour_and_brightens_when_selected() {
        let red = Color32::from_rgb(219, 68, 61);
        let black = || Color32::BLACK;
        assert_eq!(muscle_wire_color(Some(red), false, black), red);
        let picked = muscle_wire_color(Some(red), true, black);
        assert_eq!(picked, Color32::from_rgb(237, 161, 158));
        assert_eq!(muscle_wire_color(None, true, black), Color32::BLACK);
    }

    /// MU-41: a wire-only item is one stroke per edge and nothing else.
    #[test]
    fn wire_strokes_draw_each_edge_once() {
        let mesh = operandi_core::primitive::cube_geometry(DVec3::ZERO, DVec3::ONE).unwrap();
        let mut out = Vec::new();
        wire_strokes(&mesh, glam::DMat4::IDENTITY, Color32::WHITE, &mut out);
        assert_eq!(out.len(), 12 * 6);
        // Each stroke carries its own colour and a width of its own, so
        // the view's look never recolours it (the shader only recolours
        // strokes of width 0).
        assert!(
            out.iter()
                .all(|v| v.width > 0. && v.color == Color32::WHITE)
        );
    }

    /// A box is twelve strokes with a width and colour of their own, so
    /// no view setting recolours or fades them; black meant for over a
    /// fill becomes the colour meant for over the background.
    #[test]
    fn a_box_keeps_a_colour_that_shows() {
        let mut out = Vec::new();
        let (black, light, red) = (Color32::BLACK, Color32::LIGHT_GRAY, Color32::RED);
        let colour = box_colour_from(black, black, light);
        assert_eq!(colour, light);
        assert_eq!(box_colour_from(red, black, light), red);
        let bounds = Some((DVec3::ZERO, DVec3::ONE));
        box_strokes(bounds, glam::DMat4::IDENTITY, colour, &mut out);
        assert_eq!(out.len(), 12 * 6);
        assert!(out.iter().all(|v| v.width > 0. && v.color == light));
        out.clear();
        box_strokes(None, glam::DMat4::IDENTITY, colour, &mut out);
        assert!(out.is_empty());
    }

    /// A box's 8 corners, each with its 3 edges' first fifths: 24 strokes
    /// of 6 corners, in the given colour, none longer than a fifth.
    #[test]
    fn box_corners_are_a_fifth_of_each_edge() {
        let mut out = Vec::new();
        let colour = Color32::from_rgb(1, 2, 3);
        box_corner_strokes(
            DVec3::ZERO,
            DVec3::splat(5.),
            glam::DMat4::IDENTITY,
            colour,
            &mut out,
        );
        assert_eq!(out.len(), 24 * 6);
        assert!(out.iter().all(|v| v.color == colour && v.width == 1.));
        for v in &out {
            let len = (glam::Vec3::from(v.a) - glam::Vec3::from(v.b)).length();
            assert!((len - 1.).abs() < 1e-5, "{len}");
        }
    }

    /// Dense is about polygons per screen area, not polygon count alone.
    #[test]
    fn density_is_screen_area_per_polygon() {
        let camera = crate::camera::Camera::default();
        let r = Rect::from_min_size(Pos2::ZERO, vec2(800., 600.));
        let p = camera.projector(r);
        let (lo, hi) = (DVec3::splat(-1.), DVec3::splat(1.));
        assert!(!too_dense_for_wire(&p, lo, hi, glam::DMat4::IDENTITY, 100));
        assert!(too_dense_for_wire(
            &p,
            lo,
            hi,
            glam::DMat4::IDENTITY,
            10_000_000
        ));
        assert!(!too_dense_for_wire(&p, lo, hi, glam::DMat4::IDENTITY, 0));
    }
}
