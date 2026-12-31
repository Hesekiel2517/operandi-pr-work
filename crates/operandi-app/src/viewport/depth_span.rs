//! How deep the slab is that an orthographic view spreads its depth buffer
//! over. `Camera::ortho_depth` reached a kilometre either side of the orbit
//! centre whatever was shown, and the buffer then can't tell surfaces under
//! about 0.1 mm apart from each other: hidden faces and wires showed through
//! on objects a few millimetres wide. While a view draws, its reach follows
//! what the view shows instead, never past the old one.
use super::orbit_items::OrbitItems;
use crate::camera::{Camera, ORTHO_REACH, View};
use glam::DVec3;
use operandi_core::{Item, Scene};

/// The least reach, in view distances: what a new view has always had
/// (`ORTHO_REACH` at 7 m), so the depth buffer is as fine for the view's size
/// at every zoom, and a tilted grid or a wire's pull toward the eye looks
/// the same.
const REACH_PER_DISTANCE: f64 = ORTHO_REACH / 7.;
/// How many times as far as the farthest corner shown the slab reaches: room
/// for what a mesh's points don't bound (displacement, hair, thick curves).
const ROOM: f64 = 4.;

/// What a view's shown items span.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Span {
    /// Nothing with points.
    Empty,
    Box(DVec3, DVec3),
    /// Something shown isn't bounded by mesh points (a volume, splats, a kit
    /// item's own drawing), or a point isn't finite.
    Unknown,
}

/// The shown items' span, kept until the items or their places change.
#[derive(Default)]
pub(super) struct DepthSpan {
    kept: Option<(u64, Span)>,
    #[cfg(test)]
    pub walks: u64,
}

/// Whether `item` can draw into the depth buffer away from its mesh's points.
fn draws_beyond_points(item: &Item) -> bool {
    item.volume.is_some()
        || item.splats.is_some()
        || item.kit.is_some()
        || item.smoke_domain().is_some()
}

/// Scenes with more items than this keep the usual reach: measuring them
/// again on every frame of a drag would cost a huge scene time it needs.
const MOST_ITEMS: usize = 2000;

/// Whether a shorter reach can help `camera` show `scene`. Zoomed out, the
/// usual one is no deeper than the least.
pub(super) fn helps(camera: &Camera, scene: &Scene) -> bool {
    camera.view != View::Perspective
        && camera.distance * REACH_PER_DISTANCE < ORTHO_REACH
        && scene.items.len() <= MOST_ITEMS
}

impl DepthSpan {
    /// The reach (`Camera::depth_reach`) for drawing `scene` through
    /// `camera`; infinite where the usual one must do. Asked only when it `helps`. `items` is ready for
    /// `scene` (`OrbitItems::prepare`).
    pub(super) fn reach(&mut self, camera: &Camera, scene: &Scene, items: &OrbitItems) -> f64 {
        let least = camera.distance * REACH_PER_DISTANCE;
        if !scene.carried.is_empty() || scene.particle_points.iter().next().is_some() {
            return f64::INFINITY;
        }
        let span = match self.kept {
            Some((generation, span)) if generation == items.generation => span,
            _ => {
                #[cfg(test)]
                {
                    self.walks += 1;
                }
                let span = span_of(scene, items);
                self.kept = Some((items.generation, span));
                span
            }
        };
        match span {
            Span::Unknown => f64::INFINITY,
            Span::Empty => least,
            Span::Box(lo, hi) => {
                let farthest = (lo - camera.target).abs().max((hi - camera.target).abs());
                least.max(farthest.length() * ROOM)
            }
        }
    }
}

fn span_of(scene: &Scene, items: &OrbitItems) -> Span {
    let mut span: Option<(DVec3, DVec3)> = None;
    for item in scene.items.iter().filter(|i| items.shown.has(i)) {
        if draws_beyond_points(item) {
            return Span::Unknown;
        }
        let Some((lo, hi)) = item.mesh.bounds() else {
            continue;
        };
        let Some(world) = items.matrix(scene, item.id) else {
            continue;
        };
        // The box round the moved box, from its centre and half size.
        let centre = world.transform_point3((lo + hi) * 0.5);
        let half = (hi - lo) * 0.5;
        let half = world.x_axis.truncate().abs() * half.x
            + world.y_axis.truncate().abs() * half.y
            + world.z_axis.truncate().abs() * half.z;
        if !centre.is_finite() || !half.is_finite() {
            return Span::Unknown;
        }
        let (lo, hi) = (centre - half, centre + half);
        let (all_lo, all_hi) = span.map_or((lo, hi), |(a, b)| (a.min(lo), b.max(hi)));
        // Bigger than the usual reach covers: nothing to gain.
        if (all_hi - all_lo).max_element() > ORTHO_REACH {
            return Span::Unknown;
        }
        span = Some((all_lo, all_hi));
    }
    span.map_or(Span::Empty, |(lo, hi)| Span::Box(lo, hi))
}

#[cfg(test)]
#[path = "depth_span_tests.rs"]
mod tests;
