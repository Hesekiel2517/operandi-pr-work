//! Geometry for headless API 4 face rays and cached viewport picking.

use crate::Mesh;
use glam::{DMat4, DVec3};
use operandi_kit_api::{
    identity::{Element, ElementBasis, ElementKind, ItemId, SurfaceId, TopologyGeneration},
    interaction::Pick,
};

/// Match the viewport's front-face threshold in world space.
pub const TRIANGLE_HIT_LEAST: f64 = 1e-10;
/// Tolerance for a unit ray received over the API.
const UNIT_TOLERANCE: f64 = 1e-9;

#[derive(Clone, Copy, Debug)]
pub struct WorldRay {
    origin: DVec3,
    direction: DVec3,
    near: f64,
    far: f64,
}

impl WorldRay {
    pub fn new(origin: DVec3, direction: DVec3, near: f64, far: f64) -> Option<Self> {
        (origin.is_finite()
            && direction.is_finite()
            && (direction.length_squared() - 1.0).abs() <= UNIT_TOLERANCE
            && near.is_finite()
            && far.is_finite()
            && near >= 0.0
            && far >= near)
            .then_some(Self {
                origin,
                direction,
                near,
                far,
            })
    }

    pub fn origin(self) -> DVec3 {
        self.origin
    }
    pub fn direction(self) -> DVec3 {
        self.direction
    }
    pub fn near(self) -> f64 {
        self.near
    }
    pub fn far(self) -> f64 {
        self.far
    }
}

/// Both visibility and hidden faces are filtered by the geometry provider.
#[derive(Clone, Copy, Debug, Default)]
pub struct FaceFilter<'a> {
    pub only: Option<&'a [u64]>,
    pub selectable_only: bool,
}

impl FaceFilter<'_> {
    pub fn allows(self, id: u64, selectable: bool) -> bool {
        self.only.is_none_or(|ids| ids.contains(&id)) && (!self.selectable_only || selectable)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FaceHit {
    pub item: u64,
    pub face: u32,
    pub distance: f64,
    pub normal: DVec3,
}

impl FaceHit {
    /// The caller supplies a surface identity scoped to this snapshot.
    /// Only grant a source address when the caller can prove the mapping.
    pub fn to_pick(
        self,
        ray: WorldRay,
        surface: SurfaceId,
        shown_stamp: u64,
        source: Option<(u64, u64)>,
    ) -> Pick {
        let element = |id, stamp| Element {
            basis: ElementBasis {
                item: ItemId(id),
                surface,
                // Mesh stamps also change on positions. Conservatively
                // invalidate an address when any mesh content changes.
                topology: TopologyGeneration(stamp),
            },
            kind: ElementKind::Polygon,
            index: self.face,
        };
        Pick::Hit {
            position: (ray.origin + ray.direction * self.distance).to_array(),
            normal: self.normal.to_array(),
            distance: self.distance,
            item: ItemId(self.item),
            element: Some(element(self.item, shown_stamp)),
            source: source.map(|(id, stamp)| element(id, stamp)),
        }
    }
}

/// Trace one polygon cage using its world transform and hidden-face mask.
/// The viewport uses the same triangle intersection in its bounds tree.
pub fn cast_mesh(
    mesh: &Mesh,
    item: u64,
    matrix: DMat4,
    hidden: &[bool],
    ray: WorldRay,
    nearest: &mut Option<FaceHit>,
) {
    for (face_index, face) in mesh.faces.iter().enumerate() {
        if mesh.is_polyline(face_index) || hidden.get(face_index).copied().unwrap_or(false) {
            continue;
        }
        let Ok(index) = u32::try_from(face_index) else {
            break;
        };
        // Match the displayed fan fallback for a non-simple imported face.
        let triangles = mesh.surface_triangles(face_index).unwrap_or_else(|_| {
            (1..face.vertices.len().saturating_sub(1))
                .map(|i| [0, i, i + 1])
                .collect()
        });
        for triangle in triangles {
            let points =
                triangle.map(|i| matrix.transform_point3(mesh.vertices[face.vertices[i] as usize]));
            consider_triangle(ray, item, index, points, nearest);
        }
    }
}

fn consider_triangle(
    ray: WorldRay,
    item: u64,
    face: u32,
    points: [DVec3; 3],
    nearest: &mut Option<FaceHit>,
) {
    let Some(distance) = triangle_distance(ray.origin, ray.direction, points, TRIANGLE_HIT_LEAST)
    else {
        return;
    };
    if (ray.near..=ray.far).contains(&distance)
        && nearest.is_none_or(|old| {
            distance < old.distance
                || (distance == old.distance && (item, face) < (old.item, old.face))
        })
    {
        let [a, b, c] = points;
        *nearest = Some(FaceHit {
            item,
            face,
            distance,
            normal: (b - a).cross(c - a).normalize_or_zero(),
        });
    }
}

/// Front-face intersection shared with built-in viewport picking. The
/// determinant threshold scales when a ray is taken into mesh space.
#[inline]
pub fn triangle_distance(
    origin: DVec3,
    direction: DVec3,
    [a, b, c]: [DVec3; 3],
    least: f64,
) -> Option<f64> {
    let e = b - a;
    let f = c - a;
    let h = direction.cross(f);
    let det = e.dot(h);
    if det <= least {
        return None;
    }
    let inv = 1. / det;
    let s = origin - a;
    let u = inv * s.dot(h);
    if !(0. ..=1.).contains(&u) {
        return None;
    }
    let q = s.cross(e);
    let v = inv * direction.dot(q);
    if v < 0. || u + v > 1. {
        return None;
    }
    let t = inv * f.dot(q);
    (t > 0.).then_some(t)
}
