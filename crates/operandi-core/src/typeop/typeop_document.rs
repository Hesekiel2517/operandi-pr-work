//! TypeOp's document model: paragraphs of styled runs, read from a
//! Markdown subset or from TypeOp JSON (the editor's format).
//!
//! Ported from the TypeOp kit for Modo (`typeop_engine/document.py`, MIT,
//! by Leonard Billeke); see docs/DEPENDENCIES.md.
//!
//! - Markdown: `**bold**`, `*italic*`, `***both***`, `#`/`##`/`###`
//!   headings (2, 1.5 and 1.25 times the size, in the bold font),
//!   `{mat:Name}...{/mat}` for a material, a blank line for a new
//!   paragraph; single line breaks join with a space.
//! - JSON: `{"version": 1, "defaults": {..}, "frame": {..}, "blocks": [..]}`
//!   with paragraph blocks of runs (`text`, `font`, `size` or
//!   `sizeFactor`, `tracking`, `baselineShift`, `material`) and an
//!   optional `transform` (16 numbers, row-major, column vectors,
//!   translation in 3, 7 and 11). A broken transform is dropped with a
//!   warning, never an error.
use crate::Result;
use serde_json::Value;

/// Default space between baselines, in multiples of the size.
pub const LINE_SPACING: f64 = 1.6;
/// Default space after a paragraph, in multiples of its largest size.
pub const SPACE_AFTER: f64 = 0.6;

/// The four font slots a Markdown document picks from. Each holds a font
/// reference (a name, a path, or `path::N` for a face in a collection).
#[derive(Clone, Debug, PartialEq)]
pub struct StyleMap {
    pub regular: String,
    pub bold: String,
    pub italic: String,
    pub bold_italic: String,
}

/// A stretch of text in one style.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub text: String,
    /// The font reference.
    pub font: String,
    /// Capital height in metres.
    pub size: f64,
    /// Extra advance after each letter, in em fractions of the size.
    pub tracking: f64,
    /// Up (+) or down from the baseline, in multiples of the size.
    pub baseline_shift: f64,
    pub material: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}
impl Align {
    pub fn from_index(i: u32) -> Self {
        match i {
            1 => Self::Center,
            2 => Self::Right,
            3 => Self::Justify,
            _ => Self::Left,
        }
    }
    fn from_name(s: &str) -> Self {
        match s {
            "center" => Self::Center,
            "right" => Self::Right,
            "justify" => Self::Justify,
            _ => Self::Left,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Paragraph {
    pub runs: Vec<Run>,
    pub align: Align,
    pub line_spacing: f64,
    pub space_after: f64,
    /// Row-major 4x4 acting on column vectors; `None` flows with the text.
    pub transform: Option<[f64; 16]>,
}
impl Paragraph {
    fn new(runs: Vec<Run>) -> Self {
        Self {
            runs,
            align: Align::Left,
            line_spacing: LINE_SPACING,
            space_after: SPACE_AFTER,
            transform: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Document {
    pub paragraphs: Vec<Paragraph>,
    /// 0 = no wrapping.
    pub frame_width: f64,
    /// 0 = one frame; otherwise lines flow into the next frame.
    pub frame_height: f64,
    /// Offset from one frame to the next.
    pub frame_advance: (f64, f64),
    pub ligatures: bool,
    /// Hyphenation language (`de_DE`, `en_US`, a `hyph_*.dic` path), or
    /// `None` for no hyphenation (typeop_hyphen.rs).
    pub hyphenate: Option<String>,
    /// The size runs fall back to.
    pub default_size: f64,
    /// Load warnings (a dropped transform), for the op's notes.
    pub warnings: Vec<String>,
}

// ------------------------------------------------------------- Markdown

#[derive(Clone, Copy, PartialEq)]
enum Token<'a> {
    Text(&'a str),
    BoldItalic,
    Bold,
    Italic,
    MatOpen(&'a str),
    MatClose,
}

/// Splits at `***`, `**`, `*`, `{mat:Name}` and `{/mat}`, longest first.
fn tokens(text: &str) -> Vec<Token<'_>> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut i = 0;
    let b = text.as_bytes();
    while i < b.len() {
        let rest = &text[i..];
        let (tok, len) = if rest.starts_with("***") {
            (Some(Token::BoldItalic), 3)
        } else if rest.starts_with("**") {
            (Some(Token::Bold), 2)
        } else if rest.starts_with('*') {
            (Some(Token::Italic), 1)
        } else if rest.starts_with("{/mat}") {
            (Some(Token::MatClose), 6)
        } else if let Some(name) = rest.strip_prefix("{mat:")
            && let Some(end) = name.find('}')
            && end > 0
        {
            (Some(Token::MatOpen(&name[..end])), 5 + end + 1)
        } else {
            (None, rest.chars().next().map_or(1, char::len_utf8))
        };
        if let Some(tok) = tok {
            if start < i {
                out.push(Token::Text(&text[start..i]));
            }
            out.push(tok);
            i += len;
            start = i;
        } else {
            i += len;
        }
    }
    if start < text.len() {
        out.push(Token::Text(&text[start..]));
    }
    out
}

fn parse_inline(text: &str, fonts: &StyleMap, size: f64, default_material: &str) -> Vec<Run> {
    let (mut bold, mut italic) = (false, false);
    let mut material = default_material.to_owned();
    let mut runs = Vec::new();
    for tok in tokens(text) {
        match tok {
            Token::BoldItalic => {
                bold = !bold;
                italic = !italic;
            }
            Token::Bold => bold = !bold,
            Token::Italic => italic = !italic,
            Token::MatOpen(name) => {
                let name = name.trim();
                material = if name.is_empty() {
                    default_material.to_owned()
                } else {
                    name.to_owned()
                };
            }
            Token::MatClose => material = default_material.to_owned(),
            Token::Text(t) => {
                let font = match (bold, italic) {
                    (true, true) => &fonts.bold_italic,
                    (true, false) => &fonts.bold,
                    (false, true) => &fonts.italic,
                    (false, false) => &fonts.regular,
                };
                runs.push(Run {
                    text: t.to_owned(),
                    font: font.clone(),
                    size,
                    tracking: 0.,
                    baseline_shift: 0.,
                    material: material.clone(),
                });
            }
        }
    }
    runs
}

/// Splits at blank lines (a line holding only white space counts).
fn blocks(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur: Vec<&str> = Vec::new();
    for line in text.split('\n') {
        if line.trim().is_empty() {
            if !cur.is_empty() {
                out.push(cur.join("\n"));
                cur.clear();
            }
        } else {
            cur.push(line);
        }
    }
    if !cur.is_empty() {
        out.push(cur.join("\n"));
    }
    out
}

/// A Markdown-subset text as a document. `size` is the body text's
/// capital height.
pub fn parse_markdown(
    text: &str,
    fonts: &StyleMap,
    size: f64,
    line_spacing: f64,
    default_material: &str,
) -> Document {
    let mut doc = Document {
        default_size: size,
        ..Default::default()
    };
    for block in blocks(text) {
        let block = block.trim();
        if block.is_empty() {
            continue;
        }
        let hashes = block.bytes().take_while(|&c| c == b'#').count();
        let heading =
            (1..=3).contains(&hashes) && block[hashes..].starts_with(|c: char| c.is_whitespace());
        let joined = |s: &str| s.split('\n').collect::<Vec<_>>().join(" ");
        let mut p = if heading {
            let content = joined(block[hashes..].trim_start());
            let scale = [2.0, 1.5, 1.25][hashes - 1];
            // Headings are set in the bold font; their italic is bold italic.
            let hmap = StyleMap {
                regular: fonts.bold.clone(),
                bold: fonts.bold.clone(),
                italic: fonts.bold_italic.clone(),
                bold_italic: fonts.bold_italic.clone(),
            };
            let mut p = Paragraph::new(parse_inline(
                &content,
                &hmap,
                size * scale,
                default_material,
            ));
            p.space_after = 0.8;
            p
        } else {
            Paragraph::new(parse_inline(&joined(block), fonts, size, default_material))
        };
        p.line_spacing = line_spacing;
        doc.paragraphs.push(p);
    }
    doc
}

// ----------------------------------------------------------------- JSON

/// A block's `transform`, or `None` with a warning when it isn't 16 finite
/// numbers.
pub fn parse_transform(raw: &Value, index: usize, warnings: &mut Vec<String>) -> Option<[f64; 16]> {
    let mut bad = |reason: String| {
        warnings.push(format!("Block {index}: \"transform\" ignored ({reason})"));
        None
    };
    if raw.is_null() {
        return None;
    }
    let Some(list) = raw.as_array() else {
        return bad("not an array".into());
    };
    if list.len() != 16 {
        return bad(format!("{} values instead of 16", list.len()));
    }
    let mut m = [0.; 16];
    for (k, v) in list.iter().enumerate() {
        match v.as_f64() {
            Some(f) if f.is_finite() && !v.is_boolean() => m[k] = f,
            Some(_) => return bad(format!("element {k} isn't finite")),
            None => return bad(format!("element {k} isn't a number")),
        }
    }
    Some(m)
}

fn num(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64).filter(|f| f.is_finite())
}

/// A TypeOp JSON document. `size` and `font` are the op's own values: a
/// run without `size` takes `size` times its `sizeFactor`, a run without
/// `font` takes `font`.
pub fn load_json(text: &str, size: f64, font: &str) -> Result<Document> {
    let data: Value = serde_json::from_str(text).map_err(|e| format!("TypeOp JSON: {e}"))?;
    if data.get("version").and_then(Value::as_u64) != Some(1) {
        return Err(format!(
            "TypeOp JSON: unknown document version {}",
            data.get("version").unwrap_or(&Value::Null)
        ));
    }
    let defaults = data.get("defaults").cloned().unwrap_or(Value::Null);
    let default_font = defaults
        .get("font")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(font)
        .to_owned();
    let frame = data.get("frame").cloned().unwrap_or(Value::Null);
    let mut doc = Document {
        frame_width: num(&frame, "width").unwrap_or(0.),
        default_size: size,
        ..Default::default()
    };
    let frame_align = frame.get("align").and_then(Value::as_str).unwrap_or("left");
    let empty = Vec::new();
    let blocks = data
        .get("blocks")
        .and_then(Value::as_array)
        .unwrap_or(&empty);
    for (bi, block) in blocks.iter().enumerate() {
        if block.get("type").and_then(Value::as_str) != Some("paragraph") {
            continue;
        }
        let transform = parse_transform(
            block.get("transform").unwrap_or(&Value::Null),
            bi,
            &mut doc.warnings,
        );
        let mut p = Paragraph {
            runs: Vec::new(),
            align: Align::from_name(
                block
                    .get("align")
                    .and_then(Value::as_str)
                    .unwrap_or(frame_align),
            ),
            line_spacing: num(block, "lineSpacing")
                .or(num(&frame, "lineSpacing"))
                .unwrap_or(LINE_SPACING),
            space_after: num(block, "spaceAfter")
                .or(num(&frame, "spaceAfter"))
                .unwrap_or(SPACE_AFTER),
            transform,
        };
        for r in block
            .get("runs")
            .and_then(Value::as_array)
            .unwrap_or(&empty)
        {
            let run_size = num(r, "size").unwrap_or(size * num(r, "sizeFactor").unwrap_or(1.));
            p.runs.push(Run {
                text: r
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                font: r
                    .get("font")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or(&default_font)
                    .to_owned(),
                size: run_size,
                tracking: num(r, "tracking").unwrap_or(0.),
                baseline_shift: num(r, "baselineShift").unwrap_or(0.),
                material: r
                    .get("material")
                    .and_then(Value::as_str)
                    .unwrap_or(crate::material::DEFAULT_MATERIAL)
                    .to_owned(),
            });
        }
        doc.paragraphs.push(p);
    }
    Ok(doc)
}

// ------------------------------------------------- block rotation override

/// How the op treats the orientation of a block's matrix. The position
/// (elements 3, 7 and 11) is never changed: the source says where a label
/// sits, TypeOp may say how it stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockRotate {
    /// The matrix as it arrives.
    Off,
    /// Orientation replaced by the angles; the matrix's scale is kept.
    Fixed,
    /// The angles turn the orientation further (in the parent space).
    Offset,
    /// The facing direction stays, the roll goes: the text is level.
    Upright,
}
impl BlockRotate {
    pub fn from_index(i: u32) -> Self {
        match i {
            1 => Self::Fixed,
            2 => Self::Offset,
            3 => Self::Upright,
            _ => Self::Off,
        }
    }
}

type M3 = [[f64; 3]; 3];

/// Degrees to a rotation, X first, then Y, then Z (as the effector).
pub fn euler_xyz(rx: f64, ry: f64, rz: f64) -> M3 {
    let (sx, cx) = rx.to_radians().sin_cos();
    let (sy, cy) = ry.to_radians().sin_cos();
    let (sz, cz) = rz.to_radians().sin_cos();
    let mx = [[1., 0., 0.], [0., cx, -sx], [0., sx, cx]];
    let my = [[cy, 0., sy], [0., 1., 0.], [-sy, 0., cy]];
    let mz = [[cz, -sz, 0.], [sz, cz, 0.], [0., 0., 1.]];
    mul3(&mz, &mul3(&my, &mx))
}

fn mul3(a: &M3, b: &M3) -> M3 {
    let mut out = [[0.; 3]; 3];
    for (i, row) in out.iter_mut().enumerate() {
        for (j, cell) in row.iter_mut().enumerate() {
            *cell = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    out
}

fn linear(m: &[f64; 16]) -> M3 {
    [[m[0], m[1], m[2]], [m[4], m[5], m[6]], [m[8], m[9], m[10]]]
}

fn compose(lin: &M3, m: &[f64; 16]) -> [f64; 16] {
    [
        lin[0][0], lin[0][1], lin[0][2], m[3], lin[1][0], lin[1][1], lin[1][2], m[7], lin[2][0],
        lin[2][1], lin[2][2], m[11], 0., 0., 0., 1.,
    ]
}

/// `m` with its orientation overridden as `mode` says, its position kept.
pub fn override_rotation(m: [f64; 16], mode: BlockRotate, rx: f64, ry: f64, rz: f64) -> [f64; 16] {
    let lin = linear(&m);
    let scales: [f64; 3] = std::array::from_fn(|j| {
        let n = (0..3).map(|i| lin[i][j] * lin[i][j]).sum::<f64>().sqrt();
        if n > 1e-12 { n } else { 1. }
    });
    match mode {
        BlockRotate::Off => m,
        BlockRotate::Offset => compose(&mul3(&euler_xyz(rx, ry, rz), &lin), &m),
        BlockRotate::Fixed => {
            let rot = euler_xyz(rx, ry, rz);
            let new: M3 = std::array::from_fn(|i| std::array::from_fn(|j| rot[i][j] * scales[j]));
            compose(&new, &m)
        }
        BlockRotate::Upright => {
            let n = [lin[0][2], lin[1][2], lin[2][2]];
            let ln = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if ln <= 1e-12 {
                return m;
            }
            let n = n.map(|c| c / ln);
            let dot = n[1];
            let up = [-dot * n[0], 1. - dot * n[1], -dot * n[2]];
            let lu = (up[0] * up[0] + up[1] * up[1] + up[2] * up[2]).sqrt();
            if lu <= 1e-9 {
                // The label faces straight up or down: there is no level.
                return m;
            }
            let up = up.map(|c| c / lu);
            let right = [
                up[1] * n[2] - up[2] * n[1],
                up[2] * n[0] - up[0] * n[2],
                up[0] * n[1] - up[1] * n[0],
            ];
            let cols = [right, up, n];
            let new: M3 = std::array::from_fn(|i| std::array::from_fn(|j| cols[j][i] * scales[j]));
            compose(&new, &m)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fonts() -> StyleMap {
        StyleMap {
            regular: "R".into(),
            bold: "B".into(),
            italic: "I".into(),
            bold_italic: "BI".into(),
        }
    }

    #[test]
    fn markdown_styles_headings_and_materials() {
        let doc = parse_markdown(
            "# Title\n\nRich **bold** *it* ***both*** {mat:Red}red{/mat} end\nnext",
            &fonts(),
            1.,
            1.6,
            "Default",
        );
        assert_eq!(doc.paragraphs.len(), 2);
        let h = &doc.paragraphs[0];
        assert_eq!(h.runs[0].font, "B");
        assert_eq!(h.runs[0].size, 2.);
        let p = &doc.paragraphs[1];
        let fonts: Vec<&str> = p.runs.iter().map(|r| r.font.as_str()).collect();
        assert_eq!(fonts, ["R", "B", "R", "I", "R", "BI", "R", "R", "R"]);
        assert_eq!(p.runs[7].text, "red");
        assert_eq!(p.runs[7].material, "Red");
        assert_eq!(p.runs[8].material, "Default");
        assert!(
            p.runs[8].text.ends_with("end next"),
            "single line breaks join"
        );
    }

    #[test]
    fn json_runs_transforms_and_broken_transforms() {
        let doc = load_json(
            r#"{"version":1,"blocks":[
              {"type":"paragraph","align":"center","runs":[{"text":"A","sizeFactor":2},{"text":"B","font":"X","material":"M"}]},
              {"type":"paragraph","transform":[1,0,0,5, 0,1,0,0, 0,0,1,0, 0,0,0,1],"runs":[{"text":"C"}]},
              {"type":"paragraph","transform":[1,2,3],"runs":[{"text":"D"}]}]}"#,
            0.5,
            "F",
        )
        .unwrap();
        assert_eq!(doc.paragraphs[0].align, Align::Center);
        assert_eq!(doc.paragraphs[0].runs[0].size, 1.);
        assert_eq!(doc.paragraphs[0].runs[0].font, "F");
        assert_eq!(doc.paragraphs[0].runs[1].font, "X");
        assert_eq!(doc.paragraphs[1].transform.unwrap()[3], 5.);
        assert_eq!(doc.paragraphs[2].transform, None);
        assert_eq!(doc.warnings.len(), 1);
        assert!(load_json(r#"{"version":2}"#, 1., "F").is_err());
    }

    #[test]
    fn rotation_overrides_keep_position_and_scale() {
        let m = [
            0., -2., 0., 1., 2., 0., 0., 2., 0., 0., 2., 3., 0., 0., 0., 1.,
        ];
        for mode in [
            BlockRotate::Fixed,
            BlockRotate::Offset,
            BlockRotate::Upright,
        ] {
            let r = override_rotation(m, mode, 0., 0., 0.);
            assert_eq!([r[3], r[7], r[11]], [1., 2., 3.]);
            let col0 = (r[0] * r[0] + r[4] * r[4] + r[8] * r[8]).sqrt();
            assert!((col0 - 2.).abs() < 1e-9, "{mode:?} keeps the scale");
        }
        // Upright drops the roll: the x column is level again.
        let up = override_rotation(m, BlockRotate::Upright, 0., 0., 0.);
        assert!(up[4].abs() < 1e-9);
        assert_eq!(override_rotation(m, BlockRotate::Off, 9., 9., 9.), m);
    }
}
