//! Which running copy of the app owns which recovery journals.
//!
//! Every copy of Operandi on one data folder used to write its unsaved
//! work to the same `recovery.opscene`. A second copy starting up then
//! offered to "recover" the first copy's live work (and Discard deleted
//! it), and a copy whose scene went clean deleted the file the other copy
//! relied on (multi-instance check, 2026-12-04).
//!
//! Now each running copy claims a copy number by holding an exclusive lock
//! on `recovery-copy<k>.lock` in the data folder for its whole run. The OS
//! drops the lock when the process quits or crashes, so a lock that can be
//! taken means that copy is gone. Copy 1 keeps the old journal names
//! (`recovery.opscene`, `recovery-<slot>.opscene`), so journals left by an
//! older build are still found; copy k writes `recovery-copy<k>.opscene`
//! and `recovery-copy<k>-<slot>.opscene`. A starting copy only offers the
//! journals of copies whose lock it can take (its own number included).
use std::{
    fs::{File, OpenOptions},
    path::{Path, PathBuf},
};

/// How many copies may run at once on one data folder before the next one
/// falls back to sharing copy 1's journals (the old behaviour). Far more
/// than anyone runs; it only bounds the search for a free number.
const MAX_COPIES: u32 = 64;

/// The first copy's journal for slot 1, as before copies had numbers.
const FIRST_JOURNAL: &str = "recovery.opscene";
const PREFIX: &str = "recovery";
const EXTENSION: &str = ".opscene";
const COPY_TAG: &str = "copy";

/// This run's copy number and the locks that prove it (its own, plus any
/// dead copy's whose journals it took over at launch).
#[derive(Debug, Default)]
pub(crate) struct RecoveryOwner {
    /// 0 until `claim` (treated as copy 1, as before).
    copy: u32,
    locks: Vec<(u32, File)>,
}

impl RecoveryOwner {
    /// This run's copy number (1 when no lock could be taken).
    pub(crate) fn copy(&self) -> u32 {
        self.copy.max(1)
    }

    /// Claim the lowest free copy number in `data_root`. Does nothing when
    /// already claimed. When no lock can be taken (a folder without locks,
    /// every number busy) this run acts as copy 1, as before.
    pub(crate) fn claim(&mut self, data_root: &Path) {
        if self.copy != 0 {
            return;
        }
        self.copy = (1..=MAX_COPIES)
            .find(|&k| self.take(data_root, k))
            .unwrap_or(1);
    }

    /// Whether copy `k`'s journals are ours to offer: our own number, or a
    /// copy that isn't running (its lock is then taken and held, so a third
    /// copy starting now doesn't offer the same journals).
    pub(crate) fn may_recover(&mut self, data_root: &Path, k: u32) -> bool {
        k == self.copy() || self.locks.iter().any(|(n, _)| *n == k) || self.take(data_root, k)
    }

    fn take(&mut self, data_root: &Path, k: u32) -> bool {
        let Ok(file) = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(lock_path(data_root, k))
        else {
            return false;
        };
        if file.try_lock().is_err() {
            return false;
        }
        self.locks.push((k, file));
        true
    }
}

fn lock_path(data_root: &Path, k: u32) -> PathBuf {
    data_root.join(format!("{PREFIX}-{COPY_TAG}{k}.lock"))
}

/// Journal file name for `copy`'s scene `slot`.
pub(crate) fn journal_name(copy: u32, slot: u32) -> String {
    match (copy.max(1), slot.max(1)) {
        (1, 1) => FIRST_JOURNAL.into(),
        (1, slot) => format!("{PREFIX}-{slot}{EXTENSION}"),
        (copy, 1) => format!("{PREFIX}-{COPY_TAG}{copy}{EXTENSION}"),
        (copy, slot) => format!("{PREFIX}-{COPY_TAG}{copy}-{slot}{EXTENSION}"),
    }
}

/// The copy and slot of a journal file name, if it is one. Diagnostic
/// copies (`recovery-corrupt-…`) and anything else are not.
pub(crate) fn parse_journal_name(name: &str) -> Option<(u32, u32)> {
    let rest = name.strip_prefix(PREFIX)?.strip_suffix(EXTENSION)?;
    let number = |s: &str| {
        (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse::<u32>().ok())
            .flatten()
            .filter(|&n| n >= 1)
    };
    if rest.is_empty() {
        return Some((1, 1));
    }
    let rest = rest.strip_prefix('-')?;
    let Some(copied) = rest.strip_prefix(COPY_TAG) else {
        return number(rest).filter(|&slot| slot > 1).map(|slot| (1, slot));
    };
    let (copy, slot) = match copied.split_once('-') {
        Some((copy, slot)) => (number(copy)?, number(slot).filter(|&s| s > 1)?),
        None => (number(copied)?, 1),
    };
    (copy > 1).then_some((copy, slot))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn journal_names_round_trip_and_copy_one_keeps_the_old_names() {
        assert_eq!(journal_name(1, 1), "recovery.opscene");
        assert_eq!(journal_name(1, 3), "recovery-3.opscene");
        assert_eq!(journal_name(2, 1), "recovery-copy2.opscene");
        assert_eq!(journal_name(2, 4), "recovery-copy2-4.opscene");
        for copy in 1..4 {
            for slot in 1..4 {
                let name = journal_name(copy, slot);
                assert_eq!(parse_journal_name(&name), Some((copy, slot)), "{name}");
            }
        }
        for other in [
            "recovery-corrupt-123.opscene",
            "recovery-copy2-corrupt-123.opscene",
            "recovery-1.opscene",
            "recovery-copy1.opscene",
            "recovery-copy.opscene",
            "recovery-0.opscene",
            "recovery-copy2.lock",
            "scene.opscene",
        ] {
            assert_eq!(parse_journal_name(other), None, "{other}");
        }
    }

    #[test]
    fn a_running_copy_keeps_its_number_and_a_gone_one_frees_it() {
        let a = crate::Operandi::empty();
        let root = a.environment.paths().data_root();
        let mut first = RecoveryOwner::default();
        first.claim(root);
        let mut second = RecoveryOwner::default();
        second.claim(root);
        assert_eq!((first.copy(), second.copy()), (1, 2));
        assert!(!second.may_recover(root, 1), "copy 1 is still running");
        drop(first);
        assert!(second.may_recover(root, 1), "copy 1 quit or crashed");
        let mut third = RecoveryOwner::default();
        third.claim(root);
        assert_eq!(third.copy(), 3, "second now holds 1 and 2");
        assert!(!third.may_recover(root, 1), "already taken over");
    }
}
