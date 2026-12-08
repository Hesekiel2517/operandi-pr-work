//! Progress and Cancel of a kit import (docs/KITS.md, "Progress and
//! Cancel"). An addition to helper protocol 1 that older helpers and older
//! Operandi builds both ignore: while it works, a helper may print
//!
//! ```text
//! progress: <fraction 0..1> <what it's doing>
//! ```
//!
//! on stdout. Operandi reads stdout while the helper runs and shows the
//! newest line as a bar and a stage. A helper that prints none shows a
//! bar with no fraction. Cancel stops the helper (its whole process group
//! on macOS and Linux) and leaves the scene as it was.
use std::path::Path;
use std::process::Child;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// What a running import last said about itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportProgress {
    /// 0..=1, or `None` while the helper hasn't said.
    pub fraction: Option<f32>,
    /// The stage, as the helper wrote it ("Meshing part 3 of 14").
    pub text: String,
}

/// Shared between the thread running an import and the window showing
/// it: the progress the helper reports, and the person's Cancel.
#[derive(Debug, Default)]
pub struct ImportWatch {
    progress: Mutex<ImportProgress>,
    cancel: AtomicBool,
}

impl ImportWatch {
    pub fn new() -> Self {
        Self::default()
    }

    /// The newest progress.
    pub fn progress(&self) -> ImportProgress {
        self.progress.lock().map(|p| p.clone()).unwrap_or_default()
    }

    /// Ask the import to stop; it stops within a moment and fails with
    /// "canceled".
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Release);
    }

    pub fn is_canceled(&self) -> bool {
        self.cancel.load(Ordering::Acquire)
    }

    pub(crate) fn set(&self, progress: ImportProgress) {
        if let Ok(mut p) = self.progress.lock() {
            *p = progress;
        }
    }
}

/// A built-in import running behind the same progress window reports
/// to the watch too (interchange/import_steps.rs).
impl crate::interchange::Progress for ImportWatch {
    fn report(&self, fraction: f32, text: &str) {
        self.set(ImportProgress {
            fraction: Some(fraction),
            text: text.to_owned(),
        });
    }
    fn canceled(&self) -> bool {
        self.is_canceled()
    }
}

/// The progress a stdout line reports, if it is a progress line. The
/// fraction is clamped to 0..=1; a line whose fraction isn't a number is
/// not a progress line (it's ignored, like any other stdout line).
pub fn parse_progress_line(line: &str) -> Option<ImportProgress> {
    let rest = line.strip_prefix("progress:")?.trim();
    let (number, text) = match rest.split_once(char::is_whitespace) {
        Some((n, t)) => (n, t.trim()),
        None => (rest, ""),
    };
    let fraction: f32 = number.parse().ok().filter(|f: &f32| f.is_finite())?;
    Some(ImportProgress {
        fraction: Some(fraction.clamp(0.0, 1.0)),
        text: text.to_owned(),
    })
}

/// Reads the lines a helper has added to its stdout file since the last
/// call; an unfinished last line waits for the next call.
#[derive(Debug, Default)]
pub(crate) struct OutputTail {
    read: usize,
    partial: String,
}

impl OutputTail {
    pub(crate) fn new_lines(&mut self, path: &Path) -> Vec<String> {
        use std::io::{Read, Seek, SeekFrom};
        let mut bytes = Vec::new();
        let read = std::fs::File::open(path).and_then(|mut f| {
            f.seek(SeekFrom::Start(self.read as u64))?;
            f.read_to_end(&mut bytes)
        });
        if read.is_err() || bytes.is_empty() {
            return Vec::new();
        }
        self.partial.push_str(&String::from_utf8_lossy(&bytes));
        self.read += bytes.len();
        let mut lines: Vec<String> = self.partial.split('\n').map(str::to_owned).collect();
        self.partial = lines.pop().unwrap_or_default();
        lines
    }
}

/// Passes the newest progress line among `lines` to `watch`.
pub(crate) fn report(watch: &ImportWatch, lines: &[String]) {
    if let Some(p) = lines.iter().rev().find_map(|l| parse_progress_line(l)) {
        watch.set(p);
    }
}

/// How long a helper gets to finish after being asked to stop.
#[cfg(unix)]
const GRACE: std::time::Duration = std::time::Duration::from_secs(2);

/// Stops a helper: SIGTERM to its process group (its own worker
/// processes go too), then SIGKILL if it's still there after a moment.
/// Elsewhere it's killed at once.
pub(crate) fn stop(child: &mut Child) {
    #[cfg(unix)]
    {
        use std::time::{Duration, Instant};
        signal_group("-TERM", child.id());
        let asked = Instant::now();
        while asked.elapsed() < GRACE {
            if let Ok(Some(_)) = child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        signal_group("-KILL", child.id());
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Sends `signal` to the process group `leader` leads. The helper was
/// started as the leader of its own group, so the negative id names the
/// group. `kill` is a POSIX utility; no unsafe code needed. The `--`
/// matters: without it procps-ng's `kill` (Linux) reads `-<id>` as an
/// option, signals nothing and still exits 0, so the helper's workers
/// outlived Cancel there.
#[cfg(unix)]
fn signal_group(signal: &str, leader: u32) {
    let _ = std::process::Command::new("kill")
        .args([signal, "--", &format!("-{leader}")])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_lines_are_parsed_and_clamped() {
        let p = parse_progress_line("progress: 0.5 Meshing part 3 of 14").unwrap();
        assert_eq!(p.fraction, Some(0.5));
        assert_eq!(p.text, "Meshing part 3 of 14");
        assert_eq!(parse_progress_line("progress:1").unwrap().text, "");
        assert_eq!(
            parse_progress_line("progress: 7 x").unwrap().fraction,
            Some(1.0)
        );
        assert_eq!(
            parse_progress_line("progress: -1 x").unwrap().fraction,
            Some(0.0)
        );
        assert!(parse_progress_line("progress: soon").is_none());
        assert!(parse_progress_line("progress: NaN x").is_none());
        assert!(parse_progress_line("note: progress: 0.5").is_none());
    }

    #[test]
    fn the_tail_returns_whole_lines_only_once() {
        let dir = std::env::temp_dir().join(format!("operandi-tail-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("out.txt");
        std::fs::write(&file, "progress: 0.1 a\nprogress: 0.2 b\nprogr").unwrap();
        let mut tail = OutputTail::default();
        assert_eq!(
            tail.new_lines(&file),
            ["progress: 0.1 a", "progress: 0.2 b"]
        );
        std::fs::write(&file, "progress: 0.1 a\nprogress: 0.2 b\nprogress: 0.3 c\n").unwrap();
        assert_eq!(tail.new_lines(&file), ["progress: 0.3 c"]);
        assert!(tail.new_lines(&file).is_empty());
        let watch = ImportWatch::new();
        report(
            &watch,
            &[
                "note: x".into(),
                "progress: 0.4 d".into(),
                "progress: 0.6 e".into(),
            ],
        );
        assert_eq!(watch.progress().fraction, Some(0.6));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
