//! Moving the view inside the Preview's picture (RP-Q8). It moves the
//! camera the Preview looks through, as navigating in a Camera view does:
//! the picture shows the move at once, and the camera item is moved to
//! match when the gesture ends, as one undo step. In a scene without a
//! camera there is nothing to move, so the Preview keeps the view itself.
use crate::camera::{View, zoomed_distance};
use crate::camera_light_ui::SETTLE;
use crate::input::NavigationKind;
use crate::render::preview_ui::SCENE_CHECK;
use crate::{Camera, Operandi};
use eframe::egui::{self, Ui, Vec2};
use glam::DVec3;
use operandi_core::Command;
use operandi_core::camera_light::local_transform_for;
use std::time::Instant;

/// How far ahead the view turns about in a scene without a camera when the
/// origin is behind it.
const NO_CAMERA_DISTANCE: f64 = 5.;

/// A view being navigated in the Preview.
pub(super) struct PreviewView {
    pub(super) camera: Camera,
    /// The camera item it moves; `None` in a scene without one.
    item: Option<u64>,
    /// Where that camera looked from when the gesture started. If it looks
    /// from somewhere else now (Undo, another scene, an edit), this move no
    /// longer applies.
    from: operandi_cycles::View,
    moved: Instant,
    /// A pointer button is held, or was during this gesture. A drag ends on
    /// release; a wheel or trackpad move once it holds still.
    held: bool,
    dragged: bool,
}

/// An orbit camera placed at `view`, aimed `distance` ahead, roll kept.
pub(super) fn orbit_from(view: &operandi_cycles::View, distance: f64) -> Camera {
    let mut camera = Camera {
        view: View::Perspective,
        target: view.position + view.forward.normalize_or(-DVec3::Z) * distance,
        distance,
        yaw: 0.,
        pitch: 0.,
        roll: 0.,
        lens: 0.5 / view.half_height_tan.max(1e-6),
        through: false,
        synced: None,
        settling: None,
        through_item: None,
        through_render: false,
        light: None,
        near_depth: f64::INFINITY,
        near_distance: f64::INFINITY,
        own_view: None,
        lock: None,
        work_plane: None,
        depth_reach: f64::INFINITY,
        pan_zoom: Default::default(),
    };
    camera.set_orientation(-view.forward.normalize_or(-DVec3::Z), view.up);
    camera
}

/// `base` moved to where `camera` looks from; lens, film and clipping stay.
fn view_through(base: operandi_cycles::View, camera: &Camera) -> operandi_cycles::View {
    let (position, right, up, forward) = camera.basis();
    operandi_cycles::View {
        position,
        right,
        up,
        forward,
        ..base
    }
}

/// One navigation step on the preview camera, as a viewport would take it.
fn navigate(camera: &mut Camera, kind: NavigationKind, delta: Vec2, height: f32, zoom: f64) {
    match kind {
        NavigationKind::Pan => {
            let (_, right, up, _) = camera.basis();
            camera.target += (-right * delta.x as f64 + up * delta.y as f64) * camera.distance
                / (height.max(1.0) as f64 * camera.lens);
        }
        NavigationKind::Zoom => camera.distance = zoomed_distance(camera.distance, zoom),
        NavigationKind::Orbit => camera.orbit_by(delta.x as f64, delta.y as f64),
        NavigationKind::Look => camera.look_around(delta.x as f64, delta.y as f64),
        // The Preview window keeps its three gestures.
        NavigationKind::Roll | NavigationKind::PanVertical | NavigationKind::BoxZoom => {}
    }
}

impl Operandi {
    /// The camera item the Preview looks through: the one chosen in its
    /// camera menu, else the render camera.
    pub(super) fn preview_camera(&self) -> Option<u64> {
        let scene = &self.editor.scene;
        self.preview
            .camera
            .filter(|id| scene.item(*id).is_some_and(|i| i.camera.is_some()))
            .or_else(|| scene.render_camera())
    }

    /// `base`, or where a move still under way in the picture has taken it.
    pub(super) fn preview_navigated(&self, base: operandi_cycles::View) -> operandi_cycles::View {
        match &self.preview.nav {
            Some(nav) if self.preview_move_applies(nav, &base) => view_through(base, &nav.camera),
            _ => base,
        }
    }

    fn preview_move_applies(&self, nav: &PreviewView, base: &operandi_cycles::View) -> bool {
        nav.item == self.preview_camera() && (nav.item.is_none() || nav.from == *base)
    }

    fn preview_nav_camera(&mut self) -> Option<&mut Camera> {
        // A 3D view's own move of the camera still waiting goes in first.
        if self.preview.nav.is_none() {
            self.flush_camera_view();
        }
        let (base, _) = self.preview_base_view()?;
        let applies = self
            .preview
            .nav
            .as_ref()
            .is_some_and(|nav| self.preview_move_applies(nav, &base));
        if !applies {
            let item = self.preview_camera();
            let distance = item
                .and_then(|id| self.editor.scene.item(id)?.camera.as_ref())
                .map_or_else(
                    || {
                        let depth = (-base.position).dot(base.forward);
                        if depth > 0.1 {
                            depth
                        } else {
                            NO_CAMERA_DISTANCE
                        }
                    },
                    |c| c.target_distance,
                );
            self.preview.nav = Some(PreviewView {
                camera: orbit_from(&base, distance),
                item,
                from: base,
                moved: Instant::now(),
                held: false,
                dragged: false,
            });
        }
        let nav = self.preview.nav.as_mut()?;
        nav.moved = Instant::now();
        Some(&mut nav.camera)
    }

    pub(super) fn preview_navigate(&mut self, kind: NavigationKind, delta: Vec2, height: f32) {
        let zoom = self.input_preferences.options.drag_zoom_factor(delta);
        if let Some(camera) = self.preview_nav_camera() {
            navigate(camera, kind, delta, height, zoom);
        }
    }

    pub(super) fn preview_zoom(&mut self, factor: f64) {
        if let Some(camera) = self.preview_nav_camera() {
            camera.distance = zoomed_distance(camera.distance, factor);
        }
    }

    /// Each frame the Preview draws: move the camera once the gesture ends.
    pub(super) fn settle_preview_view(&mut self, ui: &Ui) {
        let held = ui.input(|i| i.pointer.any_down());
        let Some(nav) = &mut self.preview.nav else {
            return;
        };
        nav.held = held;
        nav.dragged |= held;
        if held || nav.item.is_none() {
            return;
        }
        let wait = SETTLE.saturating_sub(nav.moved.elapsed());
        if nav.dragged || wait.is_zero() {
            self.flush_preview_view();
            // The camera's new place shows in the 3D views.
            ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
        } else {
            ui.ctx().request_repaint_after(wait);
        }
    }

    /// Move the camera to a finished move in the picture now: when it
    /// settles, and before Undo, Redo or anything else that reads or
    /// replaces the camera (`flush_camera_view` calls this).
    pub(crate) fn flush_preview_view(&mut self) {
        if self
            .preview
            .nav
            .as_ref()
            .is_none_or(|nav| nav.held || nav.item.is_none())
        {
            return;
        }
        let Some(nav) = self.preview.nav.take() else {
            return;
        };
        let base = self.preview_base_view();
        let applies = base.is_some_and(|(base, _)| self.preview_move_applies(&nav, &base));
        let Some(item) = nav.item.filter(|_| applies) else {
            return;
        };
        let (eye, right, up, forward) = nav.camera.basis();
        let rotation = glam::DQuat::from_mat3(&glam::DMat3::from_cols(right, up, -forward));
        // Under its parent where the rig has it, as the picture showed it.
        let transform = local_transform_for(&self.editor.posed(), item, eye, rotation);
        let result = transform.and_then(|transform| {
            self.editor.dispatch(Command::CameraView {
                item,
                transform,
                target_distance: nav.camera.distance,
                focus_distance: None,
            })
        });
        self.status = match result {
            Ok(()) => "Camera moved".into(),
            Err(e) => format!("Camera view: {e}"),
        };
    }

    /// After the views have drawn: an edit made since `poll_preview` ran
    /// this frame needs another frame to reach the Preview. A Camera view
    /// zoomed with the wheel moves the camera on a timer, with no input
    /// after it to bring that frame.
    pub(crate) fn wake_preview_for_edits(&self, ctx: &egui::Context) {
        if self.preview.awaits_edit(self.editor.revision) && !self.paint_stroke_running() {
            ctx.request_repaint_after(SCENE_CHECK);
        }
    }
}
