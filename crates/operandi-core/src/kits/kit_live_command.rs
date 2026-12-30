//! Live sessions drawn by a kit's command (`[[renderer]]` with
//! `live_command`; docs/guide/src/kits/renderers.md, "Draw live with a
//! command"), for a renderer that is a program of its own.
//!
//! Operandi runs `<kit>.<command> session:<folder>` once per session. The
//! lines a helper gets on stdin and prints on stdout go through files of the
//! folder instead, so the kit's Python may run in any process:
//!
//! ```text
//! session.json     what the session is (SessionFile)
//! orders-1.jsonl   what Operandi says, a JSON object a line; the last line
//!                  of a full file is {"cmd": "more"}: orders-2.jsonl is next
//! report.txt       what the kit says, as a helper's stdout
//! ```
//!
//! Besides a helper's lines the kit can say `picture: <view> <scene>
//! <finished> <file>`, a picture its renderer saved in the folder, and ends
//! with `done:` or `failed: <why>`.
use super::kit_live::{LiveFrame, Shared, lock, read_line, show};
use super::kit_progress::OutputTail;
use super::kit_render::{HELPER_PROTOCOL, KitRenderer};
use super::kit_render_job::{End, REPORT_FILE, end_line};
use crate::Result;
use crate::render_settings::SettingValue;
use serde::Serialize;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const SESSION_FILE: &str = "session.json";
/// How often the report is looked at while a session runs.
const POLL: Duration = Duration::from_millis(10);
/// An orders file this long is followed by a new one: a view turned for an
/// hour mustn't fill the disk.
const ORDERS_FILE_BYTES: usize = 1 << 20;

/// session.json.
#[derive(Serialize)]
struct SessionFile<'a> {
    protocol: u32,
    /// The scene's id for `operandi.scene.snapshot job:<id>`; `None` when
    /// the kit gets render snapshots.
    id: Option<&'a str>,
    kit: &'a str,
    renderer: &'a str,
    cache: &'a Path,
}

/// A picture's width, height and linear RGBA, top row first.
pub type ReadPicture = fn(&Path) -> Result<(u32, u32, Vec<f32>)>;
static READ_PICTURE: OnceLock<ReadPicture> = OnceLock::new();

/// How `picture:` files are read; the crate that reads EXR says.
pub fn set_picture_reader(read: ReadPicture) {
    let _ = READ_PICTURE.set(read);
}

/// Operandi's side of a session a command draws.
pub(super) struct CommandLink {
    folder: PathBuf,
    orders: Option<std::fs::File>,
    /// Which orders file is written, and how much of it is.
    file: u32,
    written: usize,
    /// Go with every scene.
    pub(super) settings: BTreeMap<String, SettingValue>,
    grace: Duration,
    reading: Arc<AtomicBool>,
}

fn orders_path(folder: &Path, file: u32) -> PathBuf {
    folder.join(format!("orders-{file}.jsonl"))
}

impl CommandLink {
    /// Makes the session's files in `folder` and reads the kit's report into
    /// `shared` from now on.
    pub(super) fn start(
        renderer: &KitRenderer,
        folder: &Path,
        scene_id: Option<&str>,
        shared: &Arc<Mutex<Shared>>,
    ) -> Result<Self> {
        let cant = |e: std::io::Error| format!("{}: can't start: {e}", renderer.label);
        std::fs::create_dir_all(&renderer.cache_dir).map_err(cant)?;
        let session = SessionFile {
            protocol: HELPER_PROTOCOL,
            id: scene_id,
            kit: &renderer.kit_id,
            renderer: &renderer.name,
            cache: &renderer.cache_dir,
        };
        let text = serde_json::to_string_pretty(&session).map_err(|e| e.to_string())?;
        let orders = std::fs::File::create(orders_path(folder, 1)).map_err(cant)?;
        std::fs::write(folder.join(SESSION_FILE), text).map_err(cant)?;
        let reading = Arc::new(AtomicBool::new(true));
        let (going, shared, report) = (reading.clone(), shared.clone(), folder.to_owned());
        std::thread::Builder::new()
            .name("live-command-reader".into())
            .spawn(move || read_report(&report, &shared, &going))
            .map_err(cant)?;
        Ok(Self {
            folder: folder.to_owned(),
            orders: Some(orders),
            file: 1,
            written: 0,
            settings: BTreeMap::new(),
            grace: renderer.cancel_grace,
            reading,
        })
    }

    pub(super) fn send(&mut self, order: &serde_json::Value) {
        let mut order = order.clone();
        if order["cmd"] == "scene" {
            order["settings"] = serde_json::json!(self.settings);
        }
        self.write(&order);
        if self.written >= ORDERS_FILE_BYTES {
            // The next file is there before the line that sends the kit to it.
            let next = std::fs::File::create(orders_path(&self.folder, self.file + 1));
            self.write(&serde_json::json!({ "cmd": "more" }));
            self.orders = next.ok();
            self.file += 1;
            self.written = 0;
        }
    }

    fn write(&mut self, order: &serde_json::Value) {
        let line = format!("{order}\n");
        // A folder that has gone shows as a session that ended.
        if let Some(f) = &mut self.orders
            && f.write_all(line.as_bytes()).is_ok()
        {
            self.written += line.len();
        }
    }

    /// The session was told to quit: wait a moment for the kit to end it.
    pub(super) fn stop(&mut self, shared: &Mutex<Shared>) {
        self.orders = None;
        let asked = Instant::now();
        while lock(shared).ended.is_none() && asked.elapsed() < self.grace {
            std::thread::sleep(POLL);
        }
        self.reading.store(false, Ordering::Relaxed);
    }
}

/// Reads the kit's report until the session ends.
fn read_report(folder: &Path, shared: &Mutex<Shared>, going: &AtomicBool) {
    let report = folder.join(REPORT_FILE);
    let mut tail = OutputTail::default();
    while going.load(Ordering::Relaxed) {
        for line in tail.new_lines(&report) {
            if let Some(end) = end_line(&line) {
                lock(shared).ended = Some(match end {
                    End::Failed(why) if !why.is_empty() => why,
                    _ => "the kit stopped drawing".to_owned(),
                });
                return;
            }
            match line.strip_prefix("picture:") {
                Some(rest) => {
                    // One that can't be read is skipped; the next comes soon.
                    if let Some(frame) = picture(folder, rest.trim()) {
                        show(shared, frame);
                    }
                }
                None => read_line(shared, &line),
            }
        }
        std::thread::sleep(POLL);
    }
}

/// `<view> <scene> <finished> <file>` as a picture; the file is one of the
/// session's folder.
fn picture(folder: &Path, line: &str) -> Option<LiveFrame> {
    let mut parts = line.splitn(4, ' ');
    let mut number = || parts.next()?.parse::<u64>().ok();
    let (view_seq, scene_seq, finished) = (number()?, number()?, number()?);
    let name = Path::new(parts.next()?.trim());
    if name.file_name() != Some(name.as_os_str()) {
        return None;
    }
    let (width, height, rgba) = READ_PICTURE.get()?(&folder.join(name)).ok()?;
    let depth = f32::MAX.to_le_bytes();
    Some(LiveFrame {
        sequence: 0,
        width,
        height,
        view_seq,
        scene_seq,
        converged: finished == 1,
        rgba: srgb(&rgba),
        depth: depth.repeat(width as usize * height as usize),
    })
}

/// Linear RGBA as the 8-bit sRGB a live picture holds.
fn srgb(linear: &[f32]) -> Vec<u8> {
    let byte = |v: f32| (v.clamp(0., 1.) * 255. + 0.5) as u8;
    let encode = |v: f32| {
        byte(if v <= 0.003_130_8 {
            v * 12.92
        } else {
            1.055 * v.powf(1. / 2.4) - 0.055
        })
    };
    linear
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [encode(p[0]), encode(p[1]), encode(p[2]), byte(p[3])])
        .collect()
}
