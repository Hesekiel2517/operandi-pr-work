//! Two kinds of solver world that exist for tests only, in this crate and
//! in core's (feature `test-worlds`): points that fall onto the floor and
//! may lift the bodies ("test_rain"), and a kind that steps last and reads
//! them as a water surface ("test_gauge"). solver_world_tests.rs proves
//! the common interface with them.

use serde::{Deserialize, Serialize};

use crate::abort::Abort;
use crate::error::Result;
use crate::mpm_world::Pushed;
use crate::results::FrameState;
use crate::setup::SimSetup;
use crate::shape_cache::ShapeCache;
use crate::solver_world::*;
use crate::values::Values;

pub const TEST_KIND: &str = "test_rain";
pub const READER_KIND: &str = "test_gauge";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Rain {
    pub count: u32,
    pub height: f32,
    /// How much speed each step gives every dynamic body, upwards.
    #[serde(default)]
    pub lift: f32,
    /// How hard it holds every dynamic body up in each substep, m/s².
    #[serde(default)]
    pub float: f32,
}

/// Holds every body up by `0` m/s² (`Rain::float`).
pub(crate) struct Float(pub f32);

impl crate::hooks::StepHook for Float {
    fn key(&self) -> u64 {
        u64::from(self.0.to_bits())
    }
    fn pushes(&self, step: &crate::hooks::HookStep<'_>) -> Vec<crate::hooks::HookPush> {
        (step.bodies.iter())
            .map(|b| crate::hooks::HookPush {
                body: b.id,
                linear: [0.0, self.0 * step.h, 0.0],
                angular: [0.0; 3],
                torque: [0.0; 3],
            })
            .collect()
    }
}

struct RainWorld {
    id: u64,
    desc: Rain,
    gravity: f32,
    points: Points,
    /// Steps since the start: in the frame's `state` and the snapshot.
    steps: u64,
}

pub(crate) fn make(
    desc: &WorldDesc,
    setup: &SimSetup,
    _: &mut ShapeCache,
) -> Result<Box<dyn SolverWorld>> {
    Ok(Box::new(RainWorld {
        id: desc.id,
        desc: desc.read()?,
        gravity: setup.settings.gravity[1],
        points: Points::default(),
        steps: 0,
    }))
}

impl RainWorld {
    fn frame(&self) -> WorldFrame {
        WorldFrame {
            points: Some(self.points.clone()),
            state: self.steps.to_le_bytes().to_vec(),
            ..WorldFrame::of(self)
        }
    }
}

impl SolverWorld for RainWorld {
    fn kind(&self) -> &'static str {
        TEST_KIND
    }
    fn id(&self) -> u64 {
        self.id
    }
    fn pushes_bodies(&self) -> bool {
        self.desc.lift != 0.0
    }
    fn body_hook(&mut self, _: i32, _: f32) -> Option<std::sync::Arc<dyn crate::hooks::StepHook>> {
        (self.desc.float != 0.0).then(|| std::sync::Arc::new(Float(self.desc.float)) as _)
    }
    fn start(&mut self, _: &Coupling) -> Result<WorldFrame> {
        let n = self.desc.count as usize;
        self.points = Points {
            ids: (0..n as u64).collect(),
            positions: (0..n).map(|i| [i as f32, self.desc.height, 0.0]).collect(),
            velocities: vec![[0.0; 3]; n],
            values: Values::default(),
        };
        self.steps = 0;
        Ok(self.frame())
    }
    fn step(&mut self, at: &Coupling, abort: &Abort) -> Result<WorldStep> {
        for (p, v) in self
            .points
            .positions
            .iter_mut()
            .zip(&mut self.points.velocities)
        {
            if abort.asked() {
                break;
            }
            fall(p, v, self.gravity, at.seconds);
        }
        self.steps += 1;
        let pushes = (at.movers.iter())
            .map(|m| Pushed {
                body: m.members[0],
                shift: Default::default(),
                turn: Default::default(),
                linear: rapier3d::math::Vector::new(0.0, self.desc.lift, 0.0),
                angular: Default::default(),
            })
            .collect();
        Ok(WorldStep {
            frame: self.frame(),
            pushes,
        })
    }
    fn resume(&mut self, from: &WorldFrame) -> Result<()> {
        self.points = from.points.clone().unwrap_or_default();
        Ok(())
    }
    fn snapshot(&self) -> Result<Vec<u8>> {
        Ok(self.steps.to_le_bytes().to_vec())
    }
    fn restore(&mut self, snapshot: &[u8]) -> Result<()> {
        self.steps = u64::from_le_bytes(snapshot.try_into().map_err(|_| {
            crate::error::PhysicsError::Solver("a rain snapshot of the wrong size".into())
        })?);
        Ok(())
    }
}

/// One step of a point: gravity, then the floor at 0.
pub(crate) fn fall(p: &mut [f32; 3], v: &mut [f32; 3], gravity: f32, seconds: f32) {
    v[1] += gravity * seconds;
    p[1] += v[1] * seconds;
    if p[1] < 0.0 {
        p[1] = 0.0;
        v[1] = 0.0;
    }
}

struct Gauge {
    id: u64,
}

pub(crate) fn make_reader(
    desc: &WorldDesc,
    _: &SimSetup,
    _: &mut ShapeCache,
) -> Result<Box<dyn SolverWorld>> {
    Ok(Box::new(Gauge { id: desc.id }))
}

impl Gauge {
    /// The rain's mean height in `now`, as a one-cell water surface.
    fn read(&self, now: &FrameState) -> WorldFrame {
        let rain = (now.worlds.iter()).find(|w| w.kind == TEST_KIND);
        let heights: Vec<f32> = (rain.and_then(|r| r.points.as_ref()))
            .map_or_else(Vec::new, |p| p.positions.iter().map(|p| p[1]).collect());
        let mean = heights.iter().sum::<f32>() / heights.len().max(1) as f32;
        let mut values = Values::default();
        values.channels.push(crate::values::Channel {
            name: WATER_HEIGHT.into(),
            data: vec![mean],
        });
        values.channels.push(crate::values::Channel {
            name: "frame".into(),
            data: vec![now.frame as f32],
        });
        WorldFrame {
            grids: vec![Grid {
                origin: [-100.0, 0.0, -100.0],
                cell: 200.0,
                dims: [1, 1, 1],
                values,
            }],
            ..WorldFrame::of(self)
        }
    }
}

impl SolverWorld for Gauge {
    fn kind(&self) -> &'static str {
        READER_KIND
    }
    fn id(&self) -> u64 {
        self.id
    }
    fn can_give_up(&self) -> bool {
        false
    }
    fn start(&mut self, at: &Coupling) -> Result<WorldFrame> {
        Ok(self.read(at.now))
    }
    fn step(&mut self, at: &Coupling, _: &Abort) -> Result<WorldStep> {
        Ok(WorldStep {
            frame: self.read(at.now),
            pushes: Vec::new(),
        })
    }
    fn resume(&mut self, _: &WorldFrame) -> Result<()> {
        Ok(())
    }
}

pub const ITEM_KIND: &str = "test_drip";

/// The settings of a "test_drip" world, made from a scene item.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Drip {
    /// How far its points fall each frame.
    pub drop: f32,
}

/// The item's points, falling `drop` a frame, and a "wet" weight on each
/// linked item's points: the frame number. Its `state` holds the extra
/// core gave it, as JSON.
struct DripWorld {
    id: u64,
    desc: ItemDesc<Drip>,
    points: Points,
}

pub(crate) fn make_drip(
    desc: &WorldDesc,
    _: &SimSetup,
    _: &mut ShapeCache,
) -> Result<Box<dyn SolverWorld>> {
    Ok(Box::new(DripWorld {
        id: desc.id,
        desc: desc.read()?,
        points: Points::default(),
    }))
}

impl DripWorld {
    fn frame(&self, frame: i32) -> WorldFrame {
        let wet = |link: &Link| {
            let n = link.mesh.as_ref().map_or(0, |m| m.positions.len());
            let mut values = Values::default();
            values.channels.push(crate::values::Channel {
                name: "wet".into(),
                data: vec![frame as f32; n],
            });
            Mesh {
                item: Some(link.item),
                values,
                ..Mesh::default()
            }
        };
        WorldFrame {
            points: Some(self.points.clone()),
            meshes: self
                .desc
                .links
                .iter()
                .filter(|l| l.mesh.is_some())
                .map(wet)
                .collect(),
            state: self.desc.extra.to_string().into_bytes(),
            ..WorldFrame::of(self)
        }
    }
}

impl SolverWorld for DripWorld {
    fn kind(&self) -> &'static str {
        ITEM_KIND
    }
    fn id(&self) -> u64 {
        self.id
    }
    fn start(&mut self, at: &Coupling) -> Result<WorldFrame> {
        let positions = self
            .desc
            .mesh
            .as_ref()
            .map_or_else(Vec::new, |m| m.positions.clone());
        self.points = Points {
            ids: (0..positions.len() as u64).collect(),
            positions,
            ..Points::default()
        };
        Ok(self.frame(at.frame))
    }
    fn step(&mut self, at: &Coupling, _: &Abort) -> Result<WorldStep> {
        for p in &mut self.points.positions {
            p[1] -= self.desc.settings.drop;
        }
        Ok(WorldStep {
            frame: self.frame(at.frame),
            pushes: Vec::new(),
        })
    }
    fn resume(&mut self, from: &WorldFrame) -> Result<()> {
        self.points = from.points.clone().unwrap_or_default();
        Ok(())
    }
}
