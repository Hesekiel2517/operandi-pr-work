//! How a view draws meshes shown at the picked morph (MORPH-PUSH.md
//! MCG-06..11): as usual, or as a Cage, the unmorphed mesh solid with the
//! morphed one over it.
use serde::{Deserialize, Serialize};

/// One of the Cage's three switches, with its color and opacity.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Switch {
    pub on: bool,
    pub color: [u8; 3],
    /// Percent.
    pub opacity: u8,
}

impl Switch {
    const fn new(color: [u8; 3], opacity: u8) -> Self {
        Self {
            on: true,
            color,
            opacity,
        }
    }

    /// Red, green, blue and opacity, 0 to 1.
    pub fn rgba(self) -> [f32; 4] {
        let [r, g, b] = self.color.map(|c| f32::from(c) / 255.);
        [r, g, b, f32::from(self.opacity.min(100)) / 100.]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MorphCageLook {
    /// Drawing Style: Cage, not Default.
    pub cage: bool,
    /// Fills the morphed mesh.
    pub shade: Switch,
    /// The morphed mesh's edges.
    pub wireframe: Switch,
    /// From each moved point's old place to its new one.
    pub vector: Switch,
}

impl Default for MorphCageLook {
    /// The measured start values, as the display shows them (the panel's
    /// 0.62 0.63 0.68, 0.71 0.72 0.78 and 0 1 1).
    fn default() -> Self {
        Self {
            cage: false,
            shade: Switch::new([206, 207, 215], 30),
            wireframe: Switch::new([219, 220, 228], 100),
            vector: Switch::new([0, 255, 255], 70),
        }
    }
}
