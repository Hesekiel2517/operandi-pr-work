//! A 3D view's counts line: how many particles each shown simulation
//! has at this frame (a fluid's particles, a sand pile's grains), and a
//! warning when the view shows so many Instancer copies that drawing and
//! remaking them every frame makes the app slow (Leo, 2026-12-10: a cube
//! on every particle of a fluid made Operandi unusable). What a falloff
//! leaves undrawn on a big mesh is said here too (falloff_weights.rs).
//!
//! Provisional (PHYS-Q20 style): the wording, the place under the view's
//! header and the warning's threshold are Operandi's own.
use super::*;

/// Shown copies past this many get the warning (about a third of a second
/// to remake them on every frame of a playing simulation).
pub(crate) const MANY_COPIES: usize = 100_000;

/// The counts line's colours: the plain count and the warning.
fn warning_color() -> Color32 {
    theme::orange()
}

impl Operandi {
    /// The view's counts line, under its header (and under View
    /// Information's two lines when those show).
    pub(super) fn draw_view_counts(&self, painter: &Painter, r: Rect, display_scene: &Scene) {
        // A playblast records the view without its overlays (TL-71).
        if self.advanced_widgets_hidden() || self.cycles_hides_overlays() || self.playblasting() {
            return;
        }
        let mut lines = count_lines(&self.editor.scene, display_scene.items.replica_count());
        lines.extend(self.falloff_notes().into_iter().map(|note| (note, true)));
        if lines.is_empty() {
            return;
        }
        let info = self.display.settings.drawing.controls && self.display.settings.drawing.info;
        let mut y = 10. + viewport_buttons::HEADER_CLEARANCE + if info { 36. } else { 0. };
        for (text, warning) in lines {
            let color = if warning {
                warning_color()
            } else {
                palette::label()
            };
            painter.text(
                r.left_top() + vec2(10., y),
                Align2::LEFT_TOP,
                text,
                FontId::proportional(11.),
                color,
            );
            y += 18.;
        }
    }
}

/// The lines to show, each with whether it warns: one per shown
/// simulation with particles at this frame, then the copies warning.
pub(crate) fn count_lines(scene: &Scene, copies: usize) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    for (id, shown) in scene.particle_points.iter() {
        let Some(item) = scene.item(id) else {
            continue;
        };
        if !scene.shows(item) || shown.data.is_empty() {
            continue;
        }
        let n = shown.data.len();
        let what = if n == 1 { "particle" } else { "particles" };
        out.push((
            format!(
                "{}: {} {what}",
                item.name,
                crate::bug_report_capture::thousands(n)
            ),
            false,
        ));
    }
    if copies > MANY_COPIES {
        out.push((
            format!(
                "{} Instancer copies: the view may be slow. Lower the Instancer's Display Density to show fewer.",
                crate::bug_report_capture::thousands(copies)
            ),
            true,
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use operandi_core::physics_particles::{ParticlePoints, PointData};

    fn scene_with_particles(n: usize) -> (Scene, u64) {
        let mut scene = Scene::default();
        let id = scene.add_particles().expect("particles");
        let data = PointData {
            positions: vec![glam::DVec3::ZERO; n],
            ..Default::default()
        };
        let points = [(id, (std::sync::Arc::new(data), glam::DMat4::IDENTITY))];
        scene.particle_points = ParticlePoints::new(points.into_iter().collect());
        (scene, id)
    }

    #[test]
    fn a_simulation_shows_its_particle_count() {
        let (scene, id) = scene_with_particles(184_532);
        let name = scene.item(id).expect("item").name.clone();
        assert_eq!(
            count_lines(&scene, 0),
            vec![(format!("{name}: 184,532 particles"), false)]
        );
    }

    #[test]
    fn a_hidden_or_empty_simulation_shows_nothing() {
        let (mut scene, id) = scene_with_particles(10);
        scene.item_mut(id).expect("item").visible = false;
        assert!(count_lines(&scene, 0).is_empty());
        let (scene, _) = scene_with_particles(0);
        assert!(count_lines(&scene, 0).is_empty());
    }

    #[test]
    fn many_copies_warn() {
        let scene = Scene::default();
        assert!(count_lines(&scene, MANY_COPIES).is_empty());
        let lines = count_lines(&scene, 200_000);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].1, "it is a warning");
        assert!(lines[0].0.starts_with("200,000 Instancer copies"));
    }
}
