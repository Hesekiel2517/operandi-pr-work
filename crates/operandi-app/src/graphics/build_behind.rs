//! Work done behind the frames.
//!
//! A giant mesh's viewport geometry takes seconds to build (3.6 s for a
//! 20-million-triangle mesh on ten cores, 2026-12-06). Built inside a
//! frame, the whole app stood still that long: at the first picture, and
//! again whenever the mesh had to be built anew. Here the build runs on a
//! thread of its own; the frames go on (the mesh shows as it was, or as a
//! box) and take the result when it is there (gpu_scene.rs
//! `Resident::built_behind`).
//!
//! A giant job runs alone: its build already uses every core, and two
//! at once would hold two meshes' lists in memory together. Smaller ones
//! run side by side while their sizes together stay under `FLIGHT`
//! (and their number under `JOBS`): a many-part model's change of colour
//! builds hundreds of middle-sized parts again, and one at a time each
//! waited for a frame to take the one before it (a tester's
//! 47-million-triangle scene took 24 seconds to show a new Base Material
//! colour, 2026-12-06).
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

/// The most work in flight at once (started and not taken yet), in the
/// unit `start` is given sizes in (polygons, for the viewport's meshes):
/// a job starts beside others only while the sum stays under it. Twice
/// the size a mesh is built behind the frames from (gpu_scene.rs
/// `BEHIND_POLYGONS`): a frame takes every job that is done and sends
/// its lists to the graphics card, and with 4 million in flight those
/// frames took 0.8 to 1 second each on a 47-million-triangle model
/// (2026-12-07).
pub(crate) const FLIGHT: usize = 1_000_000;

/// The most jobs in flight at once: each has a thread of its own until a
/// frame takes its result.
pub(crate) const JOBS: usize = 8;

/// How long a job may go unasked for (`Behind::poll`) before it is let
/// go (`Behind::keep_asked`). Its item is asked for in every frame that
/// draws it, a few times a second at the least while it builds, so a job
/// this long unasked belongs to an item the frames no longer build: it
/// was built another way meanwhile, or draws as a box to save memory.
/// Left in place it kept every other giant mesh waiting, as boxes, for
/// good (a tester's 47-million-triangle scene, 2026-12-06).
pub(crate) const UNASKED: Duration = Duration::from_secs(1);

/// One job behind the frames.
struct Job<T> {
    /// Whose it is.
    id: u64,
    result: Receiver<T>,
    /// Its size (`FLIGHT`).
    size: usize,
    /// When its item last asked for it (`poll`), or it started.
    asked: Instant,
    /// The round (`Behind::round`) it was last asked for in.
    asked_round: u64,
    /// Set by its thread when the work has ended.
    ended: Ended,
}

/// Set by a job's thread when its work has ended.
type Ended = std::sync::Arc<std::sync::atomic::AtomicBool>;

/// How many rounds (`Behind::keep_asked`, once a frame) a job must have
/// gone unasked before it is let go, besides `UNASKED`: one whole frame
/// that walked the items without asking for it. Time alone let go of
/// every job whenever one frame took longer than `UNASKED`; their threads
/// worked on, the next frame started them all again, and a
/// 47-million-triangle model's change of every colour held 170 GB and
/// never finished (2026-12-07).
const UNASKED_ROUNDS: u64 = 2;

/// The jobs running behind the frames (or done and not taken yet).
pub(crate) struct Behind<T> {
    jobs: Vec<Job<T>>,
    /// Counts `keep_asked` calls: one a frame.
    round: u64,
    /// Jobs let go whose threads may still be working (`JOBS` at the
    /// most: no job starts past that).
    let_go: Vec<Ended>,
}

impl<T> Default for Behind<T> {
    fn default() -> Self {
        Self {
            jobs: Vec::new(),
            round: 0,
            let_go: Vec::new(),
        }
    }
}

/// Where item's job stands (`Behind::poll`).
pub(crate) enum Poll<T> {
    /// No job is the item's (other items' may be running).
    None,
    Building,
    Done(T),
    /// Its thread ended without a result (it panicked).
    Lost,
}

impl<T: Send + 'static> Behind<T> {
    /// Starts `work` of `size` for item `id` on a thread of its own.
    /// False when nothing was started: the item has a job already, the
    /// jobs in flight leave no room for this one (`FLIGHT`, `JOBS`; a
    /// job of any size starts when none is in flight), or no thread
    /// could be started.
    pub fn start(
        &mut self,
        id: u64,
        size: usize,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> bool {
        let flight: usize = self.jobs.iter().map(|j| j.size).sum();
        let room = self.jobs.is_empty()
            || (self.jobs.len() < JOBS && flight.saturating_add(size) <= FLIGHT);
        self.let_go.retain(|ended| !ended.load(Ordering::Relaxed));
        if !room || self.let_go.len() >= JOBS || self.jobs.iter().any(|j| j.id == id) {
            return false;
        }
        let (send, result) = channel();
        let ended = Ended::default();
        let end = ended.clone();
        let started = std::thread::Builder::new()
            .name("operandi mesh build".into())
            .spawn(move || {
                // (Nobody waiting any more is not an error.)
                let _ = send.send(work());
                end.store(true, Ordering::Relaxed);
            })
            .is_ok();
        if started {
            self.jobs.push(Job {
                id,
                result,
                size,
                asked: Instant::now(),
                asked_round: self.round,
                ended,
            });
        }
        started
    }

    /// Item `id`'s job: its result, once, when it is done.
    pub fn poll(&mut self, id: u64) -> Poll<T> {
        let Some(at) = self.jobs.iter().position(|j| j.id == id) else {
            return Poll::None;
        };
        self.jobs[at].asked = Instant::now();
        self.jobs[at].asked_round = self.round;
        let poll = match self.jobs[at].result.try_recv() {
            Ok(done) => Poll::Done(done),
            Err(TryRecvError::Empty) => return Poll::Building,
            Err(TryRecvError::Disconnected) => Poll::Lost,
        };
        self.jobs.swap_remove(at);
        poll
    }

    /// Whether item `id`'s job is running (or done and not taken yet).
    pub fn has(&self, id: u64) -> bool {
        self.jobs.iter().any(|j| j.id == id)
    }

    /// Whether a job is running (or done and not taken yet).
    pub fn busy(&self) -> bool {
        !self.jobs.is_empty()
    }

    /// Lets every job go whose item `wanted` says no longer wants it
    /// (its thread finishes and the result is dropped).
    pub fn keep(&mut self, wanted: impl Fn(u64) -> bool) {
        self.keep_jobs(|j| wanted(j.id));
    }
}

impl<T> Behind<T> {
    /// Lets every job go whose item hasn't asked for it for `unasked`
    /// (`UNASKED`): its thread finishes and the result is dropped, and
    /// the next item's job can start.
    ///
    /// Call once a frame, before the items are walked: a job is let go
    /// only when a whole frame has also passed without its item asking
    /// (`UNASKED_ROUNDS`), however long the frames take.
    pub fn keep_asked(&mut self, unasked: Duration) {
        self.round += 1;
        let round = self.round;
        self.keep_jobs(|j| j.asked.elapsed() < unasked || round - j.asked_round < UNASKED_ROUNDS);
    }

    /// Keeps the jobs `keep` says to; the others are let go, their
    /// threads remembered while they work on (`let_go`).
    fn keep_jobs(&mut self, keep: impl Fn(&Job<T>) -> bool) {
        let let_go = &mut self.let_go;
        self.jobs.retain(|j| {
            let kept = keep(j);
            if !kept && !j.ended.load(Ordering::Relaxed) {
                let_go.push(j.ended.clone());
            }
            kept
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A giant job runs alone; its result comes once, to its own item.
    #[test]
    fn a_job_runs_alone_and_gives_its_result_once() {
        let mut behind = Behind::default();
        let (go, wait) = channel::<()>();
        assert!(behind.start(7, FLIGHT, move || {
            wait.recv().ok();
            42
        }));
        assert!(
            !behind.start(8, 1, || 1),
            "a job started beside a giant one"
        );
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
        assert!(behind.start(8, FLIGHT, || 1));
        behind.keep(|id| id != 8);
        assert!(!behind.busy() && behind.start(9, FLIGHT, || 2));
    }

    /// A job its item stops asking for is let go, so the next can start;
    /// one still asked for stays.
    #[test]
    fn a_job_nobody_asks_for_is_let_go() {
        let mut behind = Behind::default();
        let (_hold, wait) = channel::<()>();
        assert!(behind.start(7, FLIGHT, move || {
            wait.recv().ok();
            1
        }));
        assert!(matches!(behind.poll(7), Poll::Building));
        behind.keep_asked(Duration::from_secs(3600));
        assert!(behind.busy(), "a job just asked for was let go");
        // Another item's asking doesn't count.
        assert!(matches!(behind.poll(8), Poll::None));
        behind.keep_asked(Duration::ZERO);
        assert!(!behind.busy() && behind.start(8, FLIGHT, || 2));
    }

    /// A job whose thread panicked is lost, not waited for.
    #[test]
    fn a_job_that_panics_is_lost() {
        let mut behind = Behind::<u32>::default();
        assert!(behind.start(1, 1, || panic!(
            "a build that fails (expected in this test)"
        )));
        let end = loop {
            match behind.poll(1) {
                Poll::Building => std::thread::yield_now(),
                other => break other,
            }
        };
        assert!(matches!(end, Poll::Lost));
    }

    /// Smaller jobs run side by side while their sizes fit (`FLIGHT`),
    /// each item's result its own; one item never has two.
    #[test]
    fn small_jobs_run_side_by_side_while_they_fit() {
        let mut behind = Behind::default();
        let (go, wait) = channel::<()>();
        let half = FLIGHT / 2;
        assert!(behind.start(1, half, move || {
            wait.recv().ok();
            10
        }));
        assert!(
            behind.start(2, half, || 20),
            "no second job beside the first"
        );
        assert!(!behind.start(2, 1, || 21), "an item got a second job");
        assert!(
            !behind.start(3, 1, || 30),
            "a job started past the most in flight"
        );
        let second = loop {
            match behind.poll(2) {
                Poll::Building => std::thread::yield_now(),
                other => break other,
            }
        };
        assert!(matches!(second, Poll::Done(20)));
        assert!(matches!(behind.poll(1), Poll::Building));
        // Room again once a result is taken.
        assert!(behind.start(3, half, || 30));
        go.send(()).unwrap();
        let first = loop {
            match behind.poll(1) {
                Poll::Building => std::thread::yield_now(),
                other => break other,
            }
        };
        assert!(matches!(first, Poll::Done(10)) && behind.busy());
        // Never more than `JOBS`, however small.
        let mut many = Behind::default();
        let (_hold, wait) = channel::<()>();
        let wait = std::sync::Arc::new(std::sync::Mutex::new(wait));
        let started = (0..JOBS as u64 + 4)
            .filter(|&id| {
                let wait = wait.clone();
                many.start(id, 1, move || {
                    wait.lock().map(|w| w.recv().ok()).ok();
                    0
                })
            })
            .count();
        assert_eq!(started, JOBS);
    }

    /// A frame longer than `UNASKED` doesn't let go of jobs whose items
    /// asked for them in it; and jobs let go while their threads work on
    /// don't pile up past `JOBS`.
    #[test]
    fn a_slow_frame_does_not_let_go_of_the_jobs_it_asked_for() {
        let mut behind = Behind::default();
        let (_hold, wait) = channel::<()>();
        let wait = std::sync::Arc::new(std::sync::Mutex::new(wait));
        let held = |wait: &std::sync::Arc<std::sync::Mutex<Receiver<()>>>| {
            let wait = wait.clone();
            move || {
                wait.lock().map(|w| w.recv().ok()).ok();
                0
            }
        };
        assert!(behind.start(1, 1, held(&wait)));
        // Frames: each asks, then the next begins "a long time" later.
        for _ in 0..4 {
            assert!(matches!(behind.poll(1), Poll::Building));
            behind.keep_asked(Duration::ZERO);
            assert!(behind.busy(), "a job asked for last frame was let go");
        }
        // A frame that doesn't ask: let go at the one after it.
        behind.keep_asked(Duration::ZERO);
        assert!(!behind.busy());
        // Threads let go and still working count against new ones.
        for id in 2..JOBS as u64 + 1 {
            assert!(behind.start(id, 1, held(&wait)));
            behind.keep(|_| false);
        }
        assert!(!behind.start(99, 1, || 0), "threads piled up past JOBS");
    }
}
