//! Bake Deform Sequence: a deformed Gaussian Splats item written as one
//! 3DGS PLY per frame (`<name>.0001.ply` ...), so an animated capture can
//! go to a renderer that reads splat files (Octane, Blender add-ons,
//! SuperSplat).
//!
//! Follows GSplatKit's `gsplat.bakeSequence` (Leonard Billeke, MIT;
//! `lxserv/gsplat_deform.py`): per frame the scene is posed and evaluated
//! at that time, the item's proxy and deformers move the splats, and every
//! record its cleanup shows is written with its centre, axes and first
//! colour band moved (splat_item.rs `bake_from`). The source file is read
//! once and never changed; nothing in the scene changes, so there is no
//! undo step.
use crate::evaluate::{Purpose, evaluate};
use crate::splat_item::{bake_from, drive, read_source};
use crate::{Editor, Result};
use std::path::{Path, PathBuf};

/// Most frames one bake writes (a guard against a typo'd range).
pub const MAX_FRAMES: i64 = 100_000;

/// One written frame.
#[derive(Clone, Debug, PartialEq)]
pub struct BakedFrame {
    pub frame: i64,
    pub path: PathBuf,
    /// Splats written.
    pub kept: usize,
}

/// The file of `frame` for a sequence named like `base` (`walk.ply` gives
/// `walk.0012.ply`; frames below 0 as `walk.-0003.ply`).
pub fn frame_path(base: &Path, frame: i64) -> PathBuf {
    let stem = base
        .file_stem()
        .map_or_else(|| "splats".into(), |s| s.to_string_lossy().into_owned());
    let number = if frame < 0 {
        format!("-{:04}", -frame)
    } else {
        format!("{frame:04}")
    };
    base.with_file_name(format!("{stem}.{number}.ply"))
}

/// Writes Gaussian Splats `item` deformed at every frame from `first` to
/// `last` next to `base` ([`frame_path`]). `progress` is told each frame
/// before it is baked and stops the bake by returning false (the frames
/// written so far stay). The document is not changed.
pub fn bake_sequence(
    editor: &Editor,
    item: u64,
    first: i64,
    last: i64,
    base: &Path,
    mut progress: impl FnMut(i64) -> bool,
) -> Result<Vec<BakedFrame>> {
    if last < first {
        return Err("The last frame is before the first".into());
    }
    if last - first >= MAX_FRAMES {
        return Err(format!("A bake writes at most {MAX_FRAMES} frames"));
    }
    let splats = editor
        .scene
        .item(item)
        .and_then(|i| i.splats.as_deref())
        .ok_or("Select a Gaussian Splats item")?
        .clone();
    let source = std::path::Path::new(splats.file.trim());
    let bytes = read_source(&splats)?;
    let mut out = Vec::new();
    for frame in first..=last {
        if !progress(frame) {
            break;
        }
        let path = frame_path(base, frame);
        if path.as_path() == source {
            return Err("Bake to new files: the source capture stays as it is".into());
        }
        let time = editor.scene.time.rate.tick_of(frame);
        let posed = crate::animation::evaluate_at(&editor.scene, time);
        let shown = evaluate(
            &posed,
            &editor.mesh_stack,
            &editor.eval,
            time,
            Purpose::Final,
        );
        // The document posed at the frame is what the viewport shows then
        // (setting the time poses it), so the proxy's rest is read there.
        let drive = drive(&posed, &shown, &editor.mesh_stack, item, true)?.unwrap_or_default();
        let (data, kept) =
            bake_from(&splats, &bytes, &drive).map_err(|e| format!("Frame {frame}: {e}"))?;
        std::fs::write(&path, data).map_err(|e| format!("Can't write {}: {e}", path.display()))?;
        out.push(BakedFrame { frame, path, kept });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_are_numbered_next_to_the_base_name() {
        let base = Path::new("/out/walk.ply");
        assert_eq!(frame_path(base, 12), Path::new("/out/walk.0012.ply"));
        assert_eq!(frame_path(base, -3), Path::new("/out/walk.-0003.ply"));
        assert_eq!(frame_path(base, 12345), Path::new("/out/walk.12345.ply"));
    }
}
