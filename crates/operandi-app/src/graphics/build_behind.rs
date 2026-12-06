//! Work done behind the frames, one job at a time.
//!
//! A giant mesh's viewport geometry takes seconds to build (3.6 s for a
//! 20-million-triangle mesh on ten cores, 2026-12-06). Built inside a
//! frame, the whole app stood still that long: at the first picture, and
//! again whenever the mesh had to be built anew. Here the build runs on a
//! thread of its own; the frames go on (the mesh shows as it was, or as a
//! box) and take the result when it is there (gpu_scene.rs
//! `Resident::built_behind`).
//!
//! One job runs at a time: each build already uses every core, and two
//! at once would hold two meshes' lists in memory together.
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

/// How long a job may go unasked for (`Behind::poll`) before it is let
/// go (`Behind::keep_asked`). Its item is asked for in every frame that
/// draws it, a few times a second at the least while it builds, so a job
/// this long unasked belongs to an item the frames no longer build: it
/// was built another way meanwhile, or draws as a box to save memory.
/// Left in place it kept every other giant mesh waiting, as boxes, for
/// good (a tester's 47-million-triangle scene, 2026-12-06).
pub(crate) const UNASKED: Duration = Duration::from_secs(1);

/// The job running behind the frames, if any, and whose it is.
pub(crate) struct Behind<T> {
    job: Option<(u64, Receiver<T>)>,
    /// When the job's item last asked for it (`poll`), or it started.
    asked: Option<Instant>,
}

impl<T> Default for Behind<T> {
    fn default() -> Self {
        Self {
            job: None,
            asked: None,
        }
    }
}

/// Where item's job stands (`Behind::poll`).
pub(crate) enum Poll<T> {
    /// No job is the item's (another item's may be running).
    None,
    Building,
    Done(T),
    /// Its thread ended without a result (it panicked).
    Lost,
}

impl<T: Send + 'static> Behind<T> {
    /// Starts `work` for item `id` on a thread of its own. False when
    /// another job is running, or no thread could be started: nothing was
    /// started.
    pub fn start(&mut self, id: u64, work: impl FnOnce() -> T + Send + 'static) -> bool {
        if self.job.is_some() {
            return false;
        }
        let (send, result) = channel();
        let started = std::thread::Builder::new()
            .name("operandi mesh build".into())
            .spawn(move || {
                // (Nobody waiting any more is not an error.)
                let _ = send.send(work());
            })
            .is_ok();
        if started {
            self.job = Some((id, result));
            self.asked = Some(Instant::now());
        }
        started
    }

    /// Item `id`'s job: its result, once, when it is done.
    pub fn poll(&mut self, id: u64) -> Poll<T> {
        let Some((_, result)) = self.job.as_ref().filter(|(of, _)| *of == id) else {
            return Poll::None;
        };
        self.asked = Some(Instant::now());
        let poll = match result.try_recv() {
            Ok(done) => Poll::Done(done),
            Err(TryRecvError::Empty) => return Poll::Building,
            Err(TryRecvError::Disconnected) => Poll::Lost,
        };
        self.job = None;
        poll
    }

    /// Whether item `id`'s job is running (or done and not taken yet).
    pub fn has(&self, id: u64) -> bool {
        self.job.as_ref().is_some_and(|(of, _)| *of == id)
    }

    /// Whether a job is running (or done and not taken yet).
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    /// Lets the job go unless `wanted` says its item still wants it (its
    /// thread finishes and the result is dropped).
    pub fn keep(&mut self, wanted: impl Fn(u64) -> bool) {
        if self.job.as_ref().is_some_and(|(id, _)| !wanted(*id)) {
            self.job = None;
        }
    }
}

impl<T> Behind<T> {
    /// Lets the job go when its item hasn't asked for it for `unasked`
    /// (`UNASKED`): its thread finishes and the result is dropped, and
    /// the next item's job can start.
    pub fn keep_asked(&mut self, unasked: Duration) {
        if self.job.is_some() && self.asked.is_none_or(|at| at.elapsed() >= unasked) {
            self.job = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One job at a time; its result comes once, to its own item.
    #[test]
    fn a_job_runs_alone_and_gives_its_result_once() {
        let mut behind = Behind::default();
        let (go, wait) = channel::<()>();
        assert!(behind.start(7, move || {
            wait.recv().ok();
            42
        }));
        assert!(!behind.start(8, || 1), "a second job started");
        assert!(matches!(behind.poll(7), Poll::Building));
        assert!(matches!(behind.poll(8), Poll::None));
        go.send(()).unwrap();
        let done = loop {
            match behind.poll(7) {
                Poll::Building => std::thread::yield_now(),
                other => break other,
            }
        };
        assert!(matches!(done, Poll::Done(42)));
        assert!(matches!(behind.poll(7), Poll::None) && !behind.busy());
        // A job nobody wants is let go, and the next can start.
        assert!(behind.start(8, || 1));
        behind.keep(|id| id != 8);
        assert!(!behind.busy() && behind.start(9, || 2));
    }

    /// A job its item stops asking for is let go, so the next can start;
    /// one still asked for stays.
    #[test]
    fn a_job_nobody_asks_for_is_let_go() {
        let mut behind = Behind::default();
        let (_hold, wait) = channel::<()>();
        assert!(behind.start(7, move || {
            wait.recv().ok();
            1
        }));
        assert!(matches!(behind.poll(7), Poll::Building));
        behind.keep_asked(Duration::from_secs(3600));
        assert!(behind.busy(), "a job just asked for was let go");
        // Another item's asking doesn't count.
        assert!(matches!(behind.poll(8), Poll::None));
        behind.keep_asked(Duration::ZERO);
        assert!(!behind.busy() && behind.start(8, || 2));
    }

    /// A job whose thread panicked is lost, not waited for.
    #[test]
    fn a_job_that_panics_is_lost() {
        let mut behind = Behind::<u32>::default();
        assert!(behind.start(1, || panic!("a build that fails (expected in this test)")));
        let end = loop {
            match behind.poll(1) {
                Poll::Building => std::thread::yield_now(),
                other => break other,
            }
        };
        assert!(matches!(end, Poll::Lost));
    }
}
