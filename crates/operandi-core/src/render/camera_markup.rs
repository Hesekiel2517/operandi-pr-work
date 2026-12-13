//! Camera Markup: drawings on a camera's view, one picture per frame, for
//! notes and comments on stills and animations (CP-MK, Modo 17.1's
//! Markup). Strokes are kept as lines in the camera frame (0..1 across,
//! 0..1 down, from the top left), so they stay sharp at any size and
//! scripts and agents can read them; Save writes them as one picture per
//! frame at the markup's resolution.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Most strokes on one frame, and points on one stroke.
pub const MAX_STROKES: usize = 4096;
pub const MAX_POINTS: usize = 16384;
/// Largest markup resolution on either side, pixels.
pub const MAX_RESOLUTION: u32 = 8192;

/// One drawn line.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stroke {
    /// Linear RGB, 0..1.
    pub color: [f64; 3],
    /// Width in pixels of the markup's resolution.
    pub size: f64,
    /// Points in the camera frame: x 0..1 left to right, y 0..1 top to
    /// bottom.
    pub points: Vec<[f64; 2]>,
}

/// A camera's Markup.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Markup {
    /// The saved pictures' size, pixels.
    pub resolution: [u32; 2],
    /// Where Save writes: a path whose `#` run is the frame number
    /// (`/shots/markup_####.png`); without one the number goes before
    /// the extension.
    pub path: String,
    /// Frame Hold: a drawing shows on every later frame until the next.
    #[serde(default)]
    pub frame_hold: bool,
    /// Without Frame Hold, how many frames a drawing shows (1 = its own).
    #[serde(default = "one")]
    pub hold: u32,
    /// The drawings, by frame.
    #[serde(default)]
    pub frames: BTreeMap<i32, Vec<Stroke>>,
}

fn one() -> u32 {
    1
}

/// One Markup change, each its own undo step.
#[derive(Clone, Debug, PartialEq)]
pub enum MarkupEdit {
    /// Assign Markup: a resolution and where Save writes.
    Assign {
        resolution: [u32; 2],
        path: String,
    },
    /// Remove the Markup and its drawings.
    Remove,
    /// Draw a stroke on a frame.
    Stroke {
        frame: i32,
        stroke: Stroke,
    },
    /// Erase one stroke (by its index on that frame).
    Erase {
        frame: i32,
        index: usize,
    },
    /// Erase Image: clear a frame's drawing.
    Clear(i32),
    FrameHold(bool),
    Hold(u32),
}

impl MarkupEdit {
    pub fn label(&self) -> &'static str {
        match self {
            MarkupEdit::Assign { .. } => "Assign Markup",
            MarkupEdit::Remove => "Remove Markup",
            MarkupEdit::Stroke { .. } => "Markup Stroke",
            MarkupEdit::Erase { .. } => "Erase Markup Stroke",
            MarkupEdit::Clear(_) => "Erase Markup Image",
            MarkupEdit::FrameHold(_) => "Markup Frame Hold",
            MarkupEdit::Hold(_) => "Markup Hold",
        }
    }
}

fn check_resolution(r: [u32; 2]) -> Result<(), String> {
    if r.iter().all(|&v| (1..=MAX_RESOLUTION).contains(&v)) {
        Ok(())
    } else {
        Err(format!(
            "Markup resolution is 1 to {MAX_RESOLUTION} pixels a side"
        ))
    }
}

fn check_stroke(s: &Stroke) -> Result<(), String> {
    let finite = |v: f64| v.is_finite();
    if s.points.is_empty() || s.points.len() > MAX_POINTS {
        return Err(format!("A stroke has 1 to {MAX_POINTS} points"));
    }
    if !s.points.iter().flatten().all(|&v| finite(v)) {
        return Err("Stroke points must be numbers".into());
    }
    if !(finite(s.size) && s.size > 0.0 && s.size <= 1024.0) {
        return Err("Stroke size is above 0 and at most 1024 pixels".into());
    }
    if !s
        .color
        .iter()
        .all(|&c| finite(c) && (0.0..=1.0).contains(&c))
    {
        return Err("Stroke color is 0 to 1 per channel".into());
    }
    Ok(())
}

/// `markup` after `edit`; Assign on an existing Markup keeps its drawings.
pub fn apply(markup: Option<&Markup>, edit: MarkupEdit) -> Result<Option<Markup>, String> {
    if let MarkupEdit::Assign { resolution, path } = edit {
        check_resolution(resolution)?;
        if path.trim().is_empty() {
            return Err("Give Markup a file path to save to".into());
        }
        let mut m = markup.cloned().unwrap_or(Markup {
            resolution,
            path: String::new(),
            frame_hold: false,
            hold: 1,
            frames: BTreeMap::new(),
        });
        m.resolution = resolution;
        m.path = path;
        return Ok(Some(m));
    }
    if edit == MarkupEdit::Remove {
        return Ok(None);
    }
    let mut m = markup.cloned().ok_or("Assign Markup to the camera first")?;
    match edit {
        MarkupEdit::Stroke { frame, stroke } => {
            check_stroke(&stroke)?;
            let strokes = m.frames.entry(frame).or_default();
            if strokes.len() >= MAX_STROKES {
                return Err(format!("A frame holds at most {MAX_STROKES} strokes"));
            }
            strokes.push(stroke);
        }
        MarkupEdit::Erase { frame, index } => {
            let strokes = m.frames.get_mut(&frame).ok_or("No drawing on that frame")?;
            if index >= strokes.len() {
                return Err(format!("Frame {frame} has {} strokes", strokes.len()));
            }
            strokes.remove(index);
            if strokes.is_empty() {
                m.frames.remove(&frame);
            }
        }
        MarkupEdit::Clear(frame) => {
            m.frames.remove(&frame).ok_or("No drawing on that frame")?;
        }
        MarkupEdit::FrameHold(on) => m.frame_hold = on,
        MarkupEdit::Hold(n) => {
            if n == 0 {
                return Err("Hold is at least 1 frame".into());
            }
            m.hold = n
        }
        MarkupEdit::Assign { .. } | MarkupEdit::Remove => unreachable!("handled above"),
    }
    Ok(Some(m))
}

impl Markup {
    /// The frame whose drawing shows at `frame`: its own, else the latest
    /// earlier one while Frame Hold is on or within Hold frames.
    pub fn shown_frame(&self, frame: i32) -> Option<i32> {
        let (&at, _) = self.frames.range(..=frame).next_back()?;
        let within = self.frame_hold || i64::from(frame) - i64::from(at) < i64::from(self.hold);
        within.then_some(at)
    }

    /// The strokes showing at `frame`.
    pub fn shown(&self, frame: i32) -> &[Stroke] {
        self.shown_frame(frame)
            .and_then(|f| self.frames.get(&f))
            .map_or(&[], Vec::as_slice)
    }

    /// The previous / next frame with a drawing, for Previous and Next
    /// Image.
    pub fn neighbour(&self, frame: i32, next: bool) -> Option<i32> {
        if next {
            self.frames.range(frame + 1..).next().map(|(&f, _)| f)
        } else {
            self.frames.range(..frame).next_back().map(|(&f, _)| f)
        }
    }

    /// The file Save writes for `frame`.
    pub fn file_for(&self, frame: i32) -> String {
        frame_path(&self.path, frame)
    }

    /// Index of the topmost stroke within `radius` (frame units, across)
    /// of `at`, for the Eraser.
    pub fn stroke_at(&self, frame: i32, at: [f64; 2], radius: f64) -> Option<usize> {
        let aspect = f64::from(self.resolution[1]) / f64::from(self.resolution[0]);
        let strokes = self.frames.get(&frame)?;
        strokes.iter().rposition(|s| {
            let reach = radius + s.size / f64::from(self.resolution[0]) / 2.0;
            let scaled = |p: [f64; 2]| [p[0], p[1] * aspect];
            let a = scaled(at);
            let points: Vec<[f64; 2]> = s.points.iter().map(|&p| scaled(p)).collect();
            polyline_distance(&points, a) <= reach
        })
    }
}

/// `path` with its `#` run replaced by `frame` (zero-padded to the run),
/// or `_<frame>` before the extension without one.
pub fn frame_path(path: &str, frame: i32) -> String {
    if let Some(start) = path.rfind('#') {
        let run_start = path[..=start].trim_end_matches('#').len();
        let width = start + 1 - run_start;
        let number = if frame < 0 {
            format!("-{:0width$}", -i64::from(frame))
        } else {
            format!("{frame:0width$}")
        };
        return format!("{}{number}{}", &path[..run_start], &path[start + 1..]);
    }
    let p = std::path::Path::new(path);
    match (p.file_stem(), p.extension()) {
        (Some(stem), Some(ext)) => p
            .with_file_name(format!(
                "{}_{frame:04}.{}",
                stem.to_string_lossy(),
                ext.to_string_lossy()
            ))
            .to_string_lossy()
            .into_owned(),
        _ => format!("{path}_{frame:04}.png"),
    }
}

fn segment_distance(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
}

fn polyline_distance(points: &[[f64; 2]], p: [f64; 2]) -> f64 {
    match points {
        [] => f64::INFINITY,
        [only] => segment_distance(*only, *only, p),
        _ => points
            .windows(2)
            .map(|w| segment_distance(w[0], w[1], p))
            .fold(f64::INFINITY, f64::min),
    }
}

/// Linear 0..1 to an sRGB byte.
fn srgb_byte(c: f64) -> u8 {
    let s = if c <= 0.003_130_8 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Draws one stroke over `rgba` (straight alpha, `w` x `h`), round caps,
/// anti-aliased edges.
fn draw_stroke(rgba: &mut [u8], w: u32, h: u32, s: &Stroke) {
    let pts: Vec<[f64; 2]> = s
        .points
        .iter()
        .map(|p| [p[0] * f64::from(w), p[1] * f64::from(h)])
        .collect();
    let r = s.size / 2.0;
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in &pts {
        lo = [lo[0].min(p[0]), lo[1].min(p[1])];
        hi = [hi[0].max(p[0]), hi[1].max(p[1])];
    }
    let x0 = (lo[0] - r - 1.0).floor().max(0.0) as u32;
    let y0 = (lo[1] - r - 1.0).floor().max(0.0) as u32;
    let x1 = ((hi[0] + r + 1.0).ceil().max(0.0) as u32).min(w);
    let y1 = ((hi[1] + r + 1.0).ceil().max(0.0) as u32).min(h);
    let color = s.color.map(srgb_byte);
    for y in y0..y1 {
        for x in x0..x1 {
            let d = polyline_distance(&pts, [f64::from(x) + 0.5, f64::from(y) + 0.5]);
            let cover = (r + 0.5 - d).clamp(0.0, 1.0);
            if cover <= 0.0 {
                continue;
            }
            let at = ((y * w + x) * 4) as usize;
            let px = &mut rgba[at..at + 4];
            let (a_src, a_dst) = (cover, f64::from(px[3]) / 255.0);
            let a_out = a_src + a_dst * (1.0 - a_src);
            for c in 0..3 {
                let mixed = f64::from(color[c]) * a_src + f64::from(px[c]) * a_dst * (1.0 - a_src);
                px[c] = (mixed / a_out.max(1e-9)).round() as u8;
            }
            px[3] = (a_out * 255.0).round() as u8;
        }
    }
}

/// The strokes as an RGBA picture (straight alpha, sRGB, rows from the
/// top), `size` pixels.
pub fn rasterize(strokes: &[Stroke], size: [u32; 2]) -> Vec<u8> {
    let [w, h] = size;
    let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    for s in strokes {
        draw_stroke(&mut rgba, w, h, s);
    }
    rgba
}

/// Writes `rgba` (`size` pixels) as a PNG at `path`, making its folder.
pub fn write_png(path: &str, rgba: &[u8], size: [u32; 2]) -> Result<(), String> {
    let p = std::path::Path::new(path);
    if let Some(dir) = p.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let file = std::fs::File::create(p).map_err(|e| format!("{path}: {e}"))?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), size[0], size[1]);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(|e| format!("{path}: {e}"))?;
    writer
        .write_image_data(rgba)
        .map_err(|e| format!("{path}: {e}"))
}

impl Markup {
    /// Save: one picture per frame with a drawing; answers the files.
    pub fn save(&self) -> Result<Vec<(i32, String)>, String> {
        self.frames
            .iter()
            .map(|(&frame, strokes)| {
                let file = self.file_for(frame);
                write_png(&file, &rasterize(strokes, self.resolution), self.resolution)?;
                Ok((frame, file))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn markup() -> Markup {
        apply(
            None,
            MarkupEdit::Assign {
                resolution: [100, 50],
                path: "/m/mk_###.png".into(),
            },
        )
        .unwrap()
        .unwrap()
    }

    fn line(y: f64) -> Stroke {
        Stroke {
            color: [1.0, 0.0, 0.0],
            size: 4.0,
            points: vec![[0.1, y], [0.9, y]],
        }
    }

    #[test]
    fn frame_paths_fill_the_hash_run_or_go_before_the_extension() {
        assert_eq!(frame_path("/m/mk_###.png", 7), "/m/mk_007.png");
        assert_eq!(frame_path("/m/mk_#.png", 1234), "/m/mk_1234.png");
        assert_eq!(frame_path("/m/mk_###.png", -2), "/m/mk_-002.png");
        assert_eq!(frame_path("/m/mk.png", 5), "/m/mk_0005.png");
    }

    #[test]
    fn the_eraser_finds_the_topmost_stroke_under_it() {
        let mut m = markup();
        for y in [0.2, 0.2, 0.8] {
            m = apply(
                Some(&m),
                MarkupEdit::Stroke {
                    frame: 1,
                    stroke: line(y),
                },
            )
            .unwrap()
            .unwrap();
        }
        assert_eq!(m.stroke_at(1, [0.5, 0.21], 0.01), Some(1));
        assert_eq!(m.stroke_at(1, [0.5, 0.8], 0.01), Some(2));
        assert_eq!(m.stroke_at(1, [0.5, 0.5], 0.01), None);
        assert_eq!(m.neighbour(1, true), None);
        assert_eq!(m.neighbour(5, false), Some(1));
    }

    #[test]
    fn assign_again_keeps_the_drawings() {
        let m = apply(
            Some(&markup()),
            MarkupEdit::Stroke {
                frame: 0,
                stroke: line(0.5),
            },
        )
        .unwrap();
        let again = apply(
            m.as_ref(),
            MarkupEdit::Assign {
                resolution: [10, 10],
                path: "/x.png".into(),
            },
        )
        .unwrap()
        .unwrap();
        assert_eq!(again.frames.len(), 1);
        assert_eq!(again.resolution, [10, 10]);
    }
}
