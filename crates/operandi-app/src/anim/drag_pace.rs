//! How often a curve drag moves the 3D view, so the drag stays smooth on a
//! heavy scene (the rule playback has, playback_clock.rs, #768): a frame
//! that poses the scene and redraws what moved can take much longer than
//! one that only draws the graph. After such a frame, [`BUSY_SHARE`] times
//! the extra it took stays free, so two thirds of the time go to the
//! pointer and the curve. A scene that poses cheaply follows on every
//! frame. The last position always gets shown: frames keep coming until it
//! is.
//!
//! Frames are only measured back to back. A drag draws when the pointer
//! moves, so any other gap is the user resting, not a cost.
use crate::anim::playback_clock::BUSY_SHARE;
use std::time::{Duration, Instant};

/// The least a plain frame counts for, and its cost until one has been
/// measured: a frame that moves the scene within this (60 a second) is
/// smooth enough to make every one of them, however quick the plain ones
/// or the display are.
const SMOOTH_FRAME: f64 = 1. / 60.;
/// How fast the cost averages follow new frames.
const FOLLOW: f64 = 0.3;

/// The pace of one drag; a new drag starts a new one.
#[derive(Clone, Debug, Default)]
pub(crate) struct DragPace {
    /// The previous frame and whether it moved the scene, when this one
    /// was asked for straight after it.
    last: Option<(Instant, bool)>,
    /// The scene doesn't move before this.
    next: Option<Instant>,
    /// Running averages of a frame that moved the scene and of a plain one
    /// (seconds).
    moving: Option<f64>,
    plain: Option<f64>,
}

impl DragPace {
    /// One frame of the drag with something new to show: whether the scene
    /// moves now. Either way the caller asks for another frame.
    pub(crate) fn may_move(&mut self, now: Instant) -> bool {
        self.measure(now);
        let free = self.next.is_none_or(|t| now >= t);
        self.last = Some((now, free));
        if free {
            let plain = self.plain.unwrap_or(SMOOTH_FRAME).max(SMOOTH_FRAME);
            let extra = self.moving.map_or(0., |m| (m - plain).max(0.));
            self.next = Some(now + Duration::from_secs_f64(extra * (1. + BUSY_SHARE)));
        }
        free
    }

    /// One frame with nothing new to show.
    pub(crate) fn rest(&mut self, now: Instant) {
        self.measure(now);
    }

    fn measure(&mut self, now: Instant) {
        let Some((at, moved)) = self.last.take() else {
            return;
        };
        let took = now.saturating_duration_since(at).as_secs_f64();
        let average = if moved {
            &mut self.moving
        } else {
            &mut self.plain
        };
        *average = Some(average.map_or(took, |a| a + (took - a) * FOLLOW));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Drags for `seconds`, something new on every frame; a frame takes
    /// `plain` seconds, one that moves the scene `extra` more. Returns
    /// (frames, frames that moved the scene).
    fn run(plain: f64, extra: f64, seconds: f64) -> (usize, usize) {
        let mut pace = DragPace::default();
        let start = Instant::now();
        let (mut at, mut frames, mut moved) = (0., 0, 0);
        while at < seconds {
            let moves = pace.may_move(start + Duration::from_secs_f64(at));
            at += plain + if moves { extra } else { 0. };
            frames += 1;
            moved += usize::from(moves);
        }
        (frames, moved)
    }

    /// A slow first frame (#3036: a scene still settling after a time
    /// change) used to make a quick display's plain frames the measure, so
    /// frames well within a 60th of a second were held back too.
    #[test]
    fn smooth_frames_are_never_held_back_on_a_quick_display() {
        let mut pace = DragPace::default();
        let start = Instant::now();
        let (mut at, mut frames, mut moved) = (0., 0, 0);
        while at < 2. {
            let moves = pace.may_move(start + Duration::from_secs_f64(at));
            at += match (moves, frames) {
                (true, 0) => 0.024,
                (true, _) => 0.014,
                (false, _) => 1. / 120.,
            };
            frames += 1;
            moved += usize::from(moves);
        }
        assert!(moved * 10 >= frames * 9, "{moved} of {frames}");
    }

    #[test]
    fn a_light_scene_follows_every_frame() {
        let (frames, moved) = run(1. / 60., 0., 2.);
        assert_eq!(frames, moved);
    }

    #[test]
    fn a_heavy_scene_leaves_most_of_the_time_to_the_drag() {
        // 200 ms more for each frame that moves the scene.
        let (frames, moved) = run(1. / 60., 0.2, 6.);
        assert!(moved >= 8, "the view still follows: {moved}");
        assert!(frames - moved > 200, "{frames} frames, {moved} moved it");
    }

    #[test]
    fn a_slow_view_that_moving_makes_no_slower_follows_every_frame() {
        // Every frame takes 100 ms, whatever it does.
        let (frames, moved) = run(0.1, 0., 10.);
        assert!(moved * 10 >= frames * 9, "{moved} of {frames}");
    }

    #[test]
    fn a_rest_of_the_pointer_is_not_a_slow_frame() {
        let mut pace = DragPace::default();
        let start = Instant::now();
        let ms = |n| start + Duration::from_millis(n);
        assert!(pace.may_move(ms(0)));
        pace.rest(ms(16));
        assert!(pace.may_move(ms(900)));
        assert!(pace.may_move(ms(916)));
    }
}
