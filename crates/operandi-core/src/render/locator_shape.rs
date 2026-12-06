//! Locator shapes (LS-01..LS-08, issue #148): how a Locator or Group
//! Locator draws in 3D views. Shape Default draws the item's own glyph
//! (a Locator's axis cross, a Group Locator's corner brackets) sized by
//! Display Size; Shape Custom draws one of nine shapes (Box ... Point),
//! wire or solid, for rig controls and constraint targets.
//!
//! The settings live on `ItemCommon::locator_shape` (`None` is every
//! default) and change through `Command::EditLocatorShape`, one undo step
//! per edit. Nothing here renders: locators are viewport-only guides
//! (LS-01). The app turns [`ShapeGeometry`] into viewport marks.
//!
//! Provisional (docs/SPECIFICATION_QUESTIONS.md, LS-Q1..LS-Q5): circle
//! segment counts and the Point dot's size, plain settings rather than
//! animatable channels, the solid colour, the Group Locator's default
//! drawing, and how Align to View turns a shape whose Axis isn't Z.
use crate::Result;
use crate::scene::Scene;
use glam::DVec3;
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

/// Shape (`drawShape`): the item's own glyph, or a custom shape (LS-03).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DrawShape {
    #[default]
    Default,
    Custom,
}

impl DrawShape {
    pub const ALL: [DrawShape; 2] = [DrawShape::Default, DrawShape::Custom];
    pub const NAMES: &'static [&'static str] = &["Default", "Custom"];
}

/// Style (`isStyle`): Add draws the custom shape and the default glyph,
/// Replace only the custom shape (LS-06).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShapeStyle {
    Add,
    #[default]
    Replace,
}

impl ShapeStyle {
    pub const ALL: [ShapeStyle; 2] = [ShapeStyle::Add, ShapeStyle::Replace];
    pub const NAMES: &'static [&'static str] = &["Add", "Replace"];
}

/// The custom shape (`isShape`), in the spec's list order (LS-03).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CustomShape {
    #[default]
    Box,
    Pyramid,
    Rhombus,
    Cylinder,
    Cone,
    Sphere,
    Plane,
    Circle,
    Point,
}

impl CustomShape {
    pub const ALL: [CustomShape; 9] = [
        CustomShape::Box,
        CustomShape::Pyramid,
        CustomShape::Rhombus,
        CustomShape::Cylinder,
        CustomShape::Cone,
        CustomShape::Sphere,
        CustomShape::Plane,
        CustomShape::Circle,
        CustomShape::Point,
    ];
    pub const NAMES: &'static [&'static str] = &[
        "Box", "Pyramid", "Rhombus", "Cylinder", "Cone", "Sphere", "Plane", "Circle", "Point",
    ];

    pub fn label(self) -> &'static str {
        Self::NAMES[self.index()]
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    /// Whether Radius changes this shape (LS-04).
    pub fn uses_radius(self) -> bool {
        matches!(
            self,
            CustomShape::Cylinder | CustomShape::Cone | CustomShape::Sphere | CustomShape::Circle
        )
    }

    /// Which Size components change this shape with `axis` as its Axis
    /// (LS-04). Point takes Size edits but draws without them (LS-06), so
    /// its fields stay editable as in the reference.
    pub fn uses_size(self, axis: usize) -> [bool; 3] {
        let along = |k: usize| k == axis;
        match self {
            CustomShape::Box | CustomShape::Pyramid | CustomShape::Rhombus | CustomShape::Point => {
                [true; 3]
            }
            CustomShape::Cylinder | CustomShape::Cone => [along(0), along(1), along(2)],
            CustomShape::Plane => [!along(0), !along(1), !along(2)],
            CustomShape::Sphere | CustomShape::Circle => [false; 3],
        }
    }

    /// The note a greyed field shows, naming the shapes it applies to,
    /// like the reference's refusal message (LS-04).
    pub const RADIUS_NOTE: &'static str =
        "This only applies when Shape is set to Cylinder, Cone, Sphere or Circle";
}

/// Axis names (`isAxis`).
pub const AXIS_NAMES: &[&str] = &["X", "Y", "Z"];

/// Largest Display Size, Size, Radius or Offset magnitude (metres): keeps
/// typed values far from overflow while allowing any real scene.
pub const MAX_SHAPE_VALUE: f64 = 1e9;

/// One locator's shape settings (LS-03), with the spec's defaults.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LocatorShape {
    /// Display Size (`size`): 0 draws the default glyph a constant size on
    /// screen; above 0 it is world-sized (LS-05). Doesn't scale a custom
    /// shape.
    pub display_size: f64,
    /// Shape (`drawShape`).
    pub draw_shape: DrawShape,
    /// Style (`isStyle`).
    pub style: ShapeStyle,
    /// Shape (custom) (`isShape`).
    pub shape: CustomShape,
    /// Solid (`isSolid`).
    pub solid: bool,
    /// Align to View (`isAlign`).
    pub align: bool,
    /// Axis (`isAxis`): 0 X, 1 Y, 2 Z.
    pub axis: usize,
    /// Offset (`isOffset`), metres in the item's space.
    pub offset: [f64; 3],
    /// Size (`isSize`), metres in the item's space.
    pub size: [f64; 3],
    /// Radius (`isRadius`), metres.
    pub radius: f64,
}

impl Default for LocatorShape {
    fn default() -> Self {
        Self {
            display_size: 0.0,
            draw_shape: DrawShape::Default,
            style: ShapeStyle::Replace,
            shape: CustomShape::Box,
            solid: true,
            align: false,
            axis: 2,
            offset: [0.0; 3],
            size: [1.0; 3],
            radius: 0.5,
        }
    }
}

impl LocatorShape {
    /// Refuse values no shape can draw.
    pub fn validate(&self) -> Result<()> {
        let ok = |v: f64| v.is_finite() && v.abs() <= MAX_SHAPE_VALUE;
        if !ok(self.display_size) || self.display_size < 0.0 {
            return Err("Display Size must be 0 or more".into());
        }
        if self.axis > 2 {
            return Err("Axis must be X, Y or Z".into());
        }
        if !self.offset.iter().all(|v| ok(*v)) {
            return Err("Offset must be a finite distance".into());
        }
        if !self.size.iter().all(|v| ok(*v) && *v >= 0.0) {
            return Err("Size must be 0 or more".into());
        }
        if !ok(self.radius) || self.radius < 0.0 {
            return Err("Radius must be 0 or more".into());
        }
        Ok(())
    }

    /// Whether the default glyph draws: Shape Default, or Custom with
    /// Style Add (LS-06).
    pub fn draws_default(&self) -> bool {
        self.draw_shape == DrawShape::Default || self.style == ShapeStyle::Add
    }

    /// Whether a custom shape draws.
    pub fn draws_custom(&self) -> bool {
        self.draw_shape == DrawShape::Custom
    }
}

/// The custom shape's drawing, in the shape's own space: centred on the
/// origin (the caller adds Offset), along the chosen Axis.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShapeGeometry {
    /// Wire lines (always drawn with Solid off).
    pub lines: Vec<[DVec3; 2]>,
    /// Solid faces, convex, wound so their normals point out of a closed
    /// shape. Empty for Point.
    pub faces: Vec<Vec<DVec3>>,
    /// The faces are one flat sheet (Plane, Circle): seen from both sides.
    pub two_sided: bool,
    /// Point: a dot at the centre, nothing else.
    pub dot: bool,
}

/// Segments in a wire circle (LS-Q1: not measured; 48 reads as round at
/// any normal zoom).
pub const CIRCLE_SEGMENTS: usize = 48;
/// LS-06: a cylinder's lines along its axis (every 45°).
pub const CYLINDER_LINES: usize = 8;
/// LS-06: a cone's lines from rim to apex (every 36°).
pub const CONE_LINES: usize = 10;
/// A solid sphere's bands from pole to pole (provisional, LS-Q1).
const SPHERE_BANDS: usize = 16;

/// The axis, first and second cross-section axes for `axis` (right
/// handed: first × second = axis), as unit vectors.
fn frame(axis: usize) -> [DVec3; 3] {
    let e = [DVec3::X, DVec3::Y, DVec3::Z];
    [e[axis % 3], e[(axis + 1) % 3], e[(axis + 2) % 3]]
}

/// A ring of `n` points of radius `r` across the axis at `along`.
fn ring(f: &[DVec3; 3], r: f64, along: f64, n: usize) -> Vec<DVec3> {
    (0..n)
        .map(|k| {
            let t = k as f64 / n as f64 * TAU;
            f[0] * along + (f[1] * t.cos() + f[2] * t.sin()) * r
        })
        .collect()
}

/// Lines joining `points` in a closed loop.
fn closed(points: &[DVec3]) -> impl Iterator<Item = [DVec3; 2]> + '_ {
    (0..points.len()).map(|k| [points[k], points[(k + 1) % points.len()]])
}

/// A rectangle across the axis at `along`, half-sizes `hu` and `hv`.
fn rect(f: &[DVec3; 3], hu: f64, hv: f64, along: f64) -> Vec<DVec3> {
    [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)]
        .iter()
        .map(|(u, v)| f[0] * along + f[1] * (u * hu) + f[2] * (v * hv))
        .collect()
}

/// Turn every face of a closed convex shape around `inside` so its
/// normal points away from it.
fn outward(mut faces: Vec<Vec<DVec3>>, inside: DVec3) -> Vec<Vec<DVec3>> {
    for f in &mut faces {
        if f.len() < 3 {
            continue;
        }
        let centre = f.iter().copied().sum::<DVec3>() / f.len() as f64;
        let n = (f[1] - f[0]).cross(f[2] - f[0]);
        if n.dot(centre - inside) < 0.0 {
            f.reverse();
        }
    }
    faces
}

/// Faces joining a base polygon to an apex, plus the base itself.
fn cone_faces(base: &[DVec3], apex: DVec3) -> Vec<Vec<DVec3>> {
    let mut faces: Vec<Vec<DVec3>> = closed(base).map(|[a, b]| vec![a, b, apex]).collect();
    faces.push(base.to_vec());
    faces
}

/// The custom shape `s` draws (LS-06), without Offset.
pub fn shape_geometry(s: &LocatorShape) -> ShapeGeometry {
    let f = frame(s.axis);
    let a = s.axis.min(2);
    let (hu, hv) = (s.size[(a + 1) % 3] * 0.5, s.size[(a + 2) % 3] * 0.5);
    let length = s.size[a];
    let r = s.radius;
    let mut g = ShapeGeometry::default();
    match s.shape {
        CustomShape::Box => {
            let h = DVec3::from_array(s.size) * 0.5;
            let corner = |i: usize| {
                DVec3::new(
                    if i & 1 == 0 { -h.x } else { h.x },
                    if i & 2 == 0 { -h.y } else { h.y },
                    if i & 4 == 0 { -h.z } else { h.z },
                )
            };
            for i in 0..8usize {
                for bit in [1, 2, 4] {
                    if i & bit == 0 {
                        g.lines.push([corner(i), corner(i | bit)]);
                    }
                }
            }
            let quads: [[usize; 4]; 6] = [
                [0, 1, 3, 2],
                [4, 5, 7, 6],
                [0, 1, 5, 4],
                [2, 3, 7, 6],
                [0, 2, 6, 4],
                [1, 3, 7, 5],
            ];
            let faces = quads.iter().map(|q| q.map(corner).to_vec()).collect();
            g.faces = outward(faces, DVec3::ZERO);
        }
        CustomShape::Pyramid => {
            let base = rect(&f, hu, hv, -length * 0.5);
            let apex = f[0] * (length * 0.5);
            g.lines.extend(closed(&base));
            g.lines.extend(base.iter().map(|&c| [c, apex]));
            g.faces = outward(cone_faces(&base, apex), DVec3::ZERO);
        }
        CustomShape::Rhombus => {
            // Tips at ±Size on the axis: twice a box's length (LS-06).
            let middle = rect(&f, hu, hv, 0.0);
            let tips = [f[0] * -length, f[0] * length];
            g.lines.extend(closed(&middle));
            for tip in tips {
                g.lines.extend(middle.iter().map(|&c| [c, tip]));
                g.faces
                    .extend(closed(&middle).map(|[p, q]| vec![p, q, tip]));
            }
            g.faces = outward(std::mem::take(&mut g.faces), DVec3::ZERO);
        }
        CustomShape::Cylinder => {
            let low = ring(&f, r, -length * 0.5, CIRCLE_SEGMENTS);
            let high = ring(&f, r, length * 0.5, CIRCLE_SEGMENTS);
            g.lines.extend(closed(&low));
            g.lines.extend(closed(&high));
            let step = CIRCLE_SEGMENTS / CYLINDER_LINES;
            g.lines
                .extend((0..CYLINDER_LINES).map(|k| [low[k * step], high[k * step]]));
            let mut faces: Vec<Vec<DVec3>> = (0..CIRCLE_SEGMENTS)
                .map(|k| {
                    let n = (k + 1) % CIRCLE_SEGMENTS;
                    vec![low[k], low[n], high[n], high[k]]
                })
                .collect();
            faces.push(low);
            faces.push(high);
            g.faces = outward(faces, DVec3::ZERO);
        }
        CustomShape::Cone => {
            let base = ring(&f, r, -length * 0.5, CIRCLE_SEGMENTS);
            let apex = f[0] * (length * 0.5);
            g.lines.extend(closed(&base));
            let rim = ring(&f, r, -length * 0.5, CONE_LINES);
            g.lines.extend(rim.iter().map(|&c| [c, apex]));
            g.faces = outward(cone_faces(&base, apex), DVec3::ZERO);
        }
        CustomShape::Sphere => {
            // Three great circles, one in each local plane (LS-06).
            for axis in 0..3 {
                g.lines
                    .extend(closed(&ring(&frame(axis), r, 0.0, CIRCLE_SEGMENTS)));
            }
            g.faces = outward(sphere_faces(r), DVec3::ZERO);
        }
        CustomShape::Plane => {
            let outline = rect(&f, hu, hv, 0.0);
            g.lines.extend(closed(&outline));
            g.faces = vec![outline];
            g.two_sided = true;
        }
        CustomShape::Circle => {
            let outline = ring(&f, r, 0.0, CIRCLE_SEGMENTS);
            g.lines.extend(closed(&outline));
            g.faces = vec![outline];
            g.two_sided = true;
        }
        CustomShape::Point => g.dot = true,
    }
    g
}

/// A latitude-longitude sphere of radius `r` about Z, as quads (and
/// triangles at the poles).
fn sphere_faces(r: f64) -> Vec<Vec<DVec3>> {
    let around = CIRCLE_SEGMENTS / 2;
    let at = |band: usize, k: usize| {
        let lat = std::f64::consts::PI * band as f64 / SPHERE_BANDS as f64;
        let lon = TAU * k as f64 / around as f64;
        DVec3::new(lat.sin() * lon.cos(), lat.sin() * lon.sin(), lat.cos()) * r
    };
    let mut faces = Vec::with_capacity(SPHERE_BANDS * around);
    for band in 0..SPHERE_BANDS {
        for k in 0..around {
            let n = (k + 1) % around;
            let mut f = vec![at(band, k), at(band, n), at(band + 1, n), at(band + 1, k)];
            // The poles' corners meet in one point: a triangle.
            f.dedup_by(|p, q| p.distance(*q) < 1e-12);
            if f.len() == 4 && f[0].distance(f[3]) < 1e-12 {
                f.pop();
            }
            faces.push(f);
        }
    }
    faces
}

/// LS-05: the half-length of a Locator's default axis cross, in the
/// item's space, at Display Size `size` (above 0).
pub fn cross_half_length(display_size: f64) -> f64 {
    display_size * 0.5
}

impl crate::ItemData {
    /// An item that has locator shape settings (LS-02): a Locator or a
    /// Group Locator. Rig locators keep their own drawing.
    pub fn has_locator_shape(&self) -> bool {
        self.is_transform_locator()
    }

    /// This item's shape settings, the defaults when it has none saved.
    pub fn locator_shape(&self) -> LocatorShape {
        self.common
            .locator_shape
            .as_deref()
            .cloned()
            .unwrap_or_default()
    }
}

impl Scene {
    /// Set locator `item`'s shape settings (`Command::EditLocatorShape`).
    /// The defaults are stored as none, so an untouched locator saves as
    /// it did before (LS-08).
    pub fn set_locator_shape(&mut self, item: u64, shape: LocatorShape) -> Result<()> {
        shape.validate()?;
        let it = self
            .item_mut(item)
            .filter(|i| i.has_locator_shape())
            .ok_or("Select a Locator or Group Locator")?;
        if it.locator_shape() == shape {
            return Err("The locator has these shape settings already".into());
        }
        it.common.locator_shape = (shape != LocatorShape::default()).then(|| Box::new(shape));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn custom(shape: CustomShape, axis: usize) -> LocatorShape {
        LocatorShape {
            draw_shape: DrawShape::Custom,
            shape,
            axis,
            ..Default::default()
        }
    }

    fn points(g: &ShapeGeometry) -> Vec<DVec3> {
        g.lines.iter().flatten().copied().collect()
    }

    fn extent(g: &ShapeGeometry, axis: DVec3) -> (f64, f64) {
        let d: Vec<f64> = points(g).iter().map(|p| p.dot(axis)).collect();
        (
            d.iter().copied().fold(f64::INFINITY, f64::min),
            d.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        )
    }

    fn close(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9
    }

    #[test]
    fn defaults_match_the_spec() {
        let s = LocatorShape::default();
        assert_eq!(s.display_size, 0.0);
        assert_eq!(s.draw_shape, DrawShape::Default);
        assert_eq!(s.style, ShapeStyle::Replace);
        assert_eq!(s.shape, CustomShape::Box);
        assert!(s.solid && !s.align);
        assert_eq!(s.axis, 2);
        assert_eq!((s.offset, s.size, s.radius), ([0.0; 3], [1.0; 3], 0.5));
        assert!(s.draws_default() && !s.draws_custom());
    }

    #[test]
    fn box_is_size_across_and_ignores_axis() {
        let mut s = custom(CustomShape::Box, 0);
        s.size = [1.0, 2.0, 3.0];
        let g = shape_geometry(&s);
        assert_eq!(g.lines.len(), 12);
        assert_eq!(g.faces.len(), 6);
        assert!(close(extent(&g, DVec3::X), (-0.5, 0.5)));
        assert!(close(extent(&g, DVec3::Y), (-1.0, 1.0)));
        assert!(close(extent(&g, DVec3::Z), (-1.5, 1.5)));
        s.axis = 2;
        assert_eq!(shape_geometry(&s).lines.len(), 12);
    }

    #[test]
    fn pyramid_apex_points_along_axis() {
        for (axis, dir) in [(0, DVec3::X), (1, DVec3::Y), (2, DVec3::Z)] {
            let mut s = custom(CustomShape::Pyramid, axis);
            s.size = [2.0; 3];
            let g = shape_geometry(&s);
            assert_eq!(g.lines.len(), 8);
            // Four lines meet at the apex at +length/2.
            let apex = dir * 1.0;
            let at_apex = g.lines.iter().filter(|l| l[1] == apex).count();
            assert_eq!(at_apex, 4, "axis {axis}");
            assert!(close(extent(&g, dir), (-1.0, 1.0)));
        }
    }

    #[test]
    fn rhombus_tips_are_at_plus_minus_size() {
        let mut s = custom(CustomShape::Rhombus, 2);
        s.size = [1.0, 1.0, 4.0];
        let g = shape_geometry(&s);
        assert!(close(extent(&g, DVec3::Z), (-4.0, 4.0)));
        assert!(close(extent(&g, DVec3::X), (-0.5, 0.5)));
        assert_eq!(g.lines.len(), 12);
        assert_eq!(g.faces.len(), 8);
    }

    #[test]
    fn cylinder_and_cone_use_radius_and_axis_length() {
        let mut s = custom(CustomShape::Cylinder, 1);
        s.radius = 2.0;
        s.size = [9.0, 3.0, 9.0];
        let g = shape_geometry(&s);
        assert!(close(extent(&g, DVec3::Y), (-1.5, 1.5)));
        assert!(close(extent(&g, DVec3::X), (-2.0, 2.0)));
        assert_eq!(g.lines.len(), 2 * CIRCLE_SEGMENTS + CYLINDER_LINES);
        s.shape = CustomShape::Cone;
        let g = shape_geometry(&s);
        assert_eq!(g.lines.len(), CIRCLE_SEGMENTS + CONE_LINES);
        // Apex at +length/2, one rim line starts on +first cross axis (Z
        // for axis Y).
        let apex = DVec3::Y * 1.5;
        assert!(
            g.lines
                .iter()
                .any(|l| l[1] == apex && l[0].distance(DVec3::new(0.0, -1.5, 2.0)) < 1e-9)
        );
    }

    #[test]
    fn sphere_is_three_great_circles() {
        let mut s = custom(CustomShape::Sphere, 0);
        s.radius = 2.0;
        let g = shape_geometry(&s);
        assert_eq!(g.lines.len(), 3 * CIRCLE_SEGMENTS);
        assert!(points(&g).iter().all(|p| (p.length() - 2.0).abs() < 1e-9));
        assert!(!g.two_sided);
    }

    #[test]
    fn plane_and_circle_lie_across_the_axis() {
        let mut s = custom(CustomShape::Plane, 1);
        s.size = [2.0, 7.0, 4.0];
        let g = shape_geometry(&s);
        assert!(close(extent(&g, DVec3::Y), (0.0, 0.0)));
        assert!(close(extent(&g, DVec3::X), (-1.0, 1.0)));
        assert!(close(extent(&g, DVec3::Z), (-2.0, 2.0)));
        assert!(g.two_sided);
        s.shape = CustomShape::Circle;
        s.axis = 2;
        let g = shape_geometry(&s);
        assert!(close(extent(&g, DVec3::Z), (0.0, 0.0)));
        assert!(close(extent(&g, DVec3::X), (-0.5, 0.5)));
    }

    #[test]
    fn point_is_only_a_dot() {
        let g = shape_geometry(&custom(CustomShape::Point, 2));
        assert!(g.dot && g.lines.is_empty() && g.faces.is_empty());
    }

    #[test]
    fn closed_solids_face_outwards() {
        for shape in [
            CustomShape::Box,
            CustomShape::Pyramid,
            CustomShape::Rhombus,
            CustomShape::Cylinder,
            CustomShape::Cone,
            CustomShape::Sphere,
        ] {
            let g = shape_geometry(&custom(shape, 0));
            for f in &g.faces {
                let c = f.iter().copied().sum::<DVec3>() / f.len() as f64;
                let n = (f[1] - f[0]).cross(f[2] - f[0]);
                assert!(n.dot(c) >= -1e-12, "{shape:?}");
            }
        }
    }

    #[test]
    fn settings_that_apply_follow_ls04() {
        use CustomShape::*;
        assert_eq!(Cylinder.uses_size(2), [false, false, true]);
        assert_eq!(Plane.uses_size(2), [true, true, false]);
        assert_eq!(Sphere.uses_size(0), [false; 3]);
        assert_eq!(Box.uses_size(1), [true; 3]);
        assert!(Circle.uses_radius() && !Box.uses_radius() && !Plane.uses_radius());
    }

    #[test]
    fn bad_values_are_refused() {
        let ok = LocatorShape::default();
        assert!(ok.validate().is_ok());
        for bad in [
            LocatorShape {
                display_size: -1.0,
                ..ok.clone()
            },
            LocatorShape {
                radius: f64::NAN,
                ..ok.clone()
            },
            LocatorShape {
                size: [1.0, -1.0, 1.0],
                ..ok.clone()
            },
            LocatorShape {
                axis: 3,
                ..ok.clone()
            },
        ] {
            assert!(bad.validate().is_err());
        }
    }
}
