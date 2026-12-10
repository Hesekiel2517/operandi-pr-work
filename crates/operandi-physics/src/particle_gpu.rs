//! Particles on the graphics card (physics stage 7), behind the crate's
//! `gpu` feature and the solver's Compute setting.
//!
//! One dispatch per particle system and frame: each thread takes one
//! particle through every substep (`particle_gpu.wgsl`). The CPU still
//! emits (emission depends only on the emitters and the step before), and
//! afterwards applies the particle limit and puts hits and deaths in the
//! order the CPU path makes them (`particle_world.rs`). The result is the
//! same on the same machine and driver and within a small tolerance of the
//! CPU path; the cache records which one made it ([`ComputePath`]).
//!
//! Supported: gravity, drag, sphere, box and capsule colliders, bounce,
//! friction, roll, Die on Hit and lifetimes. A system that a force reaches
//! or that meets another collider shape steps on the CPU.

use std::sync::{Arc, OnceLock};

use crate::setup::{Quat, Vec3};
use crate::solver::ComputePath;

/// Threads per workgroup; matches `@workgroup_size` in the shader.
const WORKGROUP: u32 = 64;
/// The most workgroups one dispatch may have along x.
const MAX_GROUPS: u32 = 65_535;
/// Marks a particle that lives through the frame.
const NONE: u32 = u32::MAX;
const PARTICLE_WORDS: usize = 24;
const COLLIDER_WORDS: usize = 20;
const HIT_WORDS: usize = 8;

/// The graphics card, its queue and the compiled kernel, made once per
/// process the first time a simulation asks for it.
pub(crate) struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
    path: ComputePath,
    /// The buffers of the last dispatch, kept for the next; locked for
    /// the whole of a dispatch.
    buffers: std::sync::Mutex<Pool>,
}

/// What each kept buffer is for.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Slot {
    Params,
    Particles,
    Colliders,
    Hits,
    Count,
    ParticlesBack,
    CountBack,
    HitsBack,
}

/// Buffers kept on the card between frames; each grows to the next power
/// of two when a frame needs more.
#[derive(Default)]
struct Pool(std::collections::HashMap<Slot, wgpu::Buffer>);

impl Pool {
    fn get(
        &mut self,
        device: &wgpu::Device,
        slot: Slot,
        size: u64,
        usage: wgpu::BufferUsages,
    ) -> wgpu::Buffer {
        let size = size.max(16).next_power_of_two();
        if let Some(b) = self.0.get(&slot)
            && b.size() >= size
        {
            return b.clone();
        }
        let b = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("particles"),
            size,
            usage,
            mapped_at_creation: false,
        });
        self.0.insert(slot, b.clone());
        b
    }
}

static GPU: OnceLock<Option<Arc<Gpu>>> = OnceLock::new();

/// The graphics card, or `None` when the machine has none that can
/// compute (the simulation then runs on the CPU).
pub(crate) fn gpu() -> Option<Arc<Gpu>> {
    GPU.get_or_init(|| Gpu::new().map(Arc::new)).clone()
}

/// A collider's shape as the kernel knows it.
#[derive(Clone, Copy, Debug)]
pub(crate) enum GpuShape {
    Sphere { radius: f32 },
    Box { half_extents: Vec3 },
    Capsule { half_height: f32, radius: f32 },
}

impl GpuShape {
    /// The shape the kernel collides with; `None` for hulls and meshes.
    pub fn of(shape: &crate::setup::ColliderShape) -> Option<GpuShape> {
        use crate::setup::ColliderShape as S;
        match *shape {
            S::Sphere { radius } => Some(GpuShape::Sphere { radius }),
            S::Box { half_extents } => Some(GpuShape::Box { half_extents }),
            S::Capsule {
                half_height,
                radius,
            } => Some(GpuShape::Capsule {
                half_height,
                radius,
            }),
            _ => None,
        }
    }
}

/// One collider at one substep.
#[derive(Clone, Copy, Debug)]
pub(crate) struct GpuCollider {
    pub position: Vec3,
    pub rotation: Quat,
    pub linear: Vec3,
    pub angular: Vec3,
    pub shape: GpuShape,
}

/// One particle going in: where it is now, or where it is born and in
/// which substep.
#[derive(Clone, Copy, Debug)]
pub(crate) struct GpuParticle {
    pub position: Vec3,
    pub radius: f32,
    pub velocity: Vec3,
    pub age: f32,
    pub orientation: Quat,
    pub spin: Vec3,
    pub lifetime: f32,
    pub birth: u32,
}

/// How a particle's frame ended.
#[derive(Clone, Copy, Debug)]
pub(crate) struct GpuOutcome {
    pub position: Vec3,
    pub velocity: Vec3,
    pub age: f32,
    pub orientation: Quat,
    pub spin: Vec3,
    /// The substep it died in, whether a hit killed it (otherwise its
    /// age did), and where.
    pub death: Option<(u32, bool, Vec3)>,
}

/// A particle hitting a body.
#[derive(Clone, Copy, Debug)]
pub(crate) struct GpuHit {
    pub position: Vec3,
    pub substep: u32,
    pub particle: u32,
}

/// One system's frame.
pub(crate) struct GpuFrame<'a> {
    /// Gravity times its scale times the substep.
    pub gravity: Vec3,
    /// 1 / (1 + drag × substep).
    pub drag: f32,
    pub h: f32,
    pub substeps: u32,
    pub bounce: f32,
    pub friction: f32,
    pub collide: bool,
    pub roll: bool,
    pub die_on_hit: bool,
    /// Colliders per substep.
    pub per_substep: u32,
    /// `substeps × per_substep` colliders, substep by substep.
    pub colliders: &'a [GpuCollider],
    pub particles: &'a [GpuParticle],
}

impl Gpu {
    fn new() -> Option<Gpu> {
        // Metal, Vulkan or DX12; never OpenGL (see the app's headless GPU
        // tests for why).
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::PRIMARY,
            ..wgpu::InstanceDescriptor::from_env_or_default()
        });
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
        }))
        .ok()?;
        let info = adapter.get_info();
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("operandi physics"),
            required_limits: adapter.limits(),
            ..Default::default()
        }))
        .ok()?;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("particles"),
            source: wgpu::ShaderSource::Wgsl(include_str!("particle_gpu.wgsl").into()),
        });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty,
            count: None,
        };
        let storage = |read_only| wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("particles"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(1, storage(false)),
                entry(2, storage(true)),
                entry(3, storage(false)),
                entry(4, storage(false)),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("particles"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("particles"),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some("step_frame"),
            compilation_options: Default::default(),
            cache: None,
        });
        Some(Gpu {
            device,
            queue,
            pipeline,
            layout,
            buffers: Default::default(),
            path: ComputePath::Gpu {
                device: info.name,
                driver: format!("{} {}", info.driver, info.driver_info)
                    .trim()
                    .to_string(),
            },
        })
    }

    /// The device, for other kernels (the smoke's, `smoke_gpu.rs`).
    pub(crate) fn device(&self) -> &wgpu::Device {
        &self.device
    }

    pub(crate) fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    /// Which card and driver compute.
    pub fn path(&self) -> ComputePath {
        self.path.clone()
    }

    /// Runs one system's frame. `None` when the card can't (too many
    /// particles for one dispatch, or the device is gone); the caller then
    /// steps on the CPU.
    pub fn step(&self, f: &GpuFrame) -> Option<(Vec<GpuOutcome>, Vec<GpuHit>)> {
        let count = u32::try_from(f.particles.len()).ok()?;
        if count == 0 {
            return Some((Vec::new(), Vec::new()));
        }
        if count.div_ceil(WORKGROUP) > MAX_GROUPS {
            return None;
        }
        // A hit per particle and substep at most; start smaller and run
        // again with room for all when more came.
        let mut capacity = count.saturating_mul(2).max(64);
        loop {
            let (words, hits, total) = self.dispatch(f, count, capacity)?;
            if total <= capacity {
                return Some((outcomes(&words), hit_list(&hits, total)));
            }
            capacity = total;
        }
    }

    /// One dispatch: the particles' words, the hit words and how many hits
    /// there were (more than `capacity` means some weren't kept). The
    /// buffers stay on the card for the next frame and only grow.
    fn dispatch(
        &self,
        f: &GpuFrame,
        count: u32,
        capacity: u32,
    ) -> Option<(Vec<u32>, Vec<u32>, u32)> {
        let flags =
            u32::from(f.collide) | (u32::from(f.roll) << 1) | (u32::from(f.die_on_hit) << 2);
        let mut params: Vec<u32> = f.gravity.iter().map(|v| v.to_bits()).collect();
        params.extend([
            f.drag.to_bits(),
            f.h.to_bits(),
            f.substeps,
            f.per_substep,
            count,
            f.bounce.to_bits(),
            f.friction.to_bits(),
            flags,
            capacity,
        ]);
        let particle_bytes = (f.particles.len() * PARTICLE_WORDS * 4) as u64;
        let mut colliders = collider_words(f.colliders);
        if colliders.is_empty() {
            colliders = vec![0; COLLIDER_WORDS];
        }
        let colliders = bytes(&colliders);
        let hit_bytes = u64::from(capacity) * (HIT_WORDS as u64 * 4);
        use wgpu::BufferUsages as U;
        let mut pool = self.buffers.lock().ok()?;
        let params_buf = pool.get(&self.device, Slot::Params, 48, U::UNIFORM | U::COPY_DST);
        let particle_buf = pool.get(
            &self.device,
            Slot::Particles,
            particle_bytes,
            U::STORAGE | U::COPY_SRC | U::COPY_DST,
        );
        let collider_buf = pool.get(
            &self.device,
            Slot::Colliders,
            colliders.len() as u64,
            U::STORAGE | U::COPY_DST,
        );
        let hit_buf = pool.get(
            &self.device,
            Slot::Hits,
            hit_bytes,
            U::STORAGE | U::COPY_SRC,
        );
        let count_buf = pool.get(
            &self.device,
            Slot::Count,
            4,
            U::STORAGE | U::COPY_SRC | U::COPY_DST,
        );
        let read = U::MAP_READ | U::COPY_DST;
        let particles_back = pool.get(&self.device, Slot::ParticlesBack, particle_bytes, read);
        let count_back = pool.get(&self.device, Slot::CountBack, 4, read);
        let hits_back = pool.get(&self.device, Slot::HitsBack, hit_bytes, read);
        // `pool` stays locked until the frame is read back: one dispatch at
        // a time uses the buffers.
        self.queue.write_buffer(&params_buf, 0, &bytes(&params));
        {
            let mut view = self.queue.write_buffer_with(
                &particle_buf,
                0,
                std::num::NonZeroU64::new(particle_bytes)?,
            )?;
            write_particles(f.particles, &mut view);
        }
        self.queue.write_buffer(&collider_buf, 0, &colliders);
        self.queue.write_buffer(&count_buf, 0, &[0; 4]);
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("particles"),
            layout: &self.layout,
            entries: &[
                bind(0, &params_buf),
                bind(1, &particle_buf),
                bind(2, &collider_buf),
                bind(3, &hit_buf),
                bind(4, &count_buf),
            ],
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(count.div_ceil(WORKGROUP), 1, 1);
        }
        encoder.copy_buffer_to_buffer(&particle_buf, 0, &particles_back, 0, particle_bytes);
        encoder.copy_buffer_to_buffer(&count_buf, 0, &count_back, 0, 4);
        self.queue.submit([encoder.finish()]);
        let total = self.read_back(&count_back, 4)?[0];
        // Only as many hits as there were come back.
        let kept = u64::from(total.min(capacity)) * (HIT_WORDS as u64 * 4);
        if kept > 0 {
            let mut encoder = self.device.create_command_encoder(&Default::default());
            encoder.copy_buffer_to_buffer(&hit_buf, 0, &hits_back, 0, kept);
            self.queue.submit([encoder.finish()]);
        }
        let words = self.read_back(&particles_back, particle_bytes)?;
        let hits = if kept == 0 {
            Vec::new()
        } else {
            self.read_back(&hits_back, kept)?
        };
        Some((words, hits, total))
    }

    /// The first `size` bytes of `buffer`, as words.
    pub(crate) fn read_back(&self, buffer: &wgpu::Buffer, size: u64) -> Option<Vec<u32>> {
        let slice = buffer.slice(..size);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device.poll(wgpu::PollType::wait_indefinitely()).ok()?;
        rx.recv().ok()?.ok()?;
        let words = slice
            .get_mapped_range()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| u32::from_le_bytes(*b))
            .collect();
        buffer.unmap();
        Some(words)
    }
}

pub(crate) fn bind(binding: u32, buffer: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: buffer.as_entire_binding(),
    }
}

fn bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

fn f(v: f32) -> u32 {
    v.to_bits()
}

/// Writes the particles into `out`, `PARTICLE_WORDS` words each, straight
/// into the card's upload memory.
fn write_particles(particles: &[GpuParticle], out: &mut [u8]) {
    let rows = out.as_chunks_mut::<{ PARTICLE_WORDS * 4 }>().0;
    for (p, row) in particles.iter().zip(rows) {
        let [px, py, pz] = p.position;
        let [vx, vy, vz] = p.velocity;
        let [qx, qy, qz, qw] = p.orientation;
        let [sx, sy, sz] = p.spin;
        let words = [
            f(px),
            f(py),
            f(pz),
            f(p.radius),
            f(vx),
            f(vy),
            f(vz),
            f(p.age),
            f(qx),
            f(qy),
            f(qz),
            f(qw),
            f(sx),
            f(sy),
            f(sz),
            f(p.lifetime),
            p.birth,
            NONE,
            0,
            0,
            0,
            0,
            0,
            0,
        ];
        for (w, b) in words.iter().zip(row.as_chunks_mut::<4>().0) {
            *b = w.to_le_bytes();
        }
    }
}

fn collider_words(colliders: &[GpuCollider]) -> Vec<u32> {
    let mut w = Vec::with_capacity(colliders.len() * COLLIDER_WORDS);
    for c in colliders {
        let (kind, a, b, size) = match c.shape {
            GpuShape::Sphere { radius } => (0, radius, 0.0, [0.0; 3]),
            GpuShape::Box { half_extents } => (1, 0.0, 0.0, half_extents),
            GpuShape::Capsule {
                half_height,
                radius,
            } => (2, half_height, radius, [0.0; 3]),
        };
        let [px, py, pz] = c.position;
        let [qx, qy, qz, qw] = c.rotation;
        let [lx, ly, lz] = c.linear;
        let [ax, ay, az] = c.angular;
        w.extend([
            f(px),
            f(py),
            f(pz),
            kind,
            f(qx),
            f(qy),
            f(qz),
            f(qw),
            f(lx),
            f(ly),
            f(lz),
            f(a),
            f(ax),
            f(ay),
            f(az),
            f(b),
            f(size[0]),
            f(size[1]),
            f(size[2]),
            0,
        ]);
    }
    w
}

fn vec3(w: &[u32]) -> Vec3 {
    [
        f32::from_bits(w[0]),
        f32::from_bits(w[1]),
        f32::from_bits(w[2]),
    ]
}

fn outcomes(words: &[u32]) -> Vec<GpuOutcome> {
    words
        .as_chunks::<PARTICLE_WORDS>()
        .0
        .iter()
        .map(|w| GpuOutcome {
            position: vec3(&w[0..3]),
            velocity: vec3(&w[4..7]),
            age: f32::from_bits(w[7]),
            orientation: [
                f32::from_bits(w[8]),
                f32::from_bits(w[9]),
                f32::from_bits(w[10]),
                f32::from_bits(w[11]),
            ],
            spin: vec3(&w[12..15]),
            death: (w[17] != NONE).then(|| (w[17], w[18] == 0, vec3(&w[20..23]))),
        })
        .collect()
}

fn hit_list(words: &[u32], total: u32) -> Vec<GpuHit> {
    words
        .as_chunks::<HIT_WORDS>()
        .0
        .iter()
        .take(total as usize)
        .map(|w| GpuHit {
            position: vec3(&w[0..3]),
            substep: w[3],
            particle: w[4],
        })
        .collect()
}
