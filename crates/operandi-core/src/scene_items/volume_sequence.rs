//! VDB Volume sequences: a file whose name ends in a frame number
//! (`smoke.0042.vdb`, `fire_17.vdb`) is one frame of a cache, and with
//! Sequence on the volume shows the frame at the scene's current frame
//! plus Frame Offset. Frames past either end of the cache hold the first
//! or last one.
//!
//! Follows VDBKit's sequence handling (Leonard Billeke, MIT;
//! `vdb_commands.py` `split_sequence` / `scan_sequence`, `vdb_render.hpp`
//! `detectSequence`), rewritten in Rust. In the kit the Frame channel is
//! tied to the timeline by an expression (`vdb.linkFrame`); here the
//! volume reads the scene's current frame directly, so there is nothing
//! to link.
use crate::volume::{Volume, VolumeSource};

/// Frames looked for on either side of the picked one when the cache's
/// range is worked out (the kit's bound).
const MAX_SCAN: i64 = 10_000;

/// A numbered file name split around its frame number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SequenceName {
    /// Everything before the number, folder included.
    pub prefix: String,
    /// How many digits the number has (zero padding).
    pub digits: usize,
    /// Everything after the number, extension included.
    pub suffix: String,
    /// The number in the name.
    pub number: i64,
}

impl SequenceName {
    /// `path` split at the last run of digits in its file stem, or `None`
    /// when the stem has no number.
    pub fn split(path: &str) -> Option<Self> {
        let path = path.trim();
        let name_start = path.rfind(['/', '\\']).map_or(0, |i| i + 1);
        let name = &path[name_start..];
        let stem_len = match name.rfind('.') {
            Some(dot) if dot > 0 => dot,
            _ => name.len(),
        };
        let stem = &name[..stem_len];
        let end = stem.rfind(|c: char| c.is_ascii_digit())? + 1;
        let start = stem[..end]
            .rfind(|c: char| !c.is_ascii_digit())
            .map_or(0, |i| i + 1);
        let digits = &stem[start..end];
        if digits.len() > 12 {
            return None;
        }
        Some(Self {
            prefix: path[..name_start + start].to_owned(),
            digits: digits.len(),
            suffix: path[name_start + end..].to_owned(),
            number: digits.parse().ok()?,
        })
    }

    /// The file of frame `n` (negative frames have no file name; they are
    /// clamped by the caller).
    pub fn frame_path(&self, n: i64) -> String {
        format!(
            "{}{:0width$}{}",
            self.prefix,
            n.max(0),
            self.suffix,
            width = self.digits
        )
    }

    /// Same cache, whatever frame: the name with the number left out.
    pub fn key(&self) -> String {
        format!("{}#{}#{}", self.prefix, self.digits, self.suffix)
    }

    /// The first and last frame on disk around the named one, if the named
    /// one exists. Gaps end the run, as in the kit.
    pub fn scan(&self) -> Option<(i64, i64)> {
        let exists = |n: i64| std::path::Path::new(&self.frame_path(n)).is_file();
        if !exists(self.number) {
            return None;
        }
        let (mut first, mut last) = (self.number, self.number);
        while first > 0 && self.number - first < MAX_SCAN && exists(first - 1) {
            first -= 1;
        }
        while last - self.number < MAX_SCAN && exists(last + 1) {
            last += 1;
        }
        Some((first, last))
    }
}

impl Volume {
    /// The file shown at scene frame `frame`: the picked file, or with
    /// Sequence on, the cache's frame `frame + Frame Offset` held at the
    /// ends of `range` (the frames on disk, from [`SequenceName::scan`]).
    pub fn file_at(&self, frame: i64, range: Option<(i64, i64)>) -> String {
        if !self.sequence {
            return self.file.clone();
        }
        let Some(name) = SequenceName::split(&self.file) else {
            return self.file.clone();
        };
        let mut n = frame.saturating_add(self.frame_offset);
        if let Some((first, last)) = range {
            n = n.clamp(first, last);
        }
        name.frame_path(n)
    }

    /// What reading the shown frame depends on ([`Volume::source_key`]
    /// with [`Volume::file_at`]'s file).
    pub fn source_key_at(&self, frame: i64, range: Option<(i64, i64)>) -> VolumeSource {
        VolumeSource {
            file: self.file_at(frame, range),
            ..self.source_key()
        }
    }

    /// Whether this volume plays a sequence (Sequence on and a number in
    /// the file name).
    pub fn plays_sequence(&self) -> bool {
        self.sequence && SequenceName::split(&self.file).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_split_at_the_last_number_of_the_stem() {
        let s = SequenceName::split("/caches/v2/smoke.0042.vdb").unwrap();
        assert_eq!(s.prefix, "/caches/v2/smoke.");
        assert_eq!((s.digits, s.number), (4, 42));
        assert_eq!(s.suffix, ".vdb");
        assert_eq!(s.frame_path(7), "/caches/v2/smoke.0007.vdb");
        assert_eq!(s.frame_path(12345), "/caches/v2/smoke.12345.vdb");
        let t = SequenceName::split("C:\\fx\\fire_17_v1.vdb").unwrap();
        assert_eq!((t.prefix.as_str(), t.number), ("C:\\fx\\fire_17_v", 1));
        assert!(SequenceName::split("/caches/2024/smoke.vdb").is_none());
        assert!(SequenceName::split("").is_none());
    }

    #[test]
    fn a_sequence_follows_the_frame_and_holds_its_ends() {
        let v = Volume {
            file: "/c/smoke.0010.vdb".into(),
            sequence: true,
            frame_offset: 5,
            ..Volume::default()
        };
        assert_eq!(v.file_at(0, None), "/c/smoke.0005.vdb");
        assert_eq!(v.file_at(0, Some((10, 20))), "/c/smoke.0010.vdb");
        assert_eq!(v.file_at(100, Some((10, 20))), "/c/smoke.0020.vdb");
        assert_eq!(v.file_at(-50, None), "/c/smoke.0000.vdb");
        let off = Volume {
            sequence: false,
            ..v.clone()
        };
        assert_eq!(off.file_at(3, Some((10, 20))), "/c/smoke.0010.vdb");
    }

    #[test]
    fn scanning_finds_the_run_on_disk() {
        let dir = std::env::temp_dir().join(format!("operandi-vdbseq-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for n in [3, 4, 5, 6, 9] {
            std::fs::write(dir.join(format!("s_{n:03}.vdb")), b"x").unwrap();
        }
        let picked = dir.join("s_005.vdb");
        let name = SequenceName::split(&picked.to_string_lossy()).unwrap();
        assert_eq!(name.scan(), Some((3, 6)));
        let missing = SequenceName::split(&dir.join("s_007.vdb").to_string_lossy()).unwrap();
        assert_eq!(missing.scan(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
