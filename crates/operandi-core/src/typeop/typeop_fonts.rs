//! TypeOp's fonts: font references to loaded faces, and the four DejaVu
//! Sans faces TypeOp ships as its default family.
//!
//! A reference is a path to a font file, `path::N` for face N of a
//! collection, or a font name: TypeOp's own DejaVu names first, then the
//! fonts the Text tool knows (Operandi's shipped fonts and the computer's
//! installed ones), matched without regard to case. Names with a style
//! fall back step by step (`X Bold Italic`, `X Bold`, `X Italic`, `X`;
//! Italic and Oblique count as the same), as in the TypeOp kit's font
//! index (`fontindex.py`, `editor_doc.py`).
use crate::Result;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

/// DejaVu Sans (Bitstream Vera licence, docs/licenses/DejaVu-fonts).
/// Lora (SIL Open Font Licence 1.1, docs/licenses/Lora-font), a variable
/// font with a weight axis, which the TypeOp kit ships for its variable
/// font settings.
const SHIPPED: [(&str, &[u8]); 5] = [
    ("DejaVu Sans", include_bytes!("fonts/DejaVuSans.ttf")),
    (
        "DejaVu Sans Bold",
        include_bytes!("fonts/DejaVuSans-Bold.ttf"),
    ),
    (
        "DejaVu Sans Oblique",
        include_bytes!("fonts/DejaVuSans-Oblique.ttf"),
    ),
    (
        "DejaVu Sans Bold Oblique",
        include_bytes!("fonts/DejaVuSans-BoldOblique.ttf"),
    ),
    ("Lora", include_bytes!("fonts/Lora-Variable.ttf")),
];
/// The default for each font slot.
pub const DEFAULT_REGULAR: &str = "DejaVu Sans";
pub const DEFAULT_BOLD: &str = "DejaVu Sans Bold";
pub const DEFAULT_ITALIC: &str = "DejaVu Sans Oblique";
pub const DEFAULT_BOLD_ITALIC: &str = "DejaVu Sans Bold Oblique";

/// One loaded face: its file bytes and the metrics layout needs.
pub struct FontFace {
    /// What it was loaded as (a name or a path, and the variation for an
    /// instance of a variable font); caches key on it.
    pub key: String,
    data: Arc<Vec<u8>>,
    index: u32,
    /// Variable font axis values of this instance (`wght` 700 ...).
    variations: Vec<([u8; 4], f32)>,
    pub units_per_em: f64,
    /// Capital height in font units: the size of a run is this height.
    pub cap_height: f64,
}
impl std::fmt::Debug for FontFace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FontFace").field("key", &self.key).finish()
    }
}
impl FontFace {
    fn load(key: String, data: Arc<Vec<u8>>, index: u32) -> Result<Self> {
        let face = ttf_parser::Face::parse(&data, index)
            .map_err(|e| format!("Font \"{key}\" can't be read: {e}"))?;
        let upem = f64::from(face.units_per_em());
        let cap = face
            .capital_height()
            .map(f64::from)
            .filter(|&c| c > 0.)
            .or_else(|| {
                let h = face.glyph_index('H')?;
                face.glyph_bounding_box(h).map(|b| f64::from(b.y_max))
            })
            .filter(|&c| c > 0.)
            .unwrap_or(upem * 0.7);
        Ok(Self {
            key,
            data,
            index,
            variations: Vec::new(),
            units_per_em: upem,
            cap_height: cap,
        })
    }
    /// The face for shaping (rustybuzz) and outlines (ttf-parser, through
    /// its `Deref`).
    pub fn shaper(&self) -> rustybuzz::Face<'_> {
        let mut face =
            rustybuzz::Face::from_slice(&self.data, self.index).expect("checked when loaded");
        for (tag, value) in &self.variations {
            face.set_variation(rustybuzz::ttf_parser::Tag::from_bytes(tag), *value);
        }
        face
    }

    /// The variable font axes: tag, minimum, default and maximum. Empty
    /// for a static font.
    pub fn axes(&self) -> Vec<([u8; 4], f32, f32, f32)> {
        let Ok(face) = ttf_parser::Face::parse(&self.data, self.index) else {
            return Vec::new();
        };
        face.variation_axes()
            .into_iter()
            .map(|a| (a.tag.to_bytes(), a.min_value, a.def_value, a.max_value))
            .collect()
    }

    /// This face at other axis values (`wght` 700 ...): the same file, same
    /// metrics for layout (the kit keeps the layout and lets letters gain
    /// weight in place), its own outlines. Axes the font lacks are left
    /// out; values are clamped to the axis. Cached.
    pub fn instance(self: &Arc<Self>, axes: &[([u8; 4], f32)]) -> Arc<FontFace> {
        static CACHE: OnceLock<Mutex<HashMap<String, Arc<FontFace>>>> = OnceLock::new();
        let known = self.axes();
        let mut variations: Vec<([u8; 4], f32)> = axes
            .iter()
            .filter_map(|(tag, v)| {
                let (_, lo, _, hi) = known.iter().find(|a| a.0 == *tag)?;
                Some((*tag, v.clamp(*lo, *hi)))
            })
            .collect();
        if variations.is_empty() {
            return self.clone();
        }
        variations.sort_by_key(|a| a.0);
        let key = variations.iter().fold(self.key.clone(), |k, (t, v)| {
            format!("{k}|{}={v}", String::from_utf8_lossy(t))
        });
        let cache = CACHE.get_or_init(Default::default);
        if let Some(hit) = cache.lock().ok().and_then(|c| c.get(&key).cloned()) {
            return hit;
        }
        let made = Arc::new(FontFace {
            key: key.clone(),
            data: self.data.clone(),
            index: self.index,
            variations,
            units_per_em: self.units_per_em,
            cap_height: self.cap_height,
        });
        if let Ok(mut c) = cache.lock() {
            c.insert(key, made.clone());
        }
        made
    }
}

/// Names to try for `name`, most specific first.
pub fn style_candidates(name: &str) -> Vec<String> {
    let name = name.trim();
    if name.is_empty() {
        return Vec::new();
    }
    let mut out = vec![name.to_owned()];
    let low = name.to_lowercase();
    let swap = |from: &str, to: &str| {
        let i = low.rfind(from)?;
        Some(format!("{}{}{}", &name[..i], to, &name[i + from.len()..]))
    };
    if let Some(s) = swap("italic", "Oblique").or_else(|| swap("oblique", "Italic")) {
        out.push(s);
    }
    for suffix in [
        " bold italic",
        " bold oblique",
        " italic",
        " oblique",
        " bold",
    ] {
        if low.ends_with(suffix) {
            let base = name[..name.len() - suffix.len()].trim();
            if suffix.starts_with(" bold ") {
                out.extend([
                    format!("{base} Bold"),
                    format!("{base} Italic"),
                    format!("{base} Oblique"),
                ]);
            }
            out.push(base.to_owned());
            break;
        }
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|c| seen.insert(c.to_lowercase()));
    out
}

fn by_name(name: &str) -> Option<(String, Arc<Vec<u8>>, u32)> {
    if let Some((n, bytes)) = SHIPPED.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)) {
        return Some(((*n).to_owned(), Arc::new(bytes.to_vec()), 0));
    }
    let exact = crate::text::font_names()
        .into_iter()
        .find(|n| n.eq_ignore_ascii_case(name))?;
    let (data, index) = crate::text::font_data(&exact).ok()?;
    Some((exact, data, index))
}

fn by_path(reference: &str) -> Option<Result<(Arc<Vec<u8>>, u32)>> {
    let (path, index) = match reference.rsplit_once("::") {
        Some((p, n)) if n.parse::<u32>().is_ok() => (p, n.parse().unwrap_or(0)),
        _ => (reference, 0),
    };
    let path = Path::new(path);
    if !path.is_file() {
        return None;
    }
    Some(
        std::fs::read(path)
            .map(|d| (Arc::new(d), index))
            .map_err(|e| format!("Can't read font {}: {e}", path.display())),
    )
}

/// The loaded face for `reference`, cached.
pub fn face(reference: &str) -> Result<Arc<FontFace>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Arc<FontFace>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    let reference = reference.trim();
    if let Some(hit) = cache.lock().ok().and_then(|c| c.get(reference).cloned()) {
        return Ok(hit);
    }
    let loaded = if let Some(file) = by_path(reference) {
        let (data, index) = file?;
        FontFace::load(reference.to_owned(), data, index)?
    } else {
        let found = style_candidates(reference).iter().find_map(|c| by_name(c));
        let Some((name, data, index)) = found else {
            return Err(not_found(reference));
        };
        FontFace::load(name, data, index)?
    };
    let loaded = Arc::new(loaded);
    if let Ok(mut c) = cache.lock() {
        c.insert(reference.to_owned(), loaded.clone());
    }
    Ok(loaded)
}

fn not_found(name: &str) -> String {
    let needle = name.to_lowercase();
    let first = needle.split_whitespace().next().unwrap_or("").to_owned();
    let all: Vec<String> = SHIPPED
        .iter()
        .map(|(n, _)| (*n).to_owned())
        .chain(crate::text::font_names())
        .collect();
    let mut hits: Vec<&String> = all
        .iter()
        .filter(|n| n.to_lowercase().contains(&needle))
        .collect();
    if hits.is_empty() && !first.is_empty() {
        hits = all
            .iter()
            .filter(|n| n.to_lowercase().contains(&first))
            .collect();
    }
    hits.truncate(5);
    if hits.is_empty() {
        format!("Font \"{name}\" not found")
    } else {
        let list: Vec<&str> = hits.iter().map(|s| s.as_str()).collect();
        format!(
            "Font \"{name}\" not found (did you mean {}?)",
            list.join(", ")
        )
    }
}

/// Every font name TypeOp takes: its own DejaVu faces, then the Text
/// tool's fonts.
pub fn font_names() -> Vec<String> {
    SHIPPED
        .iter()
        .map(|(n, _)| (*n).to_owned())
        .chain(crate::text::font_names())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_names_fall_back_and_oblique_means_italic() {
        assert_eq!(
            style_candidates("DejaVu Sans Bold Italic"),
            [
                "DejaVu Sans Bold Italic",
                "DejaVu Sans Bold Oblique",
                "DejaVu Sans Bold",
                "DejaVu Sans Italic",
                "DejaVu Sans Oblique",
                "DejaVu Sans"
            ]
        );
        assert_eq!(
            face("dejavu sans italic").unwrap().key,
            "DejaVu Sans Oblique"
        );
        assert_eq!(
            face("DejaVu Sans Bold Italic").unwrap().key,
            "DejaVu Sans Bold Oblique"
        );
    }

    #[test]
    fn shipped_faces_have_a_capital_height_and_unknown_names_say_so() {
        let f = face(DEFAULT_REGULAR).unwrap();
        assert!(f.cap_height > 0.5 * f.units_per_em && f.cap_height < f.units_per_em);
        let e = face("Nonexistent Sans").unwrap_err();
        assert!(e.contains("not found"), "{e}");
    }
}
