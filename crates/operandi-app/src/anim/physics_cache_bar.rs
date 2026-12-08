//! The physics cache bar under the timeline's ruler (physics handoff
//! spec, stage 0): which frames each Dynamics Solver has simulated.
use crate::*;
use operandi_core::physics_runtime::{CacheBar, FrameStatus};

/// The cache bar's height under the ruler, in points.
const CACHE_BAR_HEIGHT: f32 = 3.0;
/// Simulated frames on the cache bar (provisional colour, PHYS-Q08).
const VALID_COLOR: Color32 = Color32::from_rgb(86, 170, 110);
/// Frames simulated before the last setup change (provisional colour).
const STALE_COLOR: Color32 = Color32::from_rgb(200, 150, 60);

/// The cache bar: a thin strip along the bottom of the timeline's ruler,
/// green where frames are simulated, amber where a change made them out
/// of date, empty where nothing is cached. `x_of` turns a frame into x.
pub(crate) fn paint_cache_bars(
    painter: &egui::Painter,
    ruler: Rect,
    bars: &[CacheBar],
    x_of: impl Fn(f64) -> f32,
) {
    let y1 = ruler.max.y;
    let y0 = y1 - CACHE_BAR_HEIGHT;
    for bar in bars {
        // Runs of one status, painted as one rectangle each.
        let mut i = 1;
        while i < bar.frames.len() {
            let status = bar.frames[i];
            let mut j = i + 1;
            while j < bar.frames.len() && bar.frames[j] == status {
                j += 1;
            }
            let color = match status {
                FrameStatus::Valid => Some(VALID_COLOR),
                FrameStatus::Stale => Some(STALE_COLOR),
                FrameStatus::Missing => None,
            };
            if let Some(color) = color {
                let from = x_of((bar.start + i as i64) as f64 - 0.5).max(ruler.min.x);
                let to = x_of((bar.start + j as i64) as f64 - 0.5).min(ruler.max.x);
                if to > from {
                    painter.rect_filled(
                        Rect::from_min_max(pos2(from, y0), pos2(to, y1)),
                        CornerRadius::ZERO,
                        color,
                    );
                }
            }
            i = j;
        }
    }
}
