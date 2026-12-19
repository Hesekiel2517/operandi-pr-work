//! The `.opsim` cache file: simulated frames and solver checkpoints of
//! every solver of a scene, saved beside the scene. Layout in
//! docs/FILE_FORMATS.md ("Simulation cache"). Little-endian throughout.
//!
//! A file holds one block per solver, keyed by core's key for the solver
//! item. A block is a list of tagged chunks; readers skip tags they don't
//! know, which is where later domains (points, meshes, volumes) go.

use std::io::Read;
use std::path::Path;

use crate::cache::{CachedFrame, SimCache};
use crate::cloth::ClothFrame;
use crate::constraint::ConstraintId;
use crate::error::{PhysicsError, Result};
use crate::flip::FlipFrame;
use crate::mpm::MpmFrame;
use crate::particles::ParticleFrame;
use crate::results::{BodyState, Contact, FrameState};
use crate::setup::{BodyId, FrameRate, Pose, SimSetup, Velocity};
use crate::simulation::Simulation;
use crate::smoke::SmokeFrame;
use crate::solver::{ComputePath, SolvedFrame};

/// Catches text-mode mangling (the CR LF) and `type`-ing the file (the ^Z).
pub const MAGIC: [u8; 8] = *b"OPSIM\r\n\x1a";
pub const VERSION: u32 = 1;
/// Past this size a save says so: core warns that the cache is getting big
/// (handoff spec answer: warn at about 2 GB).
pub const SIZE_WARNING_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// zstd level: fast, and frames of resting bodies still shrink a lot.
const ZSTD_LEVEL: i32 = 3;

const TAG_FRAMES: [u8; 4] = *b"FRMS";
const TAG_CHECKPOINT: [u8; 4] = *b"CHKP";
/// Which path made the frames: a byte (0 CPU, 1 GPU), then for a GPU the
/// device and driver names. A file without it was made on the CPU.
const TAG_MADE_BY: [u8; 4] = *b"MADE";
/// Which constraints are broken at which frames (stage 2); only written
/// when one is.
const TAG_BROKEN: [u8; 4] = *b"BRKN";
/// Every frame's particles (stage 4): a format byte, then the frames and
/// their systems in postcard form; only written when there are particles.
const TAG_PARTICLES: [u8; 4] = *b"PRTC";
/// Every frame's FLIP liquid particles (stage 10), laid out like the
/// particles; only written when there is liquid. They are the liquid's
/// whole state, so a resume needs nothing else. Format 2 added the APIC
/// gradients (`FlipFrame::affine`), format 3 the rest layers
/// (`FlipFrame::rest`), format 4 the narrow band's deep liquid
/// (`FlipFrame::interior` and the grid it lies on); older files still
/// read.
const TAG_FLIPS: [u8; 4] = *b"FLIP";
const FLIPS_FORMAT: u8 = 4;
pub(crate) const FLIPS_FORMAT_NO_INTERIOR: u8 = 3;
pub(crate) const FLIPS_FORMAT_NO_AFFINE: u8 = 1;
pub(crate) const FLIPS_FORMAT_NO_REST: u8 = 2;
const PARTICLES_FORMAT: u8 = 1;
/// Every frame's cloth (stage 6), laid out like the particles; only
/// written when there is cloth.
const TAG_CLOTHS: [u8; 4] = *b"CLTH";
const CLOTHS_FORMAT: u8 = 1;
/// Every frame's material points (stage 8), laid out like the particles;
/// only written when there are material bodies.
const TAG_MPMS: [u8; 4] = *b"MPMS";
/// Format 2 added the rest layers (`MpmFrame::rest`); format 1 still
/// reads.
const MPMS_FORMAT: u8 = 2;
pub(crate) const MPMS_FORMAT_NO_REST: u8 = 1;
/// Every frame's smoke voxels (stage 9), laid out like the particles;
/// only written when there is smoke. The smoke's full state (velocity
/// included) rides in the checkpoints.
const TAG_SMOKES: [u8; 4] = *b"SMOK";
const SMOKES_FORMAT: u8 = 1;
const PATH_CPU: u8 = 0;
const PATH_GPU: u8 = 1;
const CODEC_STORED: u8 = 0;
const CODEC_ZSTD: u8 = 1;
const FLAG_STALE: u8 = 1;
const FLAG_ASLEEP: u8 = 1;

/// What a save wrote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SaveReport {
    pub bytes: u64,
    /// Past [`SIZE_WARNING_BYTES`].
    pub size_warning: bool,
}

/// One solver's part of a file, as read.
#[derive(Clone, Debug)]
pub struct SolverBlock {
    pub key: u64,
    pub setup_hash: u64,
    pub solver_name: String,
    pub frame_start: i32,
    pub frame_end: i32,
    pub frame_rate: FrameRate,
    /// Which path made the frames.
    pub made_by: ComputePath,
    pub(crate) cache: SimCache,
}

impl SolverBlock {
    /// How many frames the block holds.
    pub fn frame_count(&self) -> usize {
        self.cache.frames.len()
    }
    pub fn checkpoint_count(&self) -> usize {
        self.cache.checkpoints.len()
    }
}

/// Writes every given simulation into one file, replacing it atomically.
pub fn write_all(path: &Path, sims: &[(u64, &Simulation)]) -> Result<SaveReport> {
    let mut out = Vec::new();
    out.extend_from_slice(&MAGIC);
    put_u32(&mut out, VERSION);
    put_u32(&mut out, sims.len() as u32);
    for &(key, sim) in sims {
        write_block(&mut out, key, sim)?;
    }
    let tmp = path.with_extension("opsim.tmp");
    std::fs::write(&tmp, &out)?;
    std::fs::rename(&tmp, path)?;
    let bytes = out.len() as u64;
    Ok(SaveReport {
        bytes,
        size_warning: bytes > SIZE_WARNING_BYTES,
    })
}

/// Reads every solver block of a file.
pub fn read_all(path: &Path) -> Result<Vec<SolverBlock>> {
    let bytes = std::fs::read(path)?;
    let mut r = Reader::new(&bytes);
    if r.take(MAGIC.len())? != MAGIC {
        return format_error("not a simulation cache (wrong magic)");
    }
    let version = r.u32()?;
    if version != VERSION {
        return format_error(&format!("version {version}; this build reads {VERSION}"));
    }
    let count = r.u32()?;
    (0..count).map(|_| read_block(&mut r)).collect()
}

impl Simulation {
    /// Saves this simulation alone. Core combines several solvers with
    /// [`write_all`].
    pub fn save(&self, path: &Path, key: u64) -> Result<SaveReport> {
        write_all(path, &[(key, self)])
    }

    /// A simulation for `setup` with the cached frames of block `key`. When
    /// the file was made with another setup, every frame comes in stale and
    /// its checkpoints are dropped. A file without that block gives a fresh
    /// simulation (every frame missing).
    pub fn load(path: &Path, key: u64, setup: SimSetup) -> Result<Simulation> {
        let mut sim = Simulation::new(setup)?;
        let Some(block) = read_all(path)?.into_iter().find(|b| b.key == key) else {
            return Ok(sim);
        };
        let matches = block.setup_hash == sim.hash;
        let (start, end) = (sim.setup.settings.frame_start, sim.setup.settings.frame_end);
        for (frame, mut cached) in block.cache.frames {
            if frame <= start || frame > end {
                continue; // the start frame is fresh from the setup
            }
            cached.stale |= !matches;
            sim.cache.frames.insert(frame, cached);
        }
        if matches {
            for (frame, snapshot) in block.cache.checkpoints.range(start + 1..=end) {
                sim.cache.store_checkpoint(*frame, snapshot.clone());
            }
        }
        sim.cache.trim();
        Ok(sim)
    }
}

fn write_block(out: &mut Vec<u8>, key: u64, sim: &Simulation) -> Result<()> {
    let s = &sim.setup.settings;
    put_u64(out, key);
    put_u64(out, sim.hash);
    let name = sim.solver_name().as_bytes();
    put_u16(out, name.len() as u16);
    out.extend_from_slice(name);
    put_i32(out, s.frame_start);
    put_i32(out, s.frame_end);
    put_u32(out, s.frame_rate.num);
    put_u32(out, s.frame_rate.den);
    let broken = encode_broken(&sim.cache);
    let particles = encode_particles(&sim.cache)?;
    let cloths = encode_cloths(&sim.cache)?;
    let flips = encode_flips(&sim.cache)?;
    let mpms = encode_mpms(&sim.cache)?;
    let smokes = encode_smokes(&sim.cache)?;
    let chunks = 2
        + u32::from(broken.is_some())
        + u32::from(particles.is_some())
        + u32::from(cloths.is_some())
        + u32::from(flips.is_some())
        + u32::from(mpms.is_some())
        + u32::from(smokes.is_some())
        + sim.cache.checkpoints.len() as u32;
    put_u32(out, chunks);
    put_chunk(out, TAG_MADE_BY, &encode_made_by(&sim.compute_path()))?;
    put_chunk(out, TAG_FRAMES, &encode_frames(&sim.cache))?;
    if let Some(raw) = broken {
        put_chunk(out, TAG_BROKEN, &raw)?;
    }
    if let Some(raw) = particles {
        put_chunk(out, TAG_PARTICLES, &raw)?;
    }
    if let Some(raw) = cloths {
        put_chunk(out, TAG_CLOTHS, &raw)?;
    }
    if let Some(raw) = flips {
        put_chunk(out, TAG_FLIPS, &raw)?;
    }
    if let Some(raw) = mpms {
        put_chunk(out, TAG_MPMS, &raw)?;
    }
    if let Some(raw) = smokes {
        put_chunk(out, TAG_SMOKES, &raw)?;
    }
    for (&frame, snapshot) in &sim.cache.checkpoints {
        let mut raw = Vec::with_capacity(snapshot.len() + 4);
        put_i32(&mut raw, frame);
        raw.extend_from_slice(&snapshot.read()?);
        put_chunk(out, TAG_CHECKPOINT, &raw)?;
    }
    Ok(())
}

fn read_block(r: &mut Reader) -> Result<SolverBlock> {
    let key = r.u64()?;
    let setup_hash = r.u64()?;
    let name_len = r.u16()? as usize;
    let solver_name = String::from_utf8(r.take(name_len)?.to_vec())
        .map_err(|_| PhysicsError::Format("solver name is not UTF-8".into()))?;
    let frame_start = r.i32()?;
    let frame_end = r.i32()?;
    let frame_rate = FrameRate {
        num: r.u32()?,
        den: r.u32()?,
    };
    let mut cache = SimCache::default();
    let mut made_by = ComputePath::Cpu;
    let mut broken = None;
    let mut particles = None;
    let mut cloths = None;
    let mut flips = None;
    let mut mpms = None;
    let mut smokes = None;
    for _ in 0..r.u32()? {
        let (tag, raw) = read_chunk(r)?;
        match tag {
            TAG_MADE_BY => made_by = decode_made_by(&raw)?,
            TAG_FRAMES => decode_frames(&raw, &mut cache)?,
            TAG_BROKEN => broken = Some(raw),
            TAG_PARTICLES => particles = Some(raw),
            TAG_CLOTHS => cloths = Some(raw),
            TAG_FLIPS => flips = Some(raw),
            TAG_MPMS => mpms = Some(raw),
            TAG_SMOKES => smokes = Some(raw),
            TAG_CHECKPOINT => {
                let mut c = Reader::new(&raw);
                let frame = c.i32()?;
                cache.store_checkpoint(frame, c.rest().to_vec());
            }
            _ => {} // a later kind of chunk
        }
    }
    // The broken lists belong to frames, so they go on once all are read.
    if let Some(raw) = broken {
        decode_broken(&raw, &mut cache)?;
    }
    if let Some(raw) = particles {
        decode_particles(&raw, &mut cache)?;
    }
    if let Some(raw) = cloths {
        decode_cloths(&raw, &mut cache)?;
    }
    if let Some(raw) = flips {
        decode_flips(&raw, &mut cache)?;
    }
    if let Some(raw) = mpms {
        decode_mpms(&raw, &mut cache)?;
    }
    if let Some(raw) = smokes {
        decode_smokes(&raw, &mut cache)?;
    }
    cache.recount();
    Ok(SolverBlock {
        key,
        setup_hash,
        solver_name,
        frame_start,
        frame_end,
        frame_rate,
        made_by,
        cache,
    })
}

pub(crate) fn encode_made_by(path: &ComputePath) -> Vec<u8> {
    let mut raw = Vec::new();
    match path {
        ComputePath::Cpu => raw.push(PATH_CPU),
        ComputePath::Gpu { device, driver } => {
            raw.push(PATH_GPU);
            for text in [device, driver] {
                put_u16(&mut raw, text.len() as u16);
                raw.extend_from_slice(text.as_bytes());
            }
        }
    }
    raw
}

pub(crate) fn decode_made_by(raw: &[u8]) -> Result<ComputePath> {
    let mut r = Reader::new(raw);
    match r.take(1)?[0] {
        PATH_CPU => Ok(ComputePath::Cpu),
        PATH_GPU => {
            let mut text = || -> Result<String> {
                let len = r.u16()? as usize;
                String::from_utf8(r.take(len)?.to_vec())
                    .map_err(|_| PhysicsError::Format("device name is not UTF-8".into()))
            };
            let device = text()?;
            let driver = text()?;
            Ok(ComputePath::Gpu { device, driver })
        }
        other => format_error(&format!("unknown compute path {other}")),
    }
}

fn put_chunk(out: &mut Vec<u8>, tag: [u8; 4], raw: &[u8]) -> Result<()> {
    let packed = zstd::bulk::compress(raw, ZSTD_LEVEL)?;
    let (codec, payload) = if packed.len() < raw.len() {
        (CODEC_ZSTD, packed.as_slice())
    } else {
        (CODEC_STORED, raw)
    };
    out.extend_from_slice(&tag);
    out.extend_from_slice(&[codec, 0, 0, 0]);
    put_u64(out, payload.len() as u64);
    put_u64(out, raw.len() as u64);
    out.extend_from_slice(payload);
    Ok(())
}

fn read_chunk(r: &mut Reader) -> Result<([u8; 4], Vec<u8>)> {
    let tag: [u8; 4] = r.take(4)?.try_into().unwrap_or_default();
    let codec = r.take(4)?[0];
    let stored_len = r.u64()?;
    let raw_len = r.u64()?;
    let payload = r.take(usize::try_from(stored_len).unwrap_or(usize::MAX))?;
    let raw = match codec {
        CODEC_STORED => payload.to_vec(),
        CODEC_ZSTD => {
            // Streamed, so a damaged length can't ask for a huge buffer up front.
            let mut raw = Vec::new();
            zstd::stream::read::Decoder::new(payload)?
                .take(raw_len)
                .read_to_end(&mut raw)?;
            raw
        }
        other => return format_error(&format!("unknown chunk codec {other}")),
    };
    if raw.len() as u64 != raw_len {
        return format_error("a chunk is shorter than its header says");
    }
    Ok((tag, raw))
}

fn encode_frames(cache: &SimCache) -> Vec<u8> {
    let mut out = Vec::new();
    put_u32(&mut out, cache.frames.len() as u32);
    for (&frame, cached) in &cache.frames {
        put_i32(&mut out, frame);
        out.push(if cached.stale { FLAG_STALE } else { 0 });
        let bodies = &cached.solved().state.bodies;
        put_u32(&mut out, bodies.len() as u32);
        for b in bodies {
            put_u64(&mut out, b.id.0);
            put_f32s(&mut out, &b.pose.position);
            put_f32s(&mut out, &b.pose.rotation);
            put_f32s(&mut out, &b.velocity.linear);
            put_f32s(&mut out, &b.velocity.angular);
            out.push(if b.asleep { FLAG_ASLEEP } else { 0 });
        }
        let contacts = &cached.solved().contacts;
        put_u32(&mut out, contacts.len() as u32);
        for c in contacts {
            put_u64(&mut out, c.bodies[0].0);
            put_u64(&mut out, c.bodies[1].0);
            put_f32s(&mut out, &c.point);
            put_f32s(&mut out, &c.normal);
            put_f32s(&mut out, &[c.impulse]);
        }
    }
    out
}

fn decode_frames(raw: &[u8], cache: &mut SimCache) -> Result<()> {
    let mut r = Reader::new(raw);
    for _ in 0..r.u32()? {
        let frame = r.i32()?;
        let stale = r.u8()? & FLAG_STALE != 0;
        let bodies = (0..r.u32()?)
            .map(|_| read_body(&mut r))
            .collect::<Result<Vec<_>>>()?;
        let contacts = (0..r.u32()?)
            .map(|_| read_contact(&mut r))
            .collect::<Result<Vec<_>>>()?;
        let solved = SolvedFrame {
            state: FrameState {
                frame,
                bodies,
                broken: Vec::new(),
                flips: Vec::new(),
                particles: Vec::new(),
                cloths: Vec::new(),
                mpms: Vec::new(),
                smokes: Vec::new(),
            },
            contacts,
        };
        cache.frames.insert(frame, CachedFrame::new(solved, stale));
    }
    Ok(())
}

/// Per frame with broken constraints: frame `i32`, count `u32`, ids `u64`.
fn encode_broken(cache: &SimCache) -> Option<Vec<u8>> {
    let frames: Vec<(&i32, &CachedFrame)> = cache
        .frames
        .iter()
        .filter(|(_, f)| !f.solved().state.broken.is_empty())
        .collect();
    if frames.is_empty() {
        return None;
    }
    let mut out = Vec::new();
    put_u32(&mut out, frames.len() as u32);
    for (&frame, cached) in frames {
        let broken = &cached.solved().state.broken;
        put_i32(&mut out, frame);
        put_u32(&mut out, broken.len() as u32);
        for id in broken {
            put_u64(&mut out, id.0);
        }
    }
    Some(out)
}

fn decode_broken(raw: &[u8], cache: &mut SimCache) -> Result<()> {
    let mut r = Reader::new(raw);
    for _ in 0..r.u32()? {
        let frame = r.i32()?;
        let ids = (0..r.u32()?)
            .map(|_| r.u64().map(ConstraintId))
            .collect::<Result<Vec<_>>>()?;
        if let Some(cached) = cache.frames.get_mut(&frame) {
            cached.solved_mut().state.broken = ids;
        }
    }
    Ok(())
}

/// Frames with particles: `(frame, systems)` pairs, after a format byte.
fn encode_particles(cache: &SimCache) -> Result<Option<Vec<u8>>> {
    let frames: Vec<(i32, &Vec<ParticleFrame>)> = cache
        .frames
        .iter()
        .filter(|(_, f)| !f.solved().state.particles.is_empty())
        .map(|(&frame, f)| (frame, &f.solved().state.particles))
        .collect();
    if frames.is_empty() {
        return Ok(None);
    }
    let mut out = vec![PARTICLES_FORMAT];
    let body = postcard::to_stdvec(&frames)
        .map_err(|e| PhysicsError::Format(format!("particles: {e}")))?;
    out.extend_from_slice(&body);
    Ok(Some(out))
}

fn decode_particles(raw: &[u8], cache: &mut SimCache) -> Result<()> {
    let Some((&format, body)) = raw.split_first() else {
        return format_error("empty particle chunk");
    };
    if format != PARTICLES_FORMAT {
        return Ok(()); // a later format: the frames come in without particles
    }
    let frames: Vec<(i32, Vec<ParticleFrame>)> =
        postcard::from_bytes(body).map_err(|e| PhysicsError::Format(format!("particles: {e}")))?;
    for (frame, systems) in frames {
        if systems.iter().any(|s| !s.is_consistent()) {
            return format_error("a particle frame's lists differ in length");
        }
        if let Some(cached) = cache.frames.get_mut(&frame) {
            cached.solved_mut().state.particles = systems;
        }
    }
    Ok(())
}

/// Frames with cloth: `(frame, cloths)` pairs, after a format byte.
fn encode_cloths(cache: &SimCache) -> Result<Option<Vec<u8>>> {
    let frames: Vec<(i32, &Vec<ClothFrame>)> = cache
        .frames
        .iter()
        .filter(|(_, f)| !f.solved().state.cloths.is_empty())
        .map(|(&frame, f)| (frame, &f.solved().state.cloths))
        .collect();
    if frames.is_empty() {
        return Ok(None);
    }
    let mut out = vec![CLOTHS_FORMAT];
    let body =
        postcard::to_stdvec(&frames).map_err(|e| PhysicsError::Format(format!("cloth: {e}")))?;
    out.extend_from_slice(&body);
    Ok(Some(out))
}

fn decode_cloths(raw: &[u8], cache: &mut SimCache) -> Result<()> {
    let Some((&format, body)) = raw.split_first() else {
        return format_error("empty cloth chunk");
    };
    if format != CLOTHS_FORMAT {
        return Ok(()); // a later format: the frames come in without cloth
    }
    let frames: Vec<(i32, Vec<ClothFrame>)> =
        postcard::from_bytes(body).map_err(|e| PhysicsError::Format(format!("cloth: {e}")))?;
    for (frame, cloths) in frames {
        if cloths.iter().any(|c| !c.is_consistent()) {
            return format_error("a cloth frame's lists differ in length");
        }
        if let Some(cached) = cache.frames.get_mut(&frame) {
            cached.solved_mut().state.cloths = cloths;
        }
    }
    Ok(())
}

/// Frames with liquid: `(frame, domains)` pairs, after a format byte.
fn encode_flips(cache: &SimCache) -> Result<Option<Vec<u8>>> {
    let frames: Vec<(i32, &Vec<FlipFrame>)> = cache
        .frames
        .iter()
        .filter(|(_, f)| !f.solved().state.flips.is_empty())
        .map(|(&frame, f)| (frame, &f.solved().state.flips))
        .collect();
    if frames.is_empty() {
        return Ok(None);
    }
    let mut out = vec![FLIPS_FORMAT];
    let body =
        postcard::to_stdvec(&frames).map_err(|e| PhysicsError::Format(format!("liquid: {e}")))?;
    out.extend_from_slice(&body);
    Ok(Some(out))
}

fn decode_flips(raw: &[u8], cache: &mut SimCache) -> Result<()> {
    let Some((&format, body)) = raw.split_first() else {
        return format_error("empty liquid chunk");
    };
    let Some(frames) = flip_frames(format, body)? else {
        return Ok(()); // a later format: the frames come in without liquid
    };
    for (frame, flips) in frames {
        if flips.iter().any(|f| !f.is_consistent()) {
            return format_error("a liquid frame's lists differ in length");
        }
        if let Some(cached) = cache.frames.get_mut(&frame) {
            cached.solved_mut().state.flips = flips;
        }
    }
    Ok(())
}

/// Each frame's liquid domains.
pub(crate) type FlipFrames = Vec<(i32, Vec<FlipFrame>)>;

/// The `(frame, domains)` pairs of a liquid chunk's body in `format`, or
/// `None` for a format this reader doesn't know.
pub(crate) fn flip_frames(format: u8, body: &[u8]) -> Result<Option<FlipFrames>> {
    let error = |e: postcard::Error| PhysicsError::Format(format!("liquid: {e}"));
    Ok(Some(match format {
        FLIPS_FORMAT => postcard::from_bytes(body).map_err(error)?,
        FLIPS_FORMAT_NO_AFFINE => upgrade::<FlipFrameNoAffine>(body).map_err(error)?,
        FLIPS_FORMAT_NO_REST => upgrade::<FlipFrameNoRest>(body).map_err(error)?,
        FLIPS_FORMAT_NO_INTERIOR => upgrade::<FlipFrameNoInterior>(body).map_err(error)?,
        _ => return Ok(None),
    }))
}

/// Reads a liquid chunk's body written in an older layout `T`.
fn upgrade<T>(body: &[u8]) -> std::result::Result<FlipFrames, postcard::Error>
where
    T: serde::de::DeserializeOwned + Into<FlipFrame>,
{
    let old: Vec<(i32, Vec<T>)> = postcard::from_bytes(body)?;
    Ok(old
        .into_iter()
        .map(|(frame, flips)| (frame, flips.into_iter().map(Into::into).collect()))
        .collect())
}

/// A liquid frame as format 3 wrote it, before the narrow band.
#[derive(serde::Deserialize)]
struct FlipFrameNoInterior {
    flip: crate::flip::FlipId,
    ids: Vec<u64>,
    positions: Vec<[f32; 3]>,
    velocities: Vec<[f32; 3]>,
    affine: Vec<[f32; 9]>,
    rest: Vec<[f32; 3]>,
    rest_distortion: Vec<f32>,
    next_id: u64,
    particle_volume: f32,
    voxel_size: f32,
}

impl From<FlipFrameNoInterior> for FlipFrame {
    fn from(f: FlipFrameNoInterior) -> FlipFrame {
        FlipFrame {
            flip: f.flip,
            ids: f.ids,
            positions: f.positions,
            velocities: f.velocities,
            affine: f.affine,
            rest: f.rest,
            rest_distortion: f.rest_distortion,
            next_id: f.next_id,
            particle_volume: f.particle_volume,
            voxel_size: f.voxel_size,
            ..FlipFrame::default()
        }
    }
}

/// A liquid frame as format 2 wrote it, before rest layers.
#[derive(serde::Deserialize)]
struct FlipFrameNoRest {
    flip: crate::flip::FlipId,
    ids: Vec<u64>,
    positions: Vec<[f32; 3]>,
    velocities: Vec<[f32; 3]>,
    affine: Vec<[f32; 9]>,
    next_id: u64,
    particle_volume: f32,
    voxel_size: f32,
}

impl From<FlipFrameNoRest> for FlipFrame {
    fn from(f: FlipFrameNoRest) -> FlipFrame {
        FlipFrame {
            flip: f.flip,
            ids: f.ids,
            positions: f.positions,
            velocities: f.velocities,
            affine: f.affine,
            rest: Vec::new(),
            rest_distortion: Vec::new(),
            next_id: f.next_id,
            particle_volume: f.particle_volume,
            voxel_size: f.voxel_size,
            ..FlipFrame::default()
        }
    }
}

/// A liquid frame as format 1 wrote it, before APIC.
#[derive(serde::Deserialize)]
struct FlipFrameNoAffine {
    flip: crate::flip::FlipId,
    ids: Vec<u64>,
    positions: Vec<[f32; 3]>,
    velocities: Vec<[f32; 3]>,
    next_id: u64,
    particle_volume: f32,
    voxel_size: f32,
}

impl From<FlipFrameNoAffine> for FlipFrame {
    fn from(f: FlipFrameNoAffine) -> FlipFrame {
        FlipFrame {
            flip: f.flip,
            ids: f.ids,
            positions: f.positions,
            velocities: f.velocities,
            affine: Vec::new(),
            rest: Vec::new(),
            rest_distortion: Vec::new(),
            next_id: f.next_id,
            particle_volume: f.particle_volume,
            voxel_size: f.voxel_size,
            ..FlipFrame::default()
        }
    }
}

/// Frames with material points: `(frame, bodies)` pairs, after a format
/// byte.
fn encode_mpms(cache: &SimCache) -> Result<Option<Vec<u8>>> {
    let frames: Vec<(i32, &Vec<MpmFrame>)> = cache
        .frames
        .iter()
        .filter(|(_, f)| !f.solved().state.mpms.is_empty())
        .map(|(&frame, f)| (frame, &f.solved().state.mpms))
        .collect();
    if frames.is_empty() {
        return Ok(None);
    }
    let mut out = vec![MPMS_FORMAT];
    let body = postcard::to_stdvec(&frames)
        .map_err(|e| PhysicsError::Format(format!("material points: {e}")))?;
    out.extend_from_slice(&body);
    Ok(Some(out))
}

fn decode_mpms(raw: &[u8], cache: &mut SimCache) -> Result<()> {
    let Some((&format, body)) = raw.split_first() else {
        return format_error("empty material point chunk");
    };
    let Some(frames) = mpm_frames(format, body)? else {
        return Ok(()); // a later format: the frames come in without them
    };
    for (frame, mpms) in frames {
        if mpms.iter().any(|m| !m.is_consistent()) {
            return format_error("a material point frame's lists differ in length");
        }
        if let Some(cached) = cache.frames.get_mut(&frame) {
            cached.solved_mut().state.mpms = mpms;
        }
    }
    Ok(())
}

/// Each frame's material bodies.
pub(crate) type MpmFrames = Vec<(i32, Vec<MpmFrame>)>;

/// The `(frame, bodies)` pairs of a material point chunk's body in
/// `format`, or `None` for a format this reader doesn't know.
pub(crate) fn mpm_frames(format: u8, body: &[u8]) -> Result<Option<MpmFrames>> {
    let error = |e: postcard::Error| PhysicsError::Format(format!("material points: {e}"));
    Ok(Some(match format {
        MPMS_FORMAT => postcard::from_bytes(body).map_err(error)?,
        MPMS_FORMAT_NO_REST => {
            let old: Vec<(i32, Vec<MpmFrameNoRest>)> = postcard::from_bytes(body).map_err(error)?;
            old.into_iter()
                .map(|(frame, mpms)| (frame, mpms.into_iter().map(MpmFrame::from).collect()))
                .collect()
        }
        _ => return Ok(None),
    }))
}

/// A material point frame as format 1 wrote it, before rest layers.
#[derive(serde::Deserialize)]
struct MpmFrameNoRest {
    mpm: crate::mpm::MpmId,
    ids: Vec<u32>,
    positions: Vec<[f32; 3]>,
    velocities: Vec<[f32; 3]>,
    affine: Vec<[f32; 9]>,
    deformation: Vec<[f32; 9]>,
    plastic: Vec<f32>,
}

impl From<MpmFrameNoRest> for MpmFrame {
    fn from(m: MpmFrameNoRest) -> MpmFrame {
        MpmFrame {
            mpm: m.mpm,
            ids: m.ids,
            positions: m.positions,
            velocities: m.velocities,
            affine: m.affine,
            deformation: m.deformation,
            plastic: m.plastic,
            rest: Vec::new(),
            rest_distortion: Vec::new(),
        }
    }
}

/// Frames with smoke: `(frame, domains)` pairs, after a format byte.
fn encode_smokes(cache: &SimCache) -> Result<Option<Vec<u8>>> {
    let frames: Vec<(i32, &Vec<SmokeFrame>)> = cache
        .frames
        .iter()
        .filter(|(_, f)| !f.solved().state.smokes.is_empty())
        .map(|(&frame, f)| (frame, &f.solved().state.smokes))
        .collect();
    if frames.is_empty() {
        return Ok(None);
    }
    let mut out = vec![SMOKES_FORMAT];
    let body =
        postcard::to_stdvec(&frames).map_err(|e| PhysicsError::Format(format!("smoke: {e}")))?;
    out.extend_from_slice(&body);
    Ok(Some(out))
}

fn decode_smokes(raw: &[u8], cache: &mut SimCache) -> Result<()> {
    let Some((&format, body)) = raw.split_first() else {
        return format_error("empty smoke chunk");
    };
    if format != SMOKES_FORMAT {
        return Ok(()); // a later format: the frames come in without smoke
    }
    let frames: Vec<(i32, Vec<SmokeFrame>)> =
        postcard::from_bytes(body).map_err(|e| PhysicsError::Format(format!("smoke: {e}")))?;
    for (frame, smokes) in frames {
        if smokes.iter().any(|s| !s.is_consistent()) {
            return format_error("a smoke frame's channels don't fit its box");
        }
        if let Some(cached) = cache.frames.get_mut(&frame) {
            cached.solved_mut().state.smokes = smokes;
        }
    }
    Ok(())
}

fn read_body(r: &mut Reader) -> Result<BodyState> {
    let id = BodyId(r.u64()?);
    let position = r.f32s()?;
    let rotation = r.f32s()?;
    let linear = r.f32s()?;
    let angular = r.f32s()?;
    let asleep = r.u8()? & FLAG_ASLEEP != 0;
    Ok(BodyState {
        id,
        pose: Pose { position, rotation },
        velocity: Velocity { linear, angular },
        asleep,
    })
}

fn read_contact(r: &mut Reader) -> Result<Contact> {
    let bodies = [BodyId(r.u64()?), BodyId(r.u64()?)];
    let point = r.f32s()?;
    let normal = r.f32s()?;
    let [impulse] = r.f32s()?;
    Ok(Contact {
        bodies,
        point,
        normal,
        impulse,
    })
}

fn format_error<T>(message: &str) -> Result<T> {
    Err(PhysicsError::Format(message.into()))
}

fn put_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn put_i32(out: &mut Vec<u8>, v: i32) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn put_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn put_f32s(out: &mut Vec<u8>, values: &[f32]) {
    for v in values {
        out.extend_from_slice(&v.to_le_bytes());
    }
}

/// Reads little-endian values off a byte slice, failing (not panicking) at
/// the end.
struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Reader { bytes }
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        if n > self.bytes.len() {
            return format_error("the file ends early");
        }
        let (head, tail) = self.bytes.split_at(n);
        self.bytes = tail;
        Ok(head)
    }
    fn rest(&mut self) -> &'a [u8] {
        std::mem::take(&mut self.bytes)
    }
    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut a = [0; N];
        a.copy_from_slice(self.take(N)?);
        Ok(a)
    }
    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.array()?))
    }
    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.array()?))
    }
    fn i32(&mut self) -> Result<i32> {
        Ok(i32::from_le_bytes(self.array()?))
    }
    fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.array()?))
    }
    fn f32s<const N: usize>(&mut self) -> Result<[f32; N]> {
        let mut values = [0.0; N];
        for v in &mut values {
            *v = f32::from_le_bytes(self.array()?);
        }
        Ok(values)
    }
}
