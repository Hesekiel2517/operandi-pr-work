//! Events (stage 3): what happened between two cached frames, read from
//! the frames themselves, so they cost nothing while simulating and come
//! back with the cache. Core shows them as timeline markers and hands them
//! to hooks.

use serde::{Deserialize, Serialize};

use crate::constraint::ConstraintId;
use crate::results::Contact;
use crate::setup::{BodyId, Vec3};
use crate::simulation::FrameView;

/// One thing that happened during the step into a frame.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type")]
#[non_exhaustive]
pub enum SimEvent {
    /// Two bodies that didn't touch at the frame before now do, at least
    /// this hard.
    Impact {
        /// Lower id first.
        bodies: [BodyId; 2],
        point: Vec3,
        /// N·s along the normal over the last substep.
        impulse: f32,
    },
    /// A constraint broke.
    Broke { constraint: ConstraintId },
}

/// The events of the step from `before` (the frame before, if cached) to
/// `now`: new contacts with at least `min_impulse`, then newly broken
/// constraints, in body and id order. Without `before` every contact
/// counts as new and every broken constraint as just broken.
pub fn events_between(
    before: Option<FrameView<'_>>,
    now: FrameView<'_>,
    min_impulse: f32,
) -> Vec<SimEvent> {
    let old: &[Contact] = before.map_or(&[], |b| b.contacts);
    let old_broken: &[ConstraintId] = before.map_or(&[], |b| &b.state.broken);
    let mut events: Vec<SimEvent> = now
        .contacts
        .iter()
        .filter(|c| c.impulse >= min_impulse)
        .filter(|c| old.binary_search_by_key(&c.bodies, |o| o.bodies).is_err())
        .map(|c| SimEvent::Impact {
            bodies: c.bodies,
            point: c.point,
            impulse: c.impulse,
        })
        .collect();
    // A body of several colliders touches with each: one impact per pair.
    events.dedup_by(|a, b| match (a, b) {
        (SimEvent::Impact { bodies: x, .. }, SimEvent::Impact { bodies: y, .. }) => x == y,
        _ => false,
    });
    events.extend(
        now.state
            .broken
            .iter()
            .filter(|id| old_broken.binary_search(id).is_err())
            .map(|&constraint| SimEvent::Broke { constraint }),
    );
    events
}
