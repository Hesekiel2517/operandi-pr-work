//! Shatter presets (physics stage 8b): material starting points for
//! Shatter, named on its `preset:` argument and in the Dynamics menu.
//! Each sets how many pieces, their pattern, the bonds' break force and
//! the pieces' density; any other argument given with it wins.
//!
//! Operandi's own values, chosen so the materials look different from one
//! another on everyday objects (about a metre across); *provisional*
//! (PHYS-Q18), not measured material strengths.
use crate::physics_shatter::{ShatterOptions, ShatterPattern};

/// One material preset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShatterPreset {
    /// The word scripts use.
    pub word: &'static str,
    /// What menus show.
    pub label: &'static str,
    pub pieces: u32,
    pub pattern: ShatterPattern,
    /// Newtons of impact past the body's weight; `None` never breaks.
    pub break_force: Option<f64>,
    /// The pieces' density, kg/m³.
    pub density: f64,
}

/// Every preset, in menu order.
pub const SHATTER_PRESETS: &[ShatterPreset] = &[
    ShatterPreset {
        word: "glass",
        label: "Glass",
        pieces: 40,
        pattern: ShatterPattern::Impact,
        break_force: Some(300.0),
        density: 2500.0,
    },
    ShatterPreset {
        word: "ceramic",
        label: "Ceramic",
        pieces: 25,
        pattern: ShatterPattern::Impact,
        break_force: Some(600.0),
        density: 2300.0,
    },
    ShatterPreset {
        word: "ice",
        label: "Ice",
        pieces: 30,
        pattern: ShatterPattern::Uniform,
        break_force: Some(400.0),
        density: 917.0,
    },
    ShatterPreset {
        word: "concrete",
        label: "Concrete",
        pieces: 30,
        pattern: ShatterPattern::Uniform,
        break_force: Some(2500.0),
        density: 2400.0,
    },
    ShatterPreset {
        word: "stone",
        label: "Stone",
        pieces: 15,
        pattern: ShatterPattern::Uniform,
        break_force: Some(4000.0),
        density: 2700.0,
    },
];

/// The preset named `word` (its word or label, any case).
pub fn shatter_preset(word: &str) -> Option<&'static ShatterPreset> {
    let word = word.trim();
    SHATTER_PRESETS
        .iter()
        .find(|p| p.word.eq_ignore_ascii_case(word) || p.label.eq_ignore_ascii_case(word))
}

impl ShatterPreset {
    /// Shatter's options with this preset's values.
    pub fn options(&self) -> ShatterOptions {
        ShatterOptions {
            pieces: self.pieces,
            pattern: self.pattern,
            break_force: self.break_force,
            density: Some(self.density),
            ..ShatterOptions::default()
        }
    }
}
