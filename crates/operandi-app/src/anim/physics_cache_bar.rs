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

/// Event ticks over the cache bar (physics stage 3).
const EVENT_TICK_HEIGHT: f32 = 4.0;
/// An impact (provisional colour, PHYS-Q12).
const IMPACT_COLOR: Color32 = Color32::from_rgb(210, 210, 220);
/// A constraint that broke (provisional colour).
const BROKE_COLOR: Color32 = Color32::from_rgb(220, 80, 70);

/// The solvers' events as short ticks just above the cache bar: one per
/// frame with an impact, red where a constraint broke.
pub(crate) fn paint_event_ticks(
    painter: &egui::Painter,
    ruler: Rect,
    events: &[operandi_core::physics_forces::PhysicsEvent],
    x_of: impl Fn(f64) -> f32,
) {
    use operandi_core::physics_forces::EventKind;
    let y1 = ruler.max.y - CACHE_BAR_HEIGHT;
    let y0 = y1 - EVENT_TICK_HEIGHT;
    // One tick per frame; a break wins over an impact.
    let mut frames: std::collections::BTreeMap<i64, bool> = std::collections::BTreeMap::new();
    for e in events {
        let broke = matches!(e.kind, EventKind::Broke { .. });
        *frames.entry(e.frame).or_default() |= broke;
    }
    for (frame, broke) in frames {
        let x = x_of(frame as f64);
        if !(ruler.min.x..=ruler.max.x).contains(&x) {
            continue;
        }
        let color = if broke { BROKE_COLOR } else { IMPACT_COLOR };
        painter.line_segment([pos2(x, y0), pos2(x, y1)], Stroke::new(1.5f32, color));
    }
}
