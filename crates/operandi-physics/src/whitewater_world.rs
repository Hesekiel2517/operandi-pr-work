//! Whitewater in a simulation (whitewater.rs is the solver): which liquid
//! each whitewater of the setup reads, the box and gravity it moves in,
//! and where the bodies are at a frame.

use rapier3d::math::Pose as RPose;
use rapier3d::prelude::SharedShape;

use crate::clock::Clock;
use crate::flip::{FlipDesc, FlipFrame};
use crate::rapier_solver::rapier_pose;
use crate::results::FrameState;
use crate::rule_fields::Fields;
use crate::rules::{RuleTarget, Rules};
use crate::setup::{SimSetup, Vec3};
use crate::shape_cache::ShapeCache;
use crate::smoke_world::{SmokeCollider, body_colliders, vector};
use crate::whitewater::{
    WhitewaterBodies, WhitewaterDesc, WhitewaterDomain, WhitewaterFrame, WhitewaterWorld,
    whitewater_step,
};

/// One whitewater of the setup.
struct Run {
    desc: WhitewaterDesc,
    /// Which of a frame's liquids it reads (they are in id order).
    liquid: usize,
    /// The liquid's box and walls, as its setup gives them.
    domain: WhitewaterDomain,
    /// m/s², the setup's gravity times the liquid's scale.
    gravity: Vec3,
    /// Bodies are in its way, as they are in its liquid's.
    collide: bool,
    /// Something reads its values (a rule, a smoke source or an
    /// emitter): it writes its particles' kind into them.
    read: bool,
}

/// The setup's whitewaters, in id order.
pub(crate) struct WhitewaterRuns {
    runs: Vec<Run>,
    colliders: Vec<SmokeCollider>,
    /// Simulated time: each frame's step length (slow motion).
    clock: Clock,
}

/// One body collider where it is at a frame, with the box around it.
struct Solid<'a> {
    shape: &'a SharedShape,
    pose: RPose,
    low: Vec3,
    high: Vec3,
}

impl Solid<'_> {
    fn holds(&self, p: Vec3) -> bool {
        (0..3).all(|a| p[a] >= self.low[a] && p[a] <= self.high[a])
            && self.shape.contains_point(&self.pose, vector(p))
    }
}

impl WhitewaterRuns {
    /// `None` when the setup has no whitewater. A whitewater whose liquid
    /// the setup doesn't have is left out (`SimSetup::validate` refuses
    /// such a setup).
    pub fn new(setup: &SimSetup, shapes: &mut ShapeCache) -> Option<WhitewaterRuns> {
        if setup.whitewaters.is_empty() {
            return None;
        }
        let mut liquids: Vec<&FlipDesc> = setup.flips.iter().collect();
        liquids.sort_by_key(|f| f.id);
        let mut descs = setup.whitewaters.clone();
        descs.sort_by_key(|w| w.id);
        let runs = descs
            .into_iter()
            .filter_map(|desc| {
                let liquid = liquids.iter().position(|f| f.id == desc.liquid)?;
                let of = liquids[liquid];
                let read = reads(setup, desc.id);
                Some(Run {
                    read,
                    liquid,
                    domain: WhitewaterDomain::from(of),
                    gravity: setup.settings.gravity.map(|g| g * of.gravity_scale),
                    collide: of.collide,
                    desc,
                })
            })
            .collect();
        Some(WhitewaterRuns {
            runs,
            colliders: body_colliders(setup, shapes),
            clock: Clock::new(&setup.settings),
        })
    }

    /// The whitewater of the start frame: none yet.
    pub fn start(&self) -> Vec<WhitewaterFrame> {
        let empty = |run: &Run| WhitewaterFrame {
            whitewater: run.desc.id,
            ..WhitewaterFrame::default()
        };
        self.runs.iter().map(empty).collect()
    }

    /// Whether `state` is the whitewater of these runs (a cached frame's
    /// may be of an earlier setup, or of a damaged file).
    pub fn fits(&self, state: &[WhitewaterFrame]) -> bool {
        state.len() == self.runs.len()
            && (self.runs.iter().zip(state))
                .all(|(run, frame)| frame.whitewater == run.desc.id && frame.is_consistent())
    }

    /// Steps every whitewater in `state` into `frame`, over that frame's
    /// liquids and around its bodies, then runs the rules on it (reading
    /// `fields`) and takes out what they remove.
    pub fn step(
        &self,
        state: &mut [WhitewaterFrame],
        liquids: &[FlipFrame],
        bodies: &FrameState,
        frame: i32,
        (rules, fields): (&Rules, &Fields),
    ) {
        let seconds = self.clock.step_seconds(frame) as f32;
        let solids = self.solids(bodies);
        let inside = |p: Vec3| solids.iter().any(|s| s.holds(p));
        let inside: &WhitewaterBodies<'_> = &inside;
        for (run, state) in self.runs.iter().zip(state) {
            let Some(liquid) = liquids.get(run.liquid) else {
                continue;
            };
            let world = WhitewaterWorld {
                domain: run.domain,
                gravity: run.gravity,
                bodies: (run.collide && !solids.is_empty()).then_some(inside),
            };
            whitewater_step(&run.desc, liquid, &world, seconds, frame, state);
            if run.read {
                state.mark_kinds();
            }
            if rules.touch_whitewater(run.desc.id) {
                rules.apply_whitewaters(std::slice::from_mut(state), frame, fields);
                state.remove_marked();
            }
        }
    }

    /// Every collider of a body `bodies` has, where it is there.
    fn solids(&self, bodies: &FrameState) -> Vec<Solid<'_>> {
        let placed = self.colliders.iter().filter_map(|c| {
            let pose = rapier_pose(bodies.body(c.body)?.pose) * c.offset;
            let aabb = c.shape.compute_aabb(&pose);
            Some(Solid {
                shape: &c.shape,
                pose,
                low: [aabb.mins.x, aabb.mins.y, aabb.mins.z],
                high: [aabb.maxs.x, aabb.maxs.y, aabb.maxs.z],
            })
        });
        placed.collect()
    }
}

/// Whether a rule, a smoke source or an emitter of `setup` reads
/// whitewater `id`'s values.
fn reads(setup: &SimSetup, id: crate::whitewater::WhitewaterId) -> bool {
    let target = RuleTarget::Whitewater(id);
    let ruled = setup.rules.iter().any(|r| r.target == target);
    let followed = (setup.smokes.iter().flat_map(|s| &s.sources)).any(|s| {
        matches!(s.from, Some(crate::smoke::SmokeFrom::Whitewater { whitewater, .. }) if whitewater == id)
    });
    let emitted = (setup.particles.iter().flat_map(|p| &p.emitters)).any(|e| {
        matches!(e.source, crate::particles::EmitterSource::Elements { from, .. } if from == target)
    });
    ruled || followed || emitted
}
