//! Keeping kit pictures from taking the app down (issue #239).
//!
//! A kit view or `[[panel.image]]` shows a picture file that another
//! program writes (a renderer's last frame). Two things protect the app:
//!
//! - [`fit_texture_limit`]: a picture larger than the graphics card's
//!   biggest texture is scaled down, keeping its shape, before upload.
//!   Kit views work in picture fractions, so picks and regions still land
//!   on the right spot.
//! - The start-up guard: before a picture is uploaded its path and file
//!   time go in a marker file in the data folder, and the marker goes once
//!   two more frames have drawn. A marker found at start means that
//!   picture took the app down last time (the layout reopens its view, so
//!   it would again on every start): it isn't loaded, and the view says
//!   why, until the file changes (the renderer writes a new frame).

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

/// The marker file's path and, while a picture is uploading, the pass
/// that loaded it (the marker goes once later passes have drawn).
#[derive(Default)]
struct Guard {
    marker: Option<PathBuf>,
    pending_since: Option<u64>,
    /// The picture that was loading when the app last stopped, and its
    /// file time then.
    skipped: Option<(PathBuf, Option<u128>)>,
}

static GUARD: Mutex<Guard> = Mutex::new(Guard {
    marker: None,
    pending_since: None,
    skipped: None,
});

/// The marker file's name in the data folder.
const MARKER: &str = "kit-picture-loading.txt";

fn guard() -> std::sync::MutexGuard<'static, Guard> {
    GUARD.lock().unwrap_or_else(|e| e.into_inner())
}

/// A file time as whole nanoseconds since 1970, for the marker.
fn stamp(time: Option<SystemTime>) -> Option<u128> {
    time?
        .duration_since(SystemTime::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_nanos())
}

impl Guard {
    fn start(&mut self, data_root: &Path) {
        let marker = data_root.join(MARKER);
        self.skipped = std::fs::read_to_string(&marker).ok().and_then(|text| {
            let mut lines = text.lines();
            let path = PathBuf::from(lines.next()?);
            let time = lines.next().and_then(|t| t.trim().parse().ok());
            Some((path, time))
        });
        if let Some((path, _)) = &self.skipped {
            crate::log_ring::log_line!(
                "Operandi stopped while showing the kit picture {}; it stays hidden until the file changes",
                path.display()
            );
        }
        let _ = std::fs::remove_file(&marker);
        self.marker = Some(marker);
        self.pending_since = None;
    }

    fn blocked(&mut self, path: &Path, modified: Option<SystemTime>) -> Option<String> {
        let (skipped, time) = self.skipped.as_ref()?;
        if skipped != path {
            return None;
        }
        if *time != stamp(modified) {
            self.skipped = None;
            return None;
        }
        Some(format!(
            "This picture stopped Operandi last time it was shown, so it's hidden until {} changes.",
            path.display()
        ))
    }

    fn loading(&mut self, path: &Path, modified: Option<SystemTime>, pass: u64) {
        let Some(marker) = &self.marker else {
            return;
        };
        let time = stamp(modified).map(|t| t.to_string()).unwrap_or_default();
        if std::fs::write(marker, format!("{}\n{time}\n", path.display())).is_ok() {
            self.pending_since = Some(pass);
        }
    }

    fn settle(&mut self, pass: u64) {
        if let Some(since) = self.pending_since
            && pass >= since + 2
        {
            if let Some(marker) = &self.marker {
                let _ = std::fs::remove_file(marker);
            }
            self.pending_since = None;
        }
    }
}

/// Start the guard (once, at launch): read what the last run left behind.
pub(crate) fn start_guard(data_root: &Path) {
    guard().start(data_root);
}

/// Why `path` isn't loaded: it took the app down last time and hasn't
/// changed since. A changed file clears it.
pub(crate) fn blocked(path: &Path, modified: Option<SystemTime>) -> Option<String> {
    guard().blocked(path, modified)
}

/// About to upload `path` in pass `pass`: write the marker.
pub(crate) fn loading(path: &Path, modified: Option<SystemTime>, pass: u64) {
    guard().loading(path, modified, pass);
}

/// Called each pass a picture is drawn: once two passes have gone by since
/// the upload, it worked, so the marker goes.
pub(crate) fn settle(pass: u64) {
    guard().settle(pass);
}

/// `picture` scaled down so neither side is over `max_side` pixels,
/// keeping its shape; unchanged when it already fits.
pub(crate) fn fit_texture_limit(picture: image::RgbaImage, max_side: usize) -> image::RgbaImage {
    let max_side = max_side.max(1) as u32;
    let (w, h) = picture.dimensions();
    if w <= max_side && h <= max_side {
        return picture;
    }
    let scale = max_side as f64 / w.max(h) as f64;
    let nw = ((w as f64 * scale).round() as u32).clamp(1, max_side);
    let nh = ((h as f64 * scale).round() as u32).clamp(1, max_side);
    image::imageops::resize(&picture, nw, nh, image::imageops::FilterType::Triangle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_over_the_texture_limit_is_scaled_down_keeping_its_shape() {
        // The report's frame: taller than 8192.
        let tall = image::RgbaImage::new(4000, 8449);
        let fitted = fit_texture_limit(tall, 8192);
        assert_eq!(fitted.height(), 8192);
        assert_eq!(fitted.width(), 3878, "4000 * 8192 / 8449, rounded");
        let wide = image::RgbaImage::new(300, 20);
        let fitted = fit_texture_limit(wide, 100);
        assert_eq!(fitted.dimensions(), (100, 7));
    }

    #[test]
    fn a_picture_that_fits_is_left_alone() {
        let small = image::RgbaImage::from_pixel(64, 32, image::Rgba([1, 2, 3, 255]));
        let fitted = fit_texture_limit(small.clone(), 8192);
        assert_eq!(fitted, small);
    }

    /// A picture that was uploading when the app stopped stays hidden on
    /// the next start until its file changes; one that drew is forgotten.
    #[test]
    fn a_picture_that_took_the_app_down_waits_for_a_new_file() {
        let root = std::env::temp_dir().join(format!("kit-picture-guard-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let frame = root.join("frame.png");
        let time = Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000));
        let later = Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(2_000));

        // First run: the upload starts, then the app stops (no settle).
        let mut run = Guard::default();
        run.start(&root);
        assert_eq!(run.blocked(&frame, time), None, "nothing left from before");
        run.loading(&frame, time, 5);
        assert!(root.join(MARKER).exists());

        // Next start: the same file is held back...
        let mut next = Guard::default();
        next.start(&root);
        assert!(!root.join(MARKER).exists(), "the marker is read once");
        assert!(next.blocked(&frame, time).is_some());
        assert_eq!(next.blocked(&root.join("other.png"), time), None);
        // ...until the renderer writes a new frame.
        assert_eq!(next.blocked(&frame, later), None);
        assert_eq!(next.blocked(&frame, time), None, "cleared for good");

        // An upload that drew two more passes takes its marker away.
        next.loading(&frame, later, 10);
        next.settle(11);
        assert!(root.join(MARKER).exists(), "one pass isn't proof yet");
        next.settle(12);
        assert!(!root.join(MARKER).exists());
        let mut third = Guard::default();
        third.start(&root);
        assert_eq!(third.blocked(&frame, later), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_thin_strip_keeps_at_least_one_pixel() {
        let strip = image::RgbaImage::new(20000, 1);
        assert_eq!(fit_texture_limit(strip, 8192).dimensions(), (8192, 1));
    }
}
