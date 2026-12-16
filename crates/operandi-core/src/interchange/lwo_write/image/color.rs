//! Layout 2025 can override the project RGB and alpha defaults separately.
//! Scene colour management does not live in an object. Never follow LUTs.
use super::W;
use crate::Result;
use crate::shader_eval::Expr;

#[derive(
    serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord,
)]
pub(in crate::interchange) enum Space {
    Linear,
    Srgb,
}

#[derive(
    serde::Serialize,
    serde::Deserialize,
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
)]
pub(in crate::interchange) struct Color {
    pub rgb: Option<Space>,
    pub alpha: Option<Space>,
}

// Match the MaterialX layer builder's approximation for the inverse
// transforms. Other powers cannot safely be reinterpreted as colour spaces.
const SRGB_GAMMA: f64 = 2.2;

pub(super) fn unwrap<'a>(expr: &'a Expr, input: &str) -> Option<(&'a Expr, Color)> {
    let Expr::Gamma(inner, power) = expr else {
        return Some((expr, Color::default()));
    };
    let rgb = match input {
        "Color" if *power == 1. / SRGB_GAMMA => Space::Linear,
        "Roughness" | "Metallic" | "Bump" if *power == SRGB_GAMMA => Space::Srgb,
        _ => return None,
    };
    let color = if matches!(**inner, Expr::ImageAlpha(_)) {
        Color {
            rgb: None,
            alpha: Some(rgb),
        }
    } else {
        Color {
            rgb: Some(rgb),
            alpha: None,
        }
    };
    Some((inner, color))
}

impl Color {
    pub(in crate::interchange) fn space(self, input: &str, output: &str) -> &'static str {
        match if output == "Alpha" {
            self.alpha
        } else {
            self.rgb
        } {
            Some(Space::Srgb) => "srgb_texture",
            Some(Space::Linear) => "raw",
            None if input == "Color" => "srgb_texture",
            None => "raw",
        }
    }
}

impl Color {
    pub(in crate::interchange) fn read(rgb: Option<&[u8]>, alpha: Option<&[u8]>) -> Result<Self> {
        fn space(bytes: Option<&[u8]>) -> Result<Option<Space>> {
            match bytes {
                None => Ok(None),
                Some([0, 0, 0, 0]) => Ok(Some(Space::Linear)),
                Some([0, 0, 0, 1]) => Ok(Some(Space::Srgb)),
                _ => Err("Unsupported LWO3 clip colour profile".into()),
            }
        }
        Ok(Self {
            rgb: space(rgb)?,
            alpha: space(alpha)?,
        })
    }

    pub(super) fn write(self, clip: &mut W) {
        for (id, space) in [(b"CLRS", self.rgb), (b"CLRA", self.alpha)] {
            if let Some(value) = space {
                // No external LUT, followed by the SDK colour enum.
                clip.integer(id, u32::from(value == Space::Srgb));
            }
        }
    }
}

impl Color {
    pub(super) fn inherit(&mut self, source: Self, input: &str) {
        if self.rgb.is_none()
            && (source.rgb != Some(Space::Srgb) || matches!(input, "Color" | "Normal"))
        {
            self.rgb = source.rgb;
        }
        if self.alpha.is_none() {
            self.alpha = source.alpha;
        }
    }
}

// The 2025 renderer consults the numbered CLIP before the inline
// reference. A path can only have one image-wide colour interpretation.
pub(in crate::interchange) fn write_clips(
    out: &mut W,
    pictures: std::collections::BTreeSet<(String, Color)>,
    notes: &mut std::collections::BTreeSet<String>,
) {
    let mut unique = std::collections::BTreeMap::new();
    for (path, color) in pictures {
        if let Some(old) = unique.insert(path.clone(), color)
            && old != color
        {
            notes.insert(format!("Conflicting colour spaces for '{path}'. The object uses the project defaults for this picture"));
            unique.insert(path, Color::default());
        }
    }
    for (i, (path, color)) in unique.into_iter().enumerate() {
        out.form(b"CLIP", super::clip(&path, Some(i as u32 + 1), color));
    }
}

impl Color {
    pub(in crate::interchange) fn note(self, input: &str, output: &str) -> Option<&'static str> {
        match (input, output, self.rgb, self.alpha) {
            ("Color", _, None, _) => Some(
                "project defaults assumed for colour pictures (sRGB for standard images, linear for HDR)",
            ),
            ("Normal", _, Some(Space::Srgb), _) => Some("sRGB normal map treated as raw data"),
            (_, "Alpha", _, None) | (_, _, None, _) => {
                Some("no clip override, assumed linear data")
            }
            _ => None,
        }
    }
}

// The file stores one interpretation per picture, not per connection.
// Newly built materials can request linear data explicitly. Retained graphs
// keep an absent override absent, leaving that choice to the source project.
pub(in crate::interchange) fn defaults(routes: &[super::Route]) -> Vec<super::Route> {
    let mut mapped = routes.to_vec();
    for route in &mut mapped {
        let color = routes
            .iter()
            .any(|r| r.pic.path == route.pic.path && r.input == "Color");
        let raw = routes
            .iter()
            .any(|r| r.pic.path == route.pic.path && r.input != "Color" && r.output != "Alpha");
        let float = std::path::Path::new(&route.pic.path)
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("exr") || s.eq_ignore_ascii_case("hdr"));
        if route.pic.color.rgb.is_none() && (!color || !raw) {
            route.pic.color.rgb = Some(if color && !float {
                Space::Srgb
            } else {
                Space::Linear
            });
        }
    }
    mapped
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_builtin_profiles_are_supported() {
        let color = Color::read(Some(&[0, 0, 0, 0]), Some(&[0, 0, 0, 1])).unwrap();
        assert_eq!(color.space("Color", "Color"), "raw");
        assert_eq!(color.space("Roughness", "Alpha"), "srgb_texture");
        assert!(Color::read(Some(&[0, 1, 0, 0]), None).is_err());
        assert!(Color::read(Some(&[0, 0, 0, 9]), None).is_err());
        assert!(Color::read(None, Some(&[0, 0])).is_err());
    }

    #[test]
    fn conflicting_profiles_warn_and_emit_a_single_numbered_clip() {
        let spaces = [Space::Linear, Space::Srgb];
        let pictures = spaces
            .map(|space| {
                (
                    "a.png".to_owned(),
                    Color {
                        rgb: Some(space),
                        alpha: None,
                    },
                )
            })
            .into();
        let mut out = W::default();
        let mut notes = std::collections::BTreeSet::new();
        write_clips(&mut out, pictures, &mut notes);
        assert_eq!(notes.len(), 1);
        assert_eq!(out.0.windows(4).filter(|w| *w == b"CLIP").count(), 1);
        assert!(!out.0.windows(4).any(|w| w == b"CLRS"));
    }
}
