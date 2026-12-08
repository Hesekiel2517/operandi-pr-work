//! Orbit Momentum (Preferences > Input > Remapping; Leo, 2026-12-06):
//! let go of an Alt+Cmd orbit drag (macOS; a plain Alt orbit stops dead)
//! while the pointer is still moving and the view
//! keeps turning the same way, slowing down until it stops, as if it had
//! been thrown. A pointer that stopped before the release leaves the view
//! where it is. Any click, key or Esc stops a turning view at once.
//!
//! The pointer's last few places during the drag give the speed at the
//! release (`Samples`, kept in egui's memory for the drag rather than on
//! `Operandi`, whose constructor is on the function-size allowlist); the turn then runs from `tick_view_motion` as
//! `view_nav::Motion::Coast`, one orbit step per frame through the same
//! `navigate_from` the drag used, so Orbit Selected, Trackball Rotation
//! and Free Orbit act on the coast exactly as on the drag. Camera and
//! Light view (an item the drag writes back) don't coast. Pure view
//! changes are never undo steps. The numbers below are provisional.
use crate::Operandi;
use crate::input::NavigationKind;
use crate::view_nav::Motion;
use eframe::egui::{Context, Id, Modifiers, Pos2, Vec2};
use std::collections::VecDeque;

/// The stretch before the release whose movement gives the throw's speed,
/// in seconds.
pub(crate) const WINDOW: f64 = 0.08;
/// A pointer that last moved longer ago than this before the release was
/// held still: no throw.
pub(crate) const STILL: f64 = 0.06;
/// Slower than this (points per second) is no throw.
pub(crate) const MIN_SPEED: f32 = 120.;
/// A throw never starts faster than this (points per second).
pub(crate) const MAX_SPEED: f32 = 4000.;
/// How quickly the turn dies down: its speed falls by e every `TAU`
/// seconds, so a throw turns on by about its speed times `TAU` points.
pub(crate) const TAU: f64 = 0.45;
/// The turn ends once it is slower than this (points per second).
pub(crate) const STOP_SPEED: f32 = 6.;

/// Where an orbit drag's `Samples` live in egui's memory.
fn places_id() -> Id {
    Id::new("orbit-throw-places")
}

/// The pointer's recent places during an orbit drag, with the frame time
/// (seconds) each was read at.
#[derive(Clone, Debug, Default)]
pub(crate) struct Samples {
    places: VecDeque<(f64, Pos2)>,
}

impl Samples {
    /// Forget the last drag's places.
    pub(crate) fn clear(&mut self) {
        self.places.clear();
    }

    /// The pointer read at `pos` at time `t`. Several moves in one frame
    /// share its time: the latest stands for the frame.
    pub(crate) fn note(&mut self, t: f64, pos: Pos2) {
        if let Some(last) = self.places.back_mut()
            && last.0 >= t
        {
            last.1 = pos;
        } else {
            self.places.push_back((t, pos));
        }
        // Keep just enough to span the window, plus the place before it.
        while self.places.len() > 2 && self.places[1].0 < t - WINDOW {
            self.places.pop_front();
        }
    }

    /// The throw's velocity (points per second) for a release at time
    /// `now`, or None when the pointer was held still, moved too slowly
    /// or not at all.
    pub(crate) fn throw_velocity(&self, now: f64) -> Option<Vec2> {
        let &(t1, p1) = self.places.back()?;
        if now - t1 > STILL {
            return None;
        }
        // The oldest place still inside the window, or the one just before
        // it when the window holds only the last.
        let start = self
            .places
            .iter()
            .position(|&(t, _)| t >= t1 - WINDOW)
            .unwrap_or(0);
        let start = if start + 1 == self.places.len() {
            start.checked_sub(1)?
        } else {
            start
        };
        let (t0, p0) = self.places[start];
        let dt = (t1 - t0) as f32;
        if dt <= 0. {
            return None;
        }
        let v = (p1 - p0) / dt;
        let speed = v.length();
        (speed >= MIN_SPEED).then(|| v * (MAX_SPEED / speed).min(1.))
    }
}

/// One frame of a coast: the pointer movement it stands for over `dt`
/// seconds and the speed it ends with. Exact for an exponentially slowing
/// speed, so the turn is the same at any frame rate.
pub(crate) fn coast_step(velocity: Vec2, dt: f64) -> (Vec2, Vec2) {
    let keep = (-dt / TAU).exp();
    let moved = velocity * (TAU * (1. - keep)) as f32;
    (moved, velocity * keep as f32)
}

impl Operandi {
    /// An orbit drag's pointer read at `pos`, at frame time `t`. `first`:
    /// the drag's first move, which forgets an earlier drag's places (one
    /// that was cancelled, never released).
    pub(crate) fn note_orbit_place(&mut self, ctx: &Context, first: bool, t: f64, pos: Pos2) {
        ctx.data_mut(|d| {
            let places = d.get_temp_mut_or_default::<Samples>(places_id());
            if first {
                places.clear();
            }
            places.note(t, pos);
        });
    }

    /// An orbit drag pressed with `mods` let go at `pos`, at frame time
    /// `now`: with Alt and Cmd held, a pointer still moving throws the view
    /// (Orbit Momentum on). A plain Alt orbit stops where it is let go.
    pub(crate) fn throw_orbit(&mut self, ctx: &Context, now: f64, pos: Pos2, mods: Modifiers) {
        let velocity = ctx
            .data_mut(|d| d.remove_temp::<Samples>(places_id()))
            .and_then(|places| places.throw_velocity(now));
        if !(mods.alt && mods.mac_cmd)
            || !self.input_preferences.options.orbit_momentum
            || self.camera.looks_through()
        {
            return;
        }
        if let Some(velocity) = velocity {
            self.view_motion = Some(Motion::Coast {
                at: pos,
                velocity,
                last: now,
                view: self.active_view,
            });
        }
    }

    /// Advance a thrown view to frame time `now`. False once it has
    /// stopped (too slow, or the active view changed or looks through a
    /// camera now).
    pub(crate) fn coast(
        &mut self,
        at: Pos2,
        velocity: Vec2,
        last: f64,
        view: u32,
        now: f64,
    ) -> bool {
        if view != self.active_view || self.camera.looks_through() {
            return false;
        }
        let dt = (now - last).clamp(0., 0.1);
        let (moved, velocity) = coast_step(velocity, dt);
        if moved != Vec2::ZERO {
            let r = self.nav_rect();
            self.navigate_from(NavigationKind::Orbit, at, at + moved, r);
        }
        if velocity.length() < STOP_SPEED {
            return false;
        }
        self.view_motion = Some(Motion::Coast {
            at,
            velocity,
            last: now,
            view,
        });
        true
    }
}
