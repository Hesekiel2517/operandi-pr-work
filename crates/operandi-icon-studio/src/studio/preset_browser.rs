//! Preset browser icons (#1784): the footer's Folder Tiles layout toggle
//! and the Folders layout's "(parent)" tile. Flat symbols in the satin
//! studio; every piece sits on an Ink backing a little larger than itself,
//! so each shape carries a charcoal border on both toolbar backgrounds.
use super::*;

/// How far each Ink backing reaches past its piece, in symbol units: about
/// 0.85 px at 32 px, the border width the other satin toolboxes use.
const BORDER: f64 = 0.035;
/// How far behind its piece the Ink backing sits, so the piece hides it.
const BACKING_DROP: f64 = 0.05;
/// The thickness of tiles, folders and arrows.
const PLATE_DEPTH: f64 = 0.1;
/// The folder colour: the same tag as the browser's other folder tiles
/// (`tree-folder`), so "(parent)" reads as one of them.
const FOLDER: &str = "Selected";
/// The arrow on "(parent)": the silver subject colour, a tag every studio
/// has; its Ink border keeps it apart from the gold folder.
const ARROW: &str = CLAY;

/// The slug of a preset browser sample, or `None` for any other.
pub(super) fn slug(sample: Sample) -> Option<&'static str> {
    Some(match sample {
        Sample::PresetBrowserFolderTiles => "preset-browser-folder-tiles",
        Sample::PresetBrowserParentFolder => "preset-browser-parent-folder",
        _ => return None,
    })
}

/// The mesh of a preset browser sample, or `None` for any other.
pub(super) fn sample_mesh(sample: Sample) -> Result<Option<Mesh>> {
    Ok(Some(match sample {
        Sample::PresetBrowserFolderTiles => symbol(folder_tiles()?)?,
        Sample::PresetBrowserParentFolder => symbol(parent_folder()?)?,
        _ => return Ok(None),
    }))
}

/// The convex, counter-clockwise `outline` pushed `d` outward: each edge
/// moves out along its normal and neighbouring edges meet again.
fn grown(outline: &[(f64, f64)], d: f64) -> Vec<(f64, f64)> {
    let n = outline.len();
    let edge = |i: usize| {
        let (x0, y0) = outline[i];
        let (x1, y1) = outline[(i + 1) % n];
        let dir = DVec3::new(x1 - x0, y1 - y0, 0.).normalize();
        let normal = DVec3::new(dir.y, -dir.x, 0.);
        (DVec3::new(x0, y0, 0.) + normal * d, dir)
    };
    (0..n)
        .map(|i| {
            let (p0, d0) = edge((i + n - 1) % n);
            let (p1, d1) = edge(i);
            // Where line p0 + s*d0 meets line p1 + t*d1.
            let cross = d0.x * d1.y - d0.y * d1.x;
            let w = p1 - p0;
            let s = (w.x * d1.y - w.y * d1.x) / cross;
            let at = p0 + d0 * s;
            (at.x, at.y)
        })
        .collect()
}

/// A piece `PLATE_DEPTH` thick at height `z`, with its Ink border behind.
fn bordered(outline: &[(f64, f64)], z: f64, tag: &str) -> Result<Vec<Mesh>> {
    let piece = slab(outline, PLATE_DEPTH, tag)?;
    let backing = slab(&grown(outline, BORDER), PLATE_DEPTH, "Ink")?;
    Ok(vec![
        deformed(piece, move |v| v + DVec3::Z * z),
        deformed(backing, move |v| v - DVec3::Z * (BACKING_DROP - z)),
    ])
}

/// A rectangle's outline from its corners.
fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> [(f64, f64); 4] {
    [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}

/// A folder filling (x0, y0)-(x1, y1): a body with a tab on its top left,
/// `tab` of the height. The tab is the same shape as `tree-folder`'s.
fn folder(x0: f64, y0: f64, x1: f64, y1: f64, tab: f64, z: f64) -> Result<Vec<Mesh>> {
    let w = x1 - x0;
    let top = y1 - (y1 - y0) * tab;
    let mut parts = bordered(&rect(x0, y0, x1, top), z, FOLDER)?;
    parts.extend(bordered(
        &[
            (x0, top - 0.01),
            (x0 + w * 0.41, top - 0.01),
            (x0 + w * 0.48, y1),
            (x0, y1),
        ],
        z - 0.01,
        FOLDER,
    )?);
    Ok(parts)
}

/// Folder Tiles: a 2x2 grid of Clay tiles, the top-left one a folder.
fn folder_tiles() -> Result<Vec<Mesh>> {
    /// Half a tile and the gap between tiles.
    const HALF: f64 = 0.29;
    const GAP: f64 = 0.12;
    let c = HALF + GAP * 0.5;
    let mut parts = folder(-c - HALF, c - HALF, -c + HALF, c + HALF, 0.2, 0.)?;
    for (cx, cy) in [(c, c), (-c, -c), (c, -c)] {
        parts.extend(bordered(
            &rect(cx - HALF, cy - HALF, cx + HALF, cy + HALF),
            0.,
            CLAY,
        )?);
    }
    Ok(parts)
}

/// "(parent)": a big folder, as `tree-folder`, with an up arrow on its
/// front.
fn parent_folder() -> Result<Vec<Mesh>> {
    let mut parts = folder(-0.66, -0.52, 0.66, 0.52, 0.17, 0.)?;
    // The arrow stands proud of the folder's front face.
    let z = PLATE_DEPTH;
    let (cx, base, tip) = (0., -0.38, 0.26);
    let head = 0.24;
    parts.extend(bordered(
        &rect(cx - 0.08, base, cx + 0.08, tip - head + 0.02),
        z,
        ARROW,
    )?);
    parts.extend(bordered(
        &[(cx - 0.24, tip - head), (cx + 0.24, tip - head), (cx, tip)],
        z,
        ARROW,
    )?);
    Ok(parts)
}
