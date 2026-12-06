//! Reading recovery journals at launch, and after Recover Scene's OK.
//!
//! A launch used to read every journal before its window showed, to offer
//! the scenes in them. The journal of a scene of tens of millions of
//! polygons is gigabytes: reading it took minutes and as much memory as
//! the scene, even when the answer was going to be Discard (a tester's
//! launches after a force-quit, 2026-12-05). So journals past
//! `RECOVERY_READ_MOST` are only found at launch; Recover Scene asks from
//! their size, and reads them off the frame once the answer is OK.

use crate::*;
use operandi_core::Scene;
use std::path::PathBuf;

/// The journals' bytes a launch reads before it asks. Up to this size a
/// read is a fraction of a second, and a journal that can't be read is
/// reported straight away, as before.
pub(crate) const RECOVERY_READ_MOST: u64 = 64 << 20;

/// A journal and the scene read from it, or why it couldn't be read.
pub(crate) type Journal = (PathBuf, operandi_core::Result<Scene>);

/// The journals' sizes added up, their mesh files included (a file that
/// can't be asked counts nothing).
pub(crate) fn bytes(paths: &[PathBuf]) -> u64 {
    paths
        .iter()
        .map(|path| operandi_core::journal_parts::bytes(path))
        .sum()
}

/// Reads each journal, in the order given.
pub(crate) fn read(paths: Vec<PathBuf>) -> Vec<Journal> {
    paths
        .into_iter()
        .map(|path| {
            let scene = operandi_core::journal_parts::load(&path);
            (path, scene)
        })
        .collect()
}

/// What the app keeps about journals it hasn't read (scenes.rs
/// `OpenScenes::recovery`).
#[derive(Default)]
pub(crate) struct Unread {
    /// Journals found at launch but too big to read before asking
    /// (`RECOVERY_READ_MOST`): Recover Scene's OK reads them, Discard
    /// deletes them unread.
    pub found: Vec<PathBuf>,
    /// Those journals being read after Recover Scene's OK.
    pub reading: Option<Reading>,
    /// How long the last background journal write took, in milliseconds,
    /// as its thread measured it (main.rs `JOURNAL_REST`).
    pub write_took: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

/// Journals being read on a thread of their own.
pub(crate) struct Reading {
    job: std::thread::JoinHandle<Vec<Journal>>,
    paths: Vec<PathBuf>,
    bytes: u64,
}

impl Reading {
    pub(crate) fn start(paths: Vec<PathBuf>) -> Self {
        let bytes = bytes(&paths);
        let reading = paths.clone();
        Self {
            job: std::thread::spawn(move || read(reading)),
            paths,
            bytes,
        }
    }

    pub(crate) fn finished(&self) -> bool {
        self.job.is_finished()
    }

    /// What was read. A read that stopped unexpectedly reports each
    /// journal as unread, so none is deleted.
    pub(crate) fn take(self) -> Vec<Journal> {
        let Self { job, paths, .. } = self;
        job.join().unwrap_or_else(|_| {
            paths
                .into_iter()
                .map(|path| (path, Err("the read stopped unexpectedly".into())))
                .collect()
        })
    }
}

impl Operandi {
    /// Recover Scene for journals not read yet: the question, asked from
    /// the journals' size, and the window shown while they are read after
    /// OK. Returns whether either is showing (it owns the input).
    pub(crate) fn recovery_unread_dialogs(&mut self, ctx: &Context) -> bool {
        self.recovery_read_done();
        if let Some(job) = &self.scenes.recovery.reading {
            // Nothing to cancel: the read can't be stopped half way, and
            // the journals stay on disk until the scenes are open.
            self.modal_owned_input = true;
            self.editor_owned_input = true;
            let size = operandi_core::persistence::size_text(job.bytes);
            crate::dialog_place::modal(ctx, Id::new("recovery reading")).show(ctx, |ui| {
                ui.set_max_width(500.);
                ui.heading("Recover Scene");
                ui.spinner();
                ui.label(format!("Reading the recovery journal ({size})…"));
            });
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            return true;
        }
        let found = &self.scenes.recovery.found;
        if found.is_empty() {
            return false;
        }
        let size = operandi_core::persistence::size_text(bytes(found));
        let journal = self.environment.paths().recovery();
        // The wording of the question for journals already read
        // (panels.rs `dialogs`), with the size: it says why OK takes a
        // while.
        let message = if found.len() == 1 {
            format!(
                "The recovery journal holds unsaved work ({size}). Recover it? Journal: {}",
                journal.display()
            )
        } else {
            format!(
                "Recovery journals hold {} unsaved scenes ({size}); OK opens each in its own \
                 tab. Journal: {}",
                found.len(),
                journal.display()
            )
        };
        // UIC-97 frame, as for journals already read: OK recovers, Discard
        // deletes the journals, Cancel (or Escape) keeps them for the next
        // launch (UIC-96).
        match self.show_confirm(ctx, "Recover Scene", &message, &["Discard"]) {
            form::Outcome::Ok => self.recover_unread(),
            form::Outcome::Extra(_) => self.discard_journals(),
            form::Outcome::Cancel => self.keep_journals(),
            form::Outcome::Open | form::Outcome::No => {}
        }
        true
    }
}
