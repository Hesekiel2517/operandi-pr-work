//! A single live Cycles viewport. The raster view stays in charge of input and depth.
use super::preview::{self, Effect, Lut, Request};
use super::preview_ui::{PreviewState, SETTLE};
use crate::commands::command_handlers::{Commands, on_word, on_words};
use crate::graphics::storm_gpu::ViewportPicture;
use crate::{Camera, Operandi, camera::View};
use eframe::egui::{self, Align2, FontId, Pos2, Rect, Ui, vec2};
use operandi_core::Scene;
use operandi_core::command_runtime::CommandState;
use operandi_core::evaluate::Purpose;
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub(crate) const COMMAND: &str = "operandi.view.cycles";
const UNAVAILABLE: &str = "This build of Operandi doesn't include the Cycles renderer";
const PERSPECTIVE_ONLY: &str = "Cycles viewport preview needs a Perspective view";
// Match the existing live renderer status in the lower-left corner.
const STATUS_INSET: f32 = 10.;
const STATUS_FONT_SIZE: f32 = 12.;
// Match the largest viewport texture the graphics path allocates.
const MAX_RENDER_SIZE: u32 = 8192;

pub(crate) fn register(registry: &mut Commands) {
    on_words(registry, &[COMMAND], |app, call| match on_word(call.rest) {
        Ok(on) => app.set_cycles_view(on.unwrap_or(!app.cycles_on(app.active_view))),
        Err(error) => app.status = error,
    });
    registry
        .answer(COMMAND, |app, _| {
            if operandi_cycles::available() {
                CommandState::lit(app.cycles_on(app.active_view))
            } else {
                CommandState::unless(Some(UNAVAILABLE))
            }
        })
        .expect("Cycles viewport command is registered");
}

pub(crate) struct CyclesView {
    pub(crate) view: u32,
    preview: PreviewState,
    session: Arc<Mutex<operandi_cycles::Session>>,
    last_scene: Option<Scene>,
    scene_serial: u64,
    wanted: Option<(Request, Instant)>,
    started: bool,
    picture: Option<ViewportPicture>,
    next_key: u64,
    note: Option<&'static str>,
}

impl CyclesView {
    fn new(view: u32) -> Self {
        Self {
            view,
            preview: PreviewState::default(),
            session: Default::default(),
            last_scene: None,
            scene_serial: 0,
            wanted: None,
            started: false,
            picture: None,
            next_key: 0,
            note: None,
        }
    }

    fn discard(&mut self) {
        self.preview.drop_job();
        self.preview.picture = None;
        self.preview.texture_stale = false;
        self.preview.error = None;
        self.picture = None;
        self.started = false;
    }

    fn suspend(&mut self, note: &'static str) {
        self.discard();
        self.wanted = None;
        self.note = Some(note);
    }

    fn scene_serial(&mut self, scene: &Scene) -> u64 {
        if self.last_scene.as_ref().is_none_or(|old| {
            old.items.stamp() != scene.items.stamp()
                || old.time != scene.time
                || old.animation != scene.animation
                || preview::render_settings_differ(old, scene)
        }) {
            self.last_scene = Some(scene.clone());
            self.scene_serial += 1;
        }
        self.scene_serial
    }

    /// Drop the old receiver before polling again. Even a late full or coarse
    /// frame can only reach the receiver belonging to the request that made it.
    fn ready(&mut self, request: Request, now: Instant, ctx: &egui::Context) -> bool {
        self.note = None;
        if self.wanted.as_ref().is_none_or(|(old, _)| *old != request) {
            self.discard();
            self.wanted = Some((request, now));
        }
        if self.started {
            return false;
        }
        let (_, since) = self.wanted.as_ref().expect("viewport request set above");
        let elapsed = now.duration_since(*since);
        if elapsed < SETTLE {
            ctx.request_repaint_after(SETTLE - elapsed);
            return false;
        }
        self.started = true;
        true
    }

    fn take_picture(&mut self, ctx: &egui::Context, now: Instant) -> Option<ViewportPicture> {
        self.preview.take_cycles_pictures(ctx, now);
        if std::mem::take(&mut self.preview.texture_stale)
            && let Some(picture) = self.preview.picture.take()
        {
            self.next_key += 1;
            self.picture = Some(ViewportPicture {
                key: self.next_key,
                width: picture.width,
                height: picture.height,
                rgba: Arc::new(preview::display_pixels(
                    &picture.rgba,
                    Effect::Shading,
                    Lut::Srgb,
                )),
                depth: None,
                perspective: true,
                near_or_range: 0.,
            });
        }
        self.picture.clone()
    }
}

impl Drop for CyclesView {
    fn drop(&mut self) {
        self.preview.drop_job();
    }
}

fn perspective(camera: &Camera) -> Option<operandi_cycles::View> {
    if camera.view != View::Perspective || camera.looks_through() {
        return None;
    }
    let (eye, right, up, forward) = camera.basis();
    // Same vertical projection as Camera::project and Storm's live view.
    let mut view =
        operandi_cycles::View::perspective(eye, right, up, forward, 1. / (2. * camera.lens));
    view.clip.0 = camera.near();
    Some(view)
}

impl Operandi {
    pub(crate) fn cycles_on(&self, view: u32) -> bool {
        self.storm_views
            .cycles
            .as_ref()
            .is_some_and(|cycles| cycles.view == view)
    }

    pub(crate) fn stop_cycles_view(&mut self, view: u32) {
        if self.cycles_on(view) {
            self.storm_views.cycles = None;
            if let Some(gpu) = &mut self.viewport_gpu {
                gpu.forget_storm(view);
            }
        }
    }

    pub(crate) fn set_cycles_view(&mut self, on: bool) {
        let view = self.active_view;
        if !on {
            if self.cycles_on(view) {
                self.stop_cycles_view(view);
                self.status = format!(
                    "Shading style: {}",
                    self.display.settings.active.style.label()
                );
            }
        } else if !operandi_cycles::available() {
            self.status = UNAVAILABLE.into();
        } else if !self.cycles_on(view) {
            if let Some(old) = &self.storm_views.cycles {
                self.stop_cycles_view(old.view);
            }
            self.set_storm(false);
            self.storm_views.cycles = Some(CyclesView::new(view));
            self.status = "Shading style: Cycles".into();
        }
    }

    pub(crate) fn cycles_frame(
        &mut self,
        ctx: &egui::Context,
        view: u32,
        pixels: [u32; 2],
    ) -> Option<ViewportPicture> {
        let primitive_preview = self.primitive_live_item(&self.editor.scene).is_some();
        let cycles = self
            .storm_views
            .cycles
            .as_mut()
            .filter(|c| c.view == view)?;
        let Some(camera_view) = perspective(&self.camera) else {
            cycles.suspend(PERSPECTIVE_ONLY);
            return None;
        };
        if primitive_preview {
            cycles.suspend("Cycles viewport preview waits for the primitive tool");
            return None;
        }
        if self.render.busy() {
            cycles.suspend("Cycles viewport preview waits for the final render");
            ctx.request_repaint_after(SETTLE);
            return None;
        }
        let now = Instant::now();
        let scene = &self.editor.scene;
        let [width, height] = pixels.map(|size| size.clamp(1, MAX_RENDER_SIZE));
        let saved = &self.preview.saved;
        let request = Request {
            width,
            height,
            view: camera_view,
            samples: scene.render.preview_samples(saved.samples),
            threshold: saved.threshold,
            denoise: saved.denoise,
            time_limit: scene.render.preview_seconds() as f32,
            light_paths: self.preview.options.light_paths,
            threads: self
                .preview
                .options
                .threads
                .count(std::thread::available_parallelism().map_or(1, |count| count.get())),
            transparent: false,
            render_subdivision: self.preview.options.render_subdivision(),
            only_selected: false,
            only_visible: true,
            scene_serial: cycles.scene_serial(scene),
        };
        if cycles.ready(request.clone(), now, ctx) {
            let scene = self.editor.evaluated(Purpose::Final).into_owned();
            cycles
                .preview
                .start_cycles(scene, request, Some(Arc::clone(&cycles.session)));
        }
        cycles.take_picture(ctx, now)
    }

    pub(crate) fn live_view_picture(
        &mut self,
        ctx: &egui::Context,
        rect: Rect,
    ) -> Option<ViewportPicture> {
        let view = self.drawing_view;
        let scale = ctx.pixels_per_point();
        let pixels = [
            (rect.width() * scale).round() as u32,
            (rect.height() * scale).round() as u32,
        ];
        if self.cycles_on(view) {
            self.cycles_frame(ctx, view, pixels)
        } else {
            self.storm_frame(ctx, view, rect, pixels)
        }
    }

    pub(crate) fn prepare_live_view_layers(
        &self,
        world: Option<&mut crate::gpu::WorldDraw>,
        picture: Option<ViewportPicture>,
        mut triangles: Vec<crate::gpu::Vertex>,
    ) -> (Option<ViewportPicture>, Vec<crate::gpu::Vertex>) {
        use crate::view_display::{Overlay, Style};
        let storm = self.storm_on(self.drawing_view);
        if storm {
            triangles.clear();
        }
        if let Some(world) = world {
            if storm {
                for look in &mut world.looks {
                    look.style = Style::Wireframe;
                    look.overlay = Overlay::None;
                }
                world.shadows = false;
            } else if picture.as_ref().is_some_and(|frame| frame.depth.is_none()) {
                for look in &mut world.looks {
                    // Raster surfaces supply depth under the Cycles colour and mesh wire.
                    look.style = Style::Solid;
                    look.overlay = Overlay::Uniform;
                    look.opacity = 1.;
                    look.transparency = Default::default();
                }
                world.shadows = false;
            }
        }
        (picture, triangles)
    }

    pub(crate) fn draw_cycles_view_status(&self, ui: &Ui, view: u32, rect: Rect) {
        let Some(cycles) = self.storm_views.cycles.as_ref().filter(|c| c.view == view) else {
            return;
        };
        let text = cycles.note.or(cycles.preview.error.as_deref()).or_else(|| {
            cycles
                .picture
                .is_none()
                .then_some("Cycles is preparing the viewport preview…")
        });
        if let Some(text) = text {
            let painter = ui.painter_at(rect);
            let at: Pos2 = rect.left_bottom() + vec2(STATUS_INSET, -STATUS_INSET);
            painter.text(
                at,
                Align2::LEFT_BOTTOM,
                text,
                FontId::proportional(STATUS_FONT_SIZE),
                ui.visuals().text_color(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{box_app, draw};
    use operandi_cycles::Image;

    const PIXELS: [u32; 2] = [400, 240];

    fn app() -> Operandi {
        let mut app = box_app();
        app.camera.view = View::Perspective;
        app
    }

    fn enable_test_view(app: &mut Operandi) {
        app.storm_views.cycles = Some(CyclesView::new(app.active_view));
    }

    fn requested(app: &Operandi) -> Request {
        app.storm_views
            .cycles
            .as_ref()
            .unwrap()
            .wanted
            .as_ref()
            .unwrap()
            .0
            .clone()
    }

    fn flat_image() -> Image {
        Image {
            width: 2,
            height: 2,
            rgba: [0., 1., 0., 1.].repeat(4),
            device: "Test".into(),
            used_gpu: false,
            denoised: false,
            samples: 1,
            light_groups: Vec::new(),
            passes: Vec::new(),
            values: Vec::new(),
            cryptomatte_manifests: Vec::new(),
        }
    }

    #[test]
    fn cycles_view_command_toggles_or_reports_unavailable() {
        let mut app = app();
        let view = app.active_view;
        let style = app.display.settings.active.style;
        app.execute("operandi.view.cycles");
        let state = app.commands.state(&app, COMMAND).unwrap();
        if operandi_cycles::available() {
            assert!(state.on && app.cycles_on(view));
            app.execute("operandi.view.cycles");
            assert!(!app.cycles_on(view));
            assert_eq!(app.display.settings.active.style, style);
            app.execute("operandi.view.cycles on:true");
            app.split_view();
            let second_view = app.active_view;
            assert_ne!(second_view, view);
            app.execute("operandi.view.cycles on:true");
            assert!(app.cycles_on(second_view));
            assert!(!app.cycles_on(view));
            app.close_view(second_view);
            assert!(!app.cycles_on(second_view));
        } else {
            assert_eq!(state.unavailable.as_deref(), Some(UNAVAILABLE));
            assert_eq!(app.status, UNAVAILABLE);
            assert!(!app.cycles_on(view));
        }
    }

    #[test]
    fn cycles_view_camera_change_discards_the_picture_and_disconnects_the_old_worker() {
        let mut app = app();
        enable_test_view(&mut app);
        let view = app.active_view;
        let ctx = egui::Context::default();
        assert!(app.cycles_frame(&ctx, view, PIXELS).is_none());
        let first = requested(&app);

        let cycles = app.storm_views.cycles.as_mut().unwrap();
        let send = cycles.preview.test_picture_sender();
        assert!(send(flat_image()));
        assert!(cycles.take_picture(&ctx, Instant::now()).is_some());
        let send_late = cycles.preview.test_picture_sender();
        assert!(send_late(flat_image())); // queued, but not yet displayed

        app.camera.yaw += 0.3;
        assert!(app.cycles_frame(&ctx, view, PIXELS).is_none());
        assert_ne!(requested(&app).view, first.view);
        assert!(!send_late(flat_image()));

        let cycles = app.storm_views.cycles.as_mut().unwrap();
        let (want, since) = cycles.wanted.clone().unwrap();
        assert!(!cycles.ready(want.clone(), since, &ctx));
        assert!(cycles.ready(want, since + SETTLE, &ctx));
    }

    #[test]
    fn cycles_view_edit_restarts_after_settling_but_selection_does_not() {
        let mut app = app();
        enable_test_view(&mut app);
        let view = app.active_view;
        let ctx = egui::Context::default();
        app.cycles_frame(&ctx, view, PIXELS);
        let first = requested(&app);
        app.editor.scene.selection.item = None;
        app.cycles_frame(&ctx, view, PIXELS);
        assert_eq!(requested(&app), first);

        app.editor.scene.items[0].transform.translation.x += 0.5;
        app.cycles_frame(&ctx, view, PIXELS);
        let cycles = app.storm_views.cycles.as_mut().unwrap();
        let (want, since) = cycles.wanted.clone().unwrap();
        assert_ne!(want.scene_serial, first.scene_serial);
        assert_eq!(want.view, first.view);
        assert!(!cycles.ready(want.clone(), since, &ctx));
        assert!(cycles.ready(want, since + SETTLE, &ctx));
    }

    #[test]
    fn cycles_view_orthographic_and_camera_fallbacks_discard_the_request() {
        let mut app = app();
        enable_test_view(&mut app);
        let view = app.active_view;
        let ctx = egui::Context::default();
        app.cycles_frame(&ctx, view, PIXELS);
        app.camera.view = View::Top;
        assert!(app.cycles_frame(&ctx, view, PIXELS).is_none());
        let cycles = app.storm_views.cycles.as_ref().unwrap();
        assert!(cycles.wanted.is_none());
        assert_eq!(cycles.note, Some(PERSPECTIVE_ONLY));

        app.camera.view = View::Perspective;
        app.camera.through = true;
        assert!(app.cycles_frame(&ctx, view, PIXELS).is_none());
        assert!(app.storm_views.cycles.as_ref().unwrap().wanted.is_none());
    }

    #[cfg(feature = "cycles")]
    #[test]
    fn cycles_view_renders_a_picture_with_the_real_worker() {
        use std::time::Duration;

        let mut app = app();
        app.editor.scene.add_environment().unwrap();
        app.preview.saved.samples = 2;
        app.execute("operandi.view.cycles on:true");
        let view = app.active_view;
        let ctx = egui::Context::default();
        let size = [96, 64];
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(frame) = app.cycles_frame(&ctx, view, size)
                && [frame.width, frame.height] == size
            {
                assert!(
                    frame
                        .rgba
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .any(|pixel| pixel[..3] != [0; 3])
                );
                break;
            }
            let cycles = app.storm_views.cycles.as_ref().unwrap();
            assert_eq!(cycles.preview.error, None);
            assert!(
                Instant::now() < deadline,
                "Cycles viewport worker timed out"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn cycles_view_composites_colour_under_mesh_wire_and_selection() {
        let Some(gpu) = crate::performance_tests::headless_gpu() else {
            return;
        };
        let mut app = app();
        let ctx = egui::Context::default();
        let size = vec2(800., 600.);
        app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(gpu));
        app.camera.yaw += 0.5;
        app.camera.pitch -= 0.35;
        app.run(operandi_core::Command::Mode(operandi_core::Mode::Item));
        let id = app.editor.scene.items[0].id;
        app.editor.scene.select_item(Some(id));
        app.frame(false);
        app.display.settings.active.overlay = crate::view_display::Overlay::None;
        app.display.settings.inactive.overlay = crate::view_display::Overlay::None;
        app.display.settings.drawing.item_mode_wireframe = false;
        app.display.settings.drawing.grid = false;

        enable_test_view(&mut app);
        draw(&mut app, &ctx, size, vec![]);
        let cycles = app.storm_views.cycles.as_mut().unwrap();
        cycles.started = true;
        assert!(cycles.preview.test_picture_sender()(flat_image()));
        draw(&mut app, &ctx, size, vec![]);
        let (_, _, picture) = app.viewport_gpu.as_ref().unwrap().read_views().remove(0);
        assert!(picture.as_chunks::<4>().0.contains(&[0, 255, 0, 255]));
        let selection = crate::theme::viewport::selection();
        assert!(
            picture.as_chunks::<4>().0.iter().any(|pixel| {
                pixel[0].abs_diff(selection.r()) < 40
                    && pixel[1].abs_diff(selection.g()) < 40
                    && pixel[2].abs_diff(selection.b()) < 40
                    && pixel[3] == 255
            }),
            "selection draws over Cycles colour"
        );

        app.editor.scene.select_item(None);
        draw(&mut app, &ctx, size, vec![]);
        let (_, _, picture) = app.viewport_gpu.as_ref().unwrap().read_views().remove(0);
        assert!(picture.as_chunks::<4>().0.contains(&[0, 255, 0, 255]));
        assert!(
            picture
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| *pixel != [0, 255, 0, 255]),
            "plain wire draws even with the raster wire overlay off"
        );
        app.set_cycles_view(false);
        draw(&mut app, &ctx, size, vec![]);
        let (_, _, picture) = app.viewport_gpu.as_ref().unwrap().read_views().remove(0);
        assert!(!picture.as_chunks::<4>().0.contains(&[0, 255, 0, 255]));
    }
}
