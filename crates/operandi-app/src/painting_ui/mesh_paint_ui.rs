//! Mesh Paint and Mesh Paint Instance in the app (missing-tools-g6
//! G6-MESH-PAINT v1): the placer. A Create-tab utility like Retopo
//! Sketch: presses and drags on the target (the active mesh) become
//! surface points, and each click or stroke is one core `MeshPaint`
//! command (one undo step, MP-16; operandi-core mesh_paint.rs places and
//! copies).
//!
//! The copies show while the press is held (#265): every change to the
//! gesture shows the scene the release would make (`mesh_paint_show`),
//! from the scene before the press, which the gesture keeps. Nothing is
//! recorded until the release, which puts that scene back and runs the
//! command, so the step is the same copies the preview showed.
//!
//! Paint modes (MP-03..08): Slide (press, drag to slide, release; Ctrl
//! first: the drag sizes it), Strokes (copies scattered in the brush
//! circle along the stroke), Drop / Drop (no Scale) (click; drag scales and
//! turns it about the normal), Linear (A to B), Array (a rectangle's grid)
//! and Radial (a ring from the centre out to the drag point). Shift snaps
//! Linear and Radial to 45° steps and makes Array's rectangle square.
use crate::create_utility::{Utility, UtilityDrag};
use crate::*;
use operandi_core::mesh_paint::{MeshPaintSettings, MeshPaintStroke, PaintMode, PaintPoint, Rng};

/// A Mesh Paint gesture in progress.
#[derive(Clone, Debug, Default)]
pub(crate) struct Gesture {
    /// Where the press was, on screen.
    pub start: Pos2,
    /// The pointer now.
    pub at: Pos2,
    /// Ctrl was held at the press (Slide: the drag sizes the copy).
    pub sizing: bool,
    pub shift: bool,
    /// Strokes: the points so far and the last dab's screen place.
    pub points: Vec<PaintPoint>,
    pub last_dab: Option<Pos2>,
    pub seed: u64,
    /// The scene from before the press while the stroke's copies are
    /// shown in the editor (#265). Rays hit this, not the shown copies, so
    /// a stroke never paints onto its own copies.
    pub base: Option<operandi_core::Scene>,
    /// The target's evaluated surface from before the press. Keep it while
    /// dragging even if the viewport's cache now holds the shown copies.
    surface: std::cell::OnceCell<Option<operandi_core::Mesh>>,
}

/// A fresh seed per stroke; it is stored in the command, so undo, redo and
/// reopen replay the same copies.
fn seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64)
}

impl Operandi {
    fn mesh_paint_settings(&self) -> Option<MeshPaintSettings> {
        match self.utility {
            Some(Utility::MeshPaint(s)) => Some(s),
            _ => None,
        }
    }

    /// Another scene became the edited one: item ids repeat between scenes,
    /// so the mesh and the group picked to copy don't carry over.
    pub(crate) fn mesh_paint_forget_picks(&mut self) {
        let live = match &mut self.utility {
            Some(Utility::MeshPaint(s)) => Some(s),
            _ => None,
        };
        for s in live.into_iter().chain(self.mesh_paint_memory.as_mut()) {
            s.source_mesh = None;
            s.source_group = None;
        }
    }

    /// The scene being painted on: the one from before the press while the
    /// stroke's copies are shown.
    fn mesh_paint_scene(&self) -> &operandi_core::Scene {
        self.mesh_paint.base.as_ref().unwrap_or(&self.editor.scene)
    }

    /// The target's surface under `pos` (MP-02): point and normal.
    fn mesh_paint_hit(&self, pos: Pos2, r: Rect) -> Option<(DVec3, DVec3)> {
        let scene = self.mesh_paint_scene();
        let target = scene.active()?;
        let surface = self.mesh_paint.surface.get_or_init(|| {
            self.subdivision_cache
                .smooth(target)
                .map(|surface| surface.mesh.clone())
        });
        let mesh = surface.as_ref().unwrap_or(&target.mesh);
        let world = scene.world_matrix(target.id).ok()?;
        let (origin, dir) = self.camera.ray(pos, r);
        operandi_core::mesh_paint::surface_hit_on_mesh(mesh, world, origin, dir)
    }

    /// #265: show what the release would place now. The editor's scene
    /// becomes the scene from before the press plus the stroke's copies;
    /// nothing is recorded.
    fn mesh_paint_show(&mut self, r: Rect) {
        let Some(s) = self.mesh_paint_settings() else {
            return;
        };
        let stroke = self.mesh_paint_stroke(&s, &self.mesh_paint, r);
        let base = match self.mesh_paint.base.take() {
            Some(base) => base,
            None => self.editor.scene.clone(),
        };
        self.editor.scene = base.clone();
        if let Some(stroke) = stroke
            && let Ok(Some(shown)) = self.editor.mesh_paint_preview(&stroke)
        {
            self.editor.scene = shown;
        }
        self.mesh_paint.base = Some(base);
    }

    /// Put back the scene from before the press, if the stroke's copies are
    /// showing. Every command does this first (`run_ok`), so nothing ever
    /// runs on or records the preview; the next drag shows it again.
    pub(crate) fn mesh_paint_set_aside(&mut self) {
        self.mesh_paint.surface.take();
        if let Some(base) = self.mesh_paint.base.take() {
            self.editor.scene = base;
        }
    }

    /// The press ended some other way (focus lost, a dialog): like a
    /// sculpt or paint stroke, the stroke keeps what it painted.
    pub(crate) fn finish_mesh_paint_stroke(&mut self) {
        if self.mesh_paint.seed != 0 {
            let r = self.viewport_rect;
            self.mesh_paint_release(r);
        }
    }

    /// The brush radius in world units at `at` (Adaptive size).
    fn brush_world(&self, s: &MeshPaintSettings, pos: Pos2, at: DVec3, r: Rect) -> f64 {
        let (o, a) = self.camera.ray(pos, r);
        let (_, b) = self.camera.ray(pos + vec2(s.brush_size as f32, 0.), r);
        let depth = (at - o).length();
        (a - b).length() * depth
    }

    /// A press with Mesh Paint on.
    pub(crate) fn mesh_paint_press(
        &mut self,
        pos: Pos2,
        r: Rect,
        mods: Modifiers,
    ) -> input::GestureKind {
        let Some(s) = self.mesh_paint_settings() else {
            return input::GestureKind::Blocked;
        };
        if let Err(why) = self.editor.scene.mesh_paint_sources(&s) {
            self.status = why;
            return input::GestureKind::Blocked;
        }
        self.mesh_paint = Gesture {
            start: pos,
            at: pos,
            sizing: mods.ctrl || mods.mac_cmd,
            shift: mods.shift,
            points: Vec::new(),
            last_dab: None,
            seed: seed(),
            base: None,
            surface: Default::default(),
        };
        if s.mode == PaintMode::Strokes {
            self.mesh_paint_dab(pos, r);
        }
        // #265: the copy shows from the press (Slide: where it lands).
        self.mesh_paint_show(r);
        input::GestureKind::Utility(UtilityDrag::MeshPaint)
    }

    pub(crate) fn mesh_paint_drag(&mut self, pos: Pos2, r: Rect) {
        let moved = self.mesh_paint.at != pos;
        self.mesh_paint.at = pos;
        let changed = if self.mesh_paint_settings().map(|s| s.mode) == Some(PaintMode::Strokes) {
            // Strokes: only a new dab changes what is placed.
            self.mesh_paint_dab(pos, r)
        } else {
            moved
        };
        // A command set the copies aside: show them again.
        if changed || self.mesh_paint.base.is_none() {
            self.mesh_paint_show(r);
        }
    }

    /// Strokes (MP-04): once the pointer has gone a brush radius, scatter
    /// copies at random in the brush circle (Brush Density: up to one per
    /// 10 % per dab, a reading); each point's falloff is 1 at the centre,
    /// 0 at the edge; the heading is the stroke's direction. True when it
    /// dabbed.
    fn mesh_paint_dab(&mut self, pos: Pos2, r: Rect) -> bool {
        let Some(s) = self.mesh_paint_settings() else {
            return false;
        };
        let radius = s.brush_size.max(1.) as f32;
        if let Some(last) = self.mesh_paint.last_dab
            && last.distance(pos) < radius
        {
            return false;
        }
        let heading = self.mesh_paint.last_dab.and_then(|last| {
            let a = self.mesh_paint_hit(last, r)?.0;
            let b = self.mesh_paint_hit(pos, r)?.0;
            (b - a).try_normalize()
        });
        self.mesh_paint.last_dab = Some(pos);
        let mut rng = Rng(self.mesh_paint.seed ^ (self.mesh_paint.points.len() as u64 + 1));
        let count = ((s.brush_density / 10.).round() as usize).max(1);
        for _ in 0..count {
            // Even over the circle's area.
            let d = rng.unit().sqrt();
            let a = rng.unit() * std::f64::consts::TAU;
            let at = pos + vec2((a.cos() * d) as f32, (a.sin() * d) as f32) * radius;
            if let Some((p, n)) = self.mesh_paint_hit(at, r) {
                let mut pt = PaintPoint::at(p, n);
                pt.falloff = 1. - d;
                pt.heading = heading;
                self.mesh_paint.points.push(pt);
            }
        }
        true
    }

    /// Release: the click or stroke becomes one command, run on the scene
    /// from before the press (the preview set aside first).
    pub(crate) fn mesh_paint_release(&mut self, r: Rect) {
        self.mesh_paint_set_aside();
        let Some(s) = self.mesh_paint_settings() else {
            self.mesh_paint = Gesture::default();
            return;
        };
        let g = std::mem::take(&mut self.mesh_paint);
        let Some(stroke) = self.mesh_paint_stroke(&s, &g, r) else {
            self.status = "Mesh Paint: paint on the selected mesh's surface".into();
            return;
        };
        let count = stroke.points.len();
        if self.run_ok(Command::MeshPaint(Box::new(stroke))) {
            self.status = format!(
                "{}: {count} placed",
                if s.replicas {
                    "Mesh Paint Instancer"
                } else if s.instances {
                    "Mesh Paint Instance"
                } else {
                    "Mesh Paint"
                }
            );
        }
    }

    /// What gesture `g` places in its paint mode, as the command's stroke;
    /// `None` when none of its points is on the target.
    fn mesh_paint_stroke(
        &self,
        s: &MeshPaintSettings,
        g: &Gesture,
        r: Rect,
    ) -> Option<MeshPaintStroke> {
        let s = *s;
        let (from, to) = (g.start, g.at);
        let screen_points: Vec<(Pos2, Option<Vec2>)> = match s.mode {
            PaintMode::Strokes => Vec::new(),
            PaintMode::Slide | PaintMode::Drop | PaintMode::DropNoScale => {
                let at = if s.mode == PaintMode::Slide && !g.sizing {
                    to
                } else {
                    from
                };
                vec![(at, None)]
            }
            PaintMode::Linear => {
                let to = if g.shift { snap45(from, to) } else { to };
                let n = s.linear_count.max(1);
                (0..n)
                    .map(|i| {
                        let t = if n == 1 {
                            0.
                        } else {
                            i as f32 / (n - 1) as f32
                        };
                        (from + (to - from) * t, Some(to - from))
                    })
                    .collect()
            }
            PaintMode::Array => {
                let mut to = to;
                if g.shift {
                    let d = to - from;
                    let side = d.x.abs().max(d.y.abs());
                    to = from + vec2(side * d.x.signum(), side * d.y.signum());
                }
                let [nx, ny] = s.array_count.map(|c| c.max(1));
                let mut out = Vec::new();
                for j in 0..ny {
                    for i in 0..nx {
                        let fx = if nx == 1 {
                            0.5
                        } else {
                            i as f32 / (nx - 1) as f32
                        };
                        let fy = if ny == 1 {
                            0.5
                        } else {
                            j as f32 / (ny - 1) as f32
                        };
                        out.push((
                            pos2(from.x + (to.x - from.x) * fx, from.y + (to.y - from.y) * fy),
                            None,
                        ));
                    }
                }
                out
            }
            PaintMode::Radial => {
                let to = if g.shift { snap45(from, to) } else { to };
                let v = to - from;
                let n = s.radial_count.max(1);
                let start = v.y.atan2(v.x);
                (0..n)
                    .map(|i| {
                        let a = start + std::f32::consts::TAU * i as f32 / n as f32;
                        (from + vec2(a.cos(), a.sin()) * v.length(), None)
                    })
                    .collect()
            }
        };
        let mut points = g.points.clone();
        for (at, along) in screen_points {
            let Some((p, n)) = self.mesh_paint_hit(at, r) else {
                continue;
            };
            let mut pt = PaintPoint::at(p, n);
            if let Some(along) = along
                && let (Some(a), Some(b)) = (
                    self.mesh_paint_hit(from, r),
                    self.mesh_paint_hit(from + along, r),
                )
            {
                pt.heading = (b.0 - a.0).try_normalize();
            }
            let drag = to - from;
            match s.mode {
                // MP-05: the drag scales (by its length) and turns it.
                PaintMode::Drop | PaintMode::DropNoScale if drag.length() > 2. => {
                    pt.spin = -f64::from(drag.y.atan2(drag.x));
                    if s.mode == PaintMode::Drop {
                        pt.scale = 1. + f64::from(drag.length()) / 100.;
                    }
                }
                // MP-03: Ctrl first, the drag sizes it.
                PaintMode::Slide if g.sizing => {
                    pt.scale = (1. + f64::from(drag.x - drag.y) / 100.).max(0.01);
                }
                _ => {}
            }
            points.push(pt);
        }
        if points.is_empty() {
            return None;
        }
        let (_, _, up, _) = self.camera.basis();
        let brush_world = self.brush_world(&s, from, points[0].position, r);
        Some(MeshPaintStroke {
            settings: s,
            points,
            seed: g.seed,
            view_up: up,
            brush_world,
        })
    }

    /// The brush circle (Strokes) or the gesture's line, rectangle or ring.
    pub(crate) fn draw_mesh_paint(&self, painter: &egui::Painter, hover: Option<Pos2>, _r: Rect) {
        let Some(s) = self.mesh_paint_settings() else {
            return;
        };
        let stroke = egui::Stroke::new(1.5_f32, theme::viewport::selection());
        let g = &self.mesh_paint;
        match s.mode {
            PaintMode::Strokes | PaintMode::Slide | PaintMode::Drop | PaintMode::DropNoScale => {
                if let Some(at) = hover {
                    painter.circle_stroke(at, s.brush_size as f32, stroke);
                }
            }
            PaintMode::Linear if g.seed != 0 => {
                painter.line_segment([g.start, g.at], stroke);
            }
            PaintMode::Array if g.seed != 0 => {
                painter.rect_stroke(
                    Rect::from_two_pos(g.start, g.at),
                    0.,
                    stroke,
                    egui::StrokeKind::Middle,
                );
            }
            PaintMode::Radial if g.seed != 0 => {
                painter.circle_stroke(g.start, g.start.distance(g.at), stroke);
            }
            _ => {}
        }
    }
}

/// The end turned to the nearest 45° on screen (Shift).
fn snap45(from: Pos2, to: Pos2) -> Pos2 {
    let v = to - from;
    let step = std::f32::consts::FRAC_PI_4;
    let a = (v.y.atan2(v.x) / step).round() * step;
    from + vec2(a.cos(), a.sin()) * v.length()
}
