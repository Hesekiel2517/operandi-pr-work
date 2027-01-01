//! How an environment's picture lies on the sky: which way the file is read
//! (latitude-longitude, mirror ball or angular map) and the matrix that
//! turns a world direction into its frame. The viewport and Cycles both
//! place pictures by this.
//!
//! Skies made here keep the way they were first drawn. Skies read from an
//! LXO scene carry `TextureLocator::measured_sky` and lie as the reference
//! was measured to (LEV-10 to 26, 2026-12-31): turned the other way round,
//! and with an angular map for Light Probe.
use super::environment::{environment_image_uv, environment_probe_uv};
use crate::Scene;
use crate::shader_tree::Projection;
use crate::texture_locator::TextureLocator;
use glam::{DMat3, DVec3};
use std::f64::consts::PI;

/// What a sky's picture file is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SkyReading {
    /// The whole sky unrolled, twice as wide as tall
    /// (`environment_image_uv`).
    #[default]
    LatLong,
    /// A photo of a mirror ball (`environment_probe_uv`).
    MirrorBall,
    /// A disc whose distance from the middle is the angle from the view
    /// (`environment_angular_uv`).
    AngularMap,
}

impl SkyReading {
    /// Where world direction `direction` lands on the picture: (u, v) in
    /// 0..1, u from the left edge, v from the TOP row.
    pub fn uv(self, to_image: DMat3, direction: DVec3) -> [f64; 2] {
        match self {
            Self::LatLong => environment_image_uv(to_image, direction),
            Self::MirrorBall => environment_probe_uv(to_image, direction),
            Self::AngularMap => environment_angular_uv(to_image, direction),
        }
    }
}

/// How a sky's picture is read, and world directions into its frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkyPlacement {
    pub reading: SkyReading,
    pub to_image: DMat3,
}

impl Default for SkyPlacement {
    fn default() -> Self {
        Self {
            reading: SkyReading::LatLong,
            to_image: DMat3::IDENTITY,
        }
    }
}

/// Where world direction `direction` lands on an angular map: +Z of the
/// image's frame in the middle, +Y up, +X to the right, and the whole rim
/// -Z. (u, v) in 0..1, v from the TOP row. The distance from the middle is
/// the angle from +Z, 0.5 at 180 degrees (LEV-10; there the frame is
/// turned half round, `measured_placement`).
pub fn environment_angular_uv(to_image: DMat3, direction: DVec3) -> [f64; 2] {
    let d = (to_image * direction).normalize_or_zero();
    let aside = d.x.hypot(d.y);
    if aside == 0.0 {
        // Straight behind is the whole rim; its top stands for it.
        return [0.5, if d.z < 0.0 { 0.0 } else { 0.5 }];
    }
    let out = 0.5 * aside.atan2(d.z) / PI / aside;
    [0.5 + out * d.x, 0.5 - out * d.y]
}

impl Scene {
    /// Texture Locator `locator`'s turn in the world, without its scale.
    /// No turn for a missing or flattened locator. On a measured sky the
    /// groups above count only with World Transforms on (LEV-22).
    pub(crate) fn sky_turn(&self, locator: u64) -> DMat3 {
        let alone = (self.item(locator)).filter(|i| {
            i.texture_locator()
                .is_some_and(|l| l.measured_sky && !l.world_transforms)
        });
        let placed = match alone {
            Some(item) => Some(self.local_matrix(item)),
            None => self.world_matrix(locator).ok(),
        };
        placed
            .map(DMat3::from_mat4)
            .map(|m| {
                let [x, y, z] = [m.x_axis, m.y_axis, m.z_axis].map(DVec3::normalize_or_zero);
                DMat3::from_cols(x, y, z)
            })
            .filter(|turn| turn.determinant().abs() > 1e-9)
            .unwrap_or(DMat3::IDENTITY)
    }

    /// How a picture placed by Texture Locator `locator` lies on the sky.
    pub fn sky_placement(&self, locator: Option<u64>) -> SkyPlacement {
        let Some(id) = locator else {
            return SkyPlacement::default();
        };
        let settings = self.texture_locator(id);
        let probe = settings.is_some_and(|l| l.projection == Projection::LightProbe);
        if let Some(settings) = settings.filter(|l| l.measured_sky) {
            return measured_placement(self.sky_turn(id), settings.axis, probe);
        }
        SkyPlacement {
            reading: if probe {
                SkyReading::MirrorBall
            } else {
                SkyReading::LatLong
            },
            to_image: self.locator_to_image(id),
        }
    }
}

/// The measured placement of a picture whose locator is turned by `turn`.
///
/// - Spherical looks up the turn undone, Light Probe the turn itself
///   (LEV-20), then the Projection Axis swaps the axes (LEV-14).
/// - Spherical grows toward +X where ours grows toward -X (LEV-12, 13).
/// - Light Probe has -Z in its middle and +X on its left (LEV-11): our
///   angular frame turned half round.
fn measured_placement(turn: DMat3, axis: u8, probe: bool) -> SkyPlacement {
    let axes = measured_axes(axis);
    if probe {
        SkyPlacement {
            reading: SkyReading::AngularMap,
            to_image: DMat3::from_diagonal(DVec3::new(-1.0, 1.0, -1.0)) * axes * turn,
        }
    } else {
        SkyPlacement {
            reading: SkyReading::LatLong,
            to_image: DMat3::from_diagonal(DVec3::new(-1.0, 1.0, 1.0)) * axes * turn.inverse(),
        }
    }
}

/// Projection Axis X reads (z, x, y) for (x, y, z), Z reads (x, z, y)
/// (LEV-14). Z swaps two axes, so it also undoes the mirroring.
fn measured_axes(axis: u8) -> DMat3 {
    match axis {
        0 => DMat3::from_cols(DVec3::Y, DVec3::Z, DVec3::X),
        2 => DMat3::from_cols(DVec3::X, DVec3::Z, DVec3::Y),
        _ => DMat3::IDENTITY,
    }
}

/// Whether a scene has skies that lie as measured
/// (`TextureLocator::measured_sky`): older versions would turn them their
/// own way.
pub(crate) fn has_measured_skies(scene: &Scene) -> bool {
    (scene.items.iter())
        .filter_map(|i| i.texture_locator())
        .any(|l: &TextureLocator| l.measured_sky)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    fn close(a: [f64; 2], b: [f64; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9
    }

    /// LEV-10 and 12 as written, for the three axes (LEV-14).
    #[test]
    fn measured_formulas() {
        let directions = [
            DVec3::new(0.3, 0.5, -0.8),
            DVec3::new(-0.6, -0.2, 0.1),
            DVec3::new(0.2, -0.9, 0.4),
            DVec3::X,
            DVec3::Y,
            -DVec3::X,
        ];
        for d in directions.map(DVec3::normalize) {
            for (axis, [x, y, z]) in [
                (1, [d.x, d.y, d.z]),
                (0, [d.z, d.x, d.y]),
                (2, [d.x, d.z, d.y]),
            ] {
                let p = measured_placement(DMat3::IDENTITY, axis, false);
                let u = 0.5 + x.atan2(z) / TAU;
                assert!(close(
                    p.reading.uv(p.to_image, d),
                    [u.rem_euclid(1.0), y.acos() / PI]
                ));
                let p = measured_placement(DMat3::IDENTITY, axis, true);
                let (r, h) = (0.5 * (-z).acos() / PI, x.hypot(y));
                // Straight ahead and behind have no side to go to: the
                // middle and the rim, checked below.
                if h == 0. {
                    continue;
                }
                assert!(close(
                    p.reading.uv(p.to_image, d),
                    [0.5 - r * x / h, 0.5 - r * y / h]
                ));
            }
        }
    }

    /// The middle of the disc is ahead and its rim is behind.
    #[test]
    fn angular_middle_and_rim() {
        let at = |d| environment_angular_uv(DMat3::IDENTITY, d);
        assert!(close(at(DVec3::Z), [0.5, 0.5]));
        assert!(close(at(DVec3::X), [0.75, 0.5]));
        assert!(close(at(DVec3::Y), [0.5, 0.25]));
        assert!(close(at(-DVec3::Z), [0.5, 0.0]));
    }
}
