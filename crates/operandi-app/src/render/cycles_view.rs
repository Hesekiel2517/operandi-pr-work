//! A single live Cycles viewport. The raster view stays in charge of input and depth.
use super::cycles_view_settings::{self, Navigation, Quality, UNAVAILABLE};
use super::preview::{self, Effect, Lut, Request};
use super::preview_ui::{PreviewState, SETTLE};
use crate::commands::command_handlers::{Commands, on_word, on_words};
use crate::graphics::storm_gpu::ViewportPicture;
use crate::{Camera, Operandi, camera::View};
use eframe::egui::{self, Align2, FontId, Pos2, Rect, Ui, vec2};
use operandi_core::Scene;
use operandi_core::command_runtime::CommandState;
use operandi_core::evaluate::Purpose;
use operandi_cycles::{Image, PreparedMeshes, RenderControl, Session};
use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[cfg(all(test, feature = "cycles"))]
mod benchmark;

pub(crate) const COMMAND: &str = "operandi.view.cycles";
const PERSPECTIVE_ONLY: &str = "Cycles viewport preview needs a Perspective view";
// Match the existing live renderer status in the lower-left corner.
const STATUS_INSET: f32 = 10.;
const STATUS_FONT_SIZE: f32 = 12.;
// Match the largest viewport texture the graphics path allocates.
const MAX_RENDER_SIZE: u32 = 8192;
// Powers of two keep big pixels inexpensive to upload and give the renderer
// room to trade image detail for latency on both fast and slow devices.
const INITIAL_DIVIDER: u32 = 4;
const FINEST_DIVIDER: u32 = 2;
const COARSEST_DIVIDER: u32 = 16;
const SLOW_FRAME: Duration = Duration::from_millis(60);
const FAST_FRAME: Duration = Duration::from_millis(20);
// Only try a live edit when the preceding export fits the motion budget.
const LIVE_EXPORT_BUDGET: Duration = FAST_FRAME;
// Cancellation is asynchronous. Check again soon if Cycles is still stopping.
const CANCEL_POLL: Duration = Duration::from_millis(4);

fn navigation_divider(divider: u32, elapsed: Duration) -> u32 {
    if elapsed > SLOW_FRAME {
        (divider * 2).min(COARSEST_DIVIDER)
    } else if elapsed < FAST_FRAME {
        (divider / 2).max(FINEST_DIVIDER)
    } else {
        divider
    }
}

// UIC-170: trade sampling and resolution for latency with the same lighting.
fn navigation_request(mut request: Request, divider: u32) -> Request {
    request.width = (request.width / divider).max(1);
    request.height = (request.height / divider).max(1);
    request.samples = 1;
    request.threshold = 0.;
    request.denoise = false;
    request.time_limit = 0.;
    request
}

#[derive(Clone, Debug, PartialEq)]
struct ViewRequest {
    preview: Request,
    quality: Quality,
}

impl ViewRequest {
    fn settings(&self, scene: &Scene, coarse: bool) -> operandi_cycles::Settings {
        let mut settings = if coarse {
            self.preview.coarse(scene)
        } else {
            self.preview.settings(scene)
        };
        self.quality.apply(&mut settings);
        settings
    }
}

fn capped_scene(scene: &Scene, cap: u8) -> Cow<'_, Scene> {
    use operandi_core::subdivision::{MAX_LEVEL, has_smooth};
    if cap == MAX_LEVEL {
        return Cow::Borrowed(scene);
    }
    // Export the simplified mesh and mesh light prototypes from a temporary
    // copy. Raster overlays, editing, Preview and final renders keep their levels.
    let mut scene = scene.clone();
    for item in scene
        .items
        .iter_mut()
        .filter(|item| item.is_mesh() && has_smooth(&item.mesh))
    {
        let s = item.subdivision.get_or_insert_with(Default::default);
        s.subdivision_level = s.subdivision_level.min(cap);
        s.catmull_clark_level = s.catmull_clark_level.min(cap);
        s.subdivision_render_level = s.subdivision_render_level.min(cap);
        s.catmull_clark_render_level = s.catmull_clark_render_level.min(cap);
    }
    Cow::Owned(scene)
}

#[derive(PartialEq, Eq)]
struct MeshKey {
    scene_serial: u64,
    render_subdivision: bool,
    subdivision_cap: u8,
}

#[derive(Default)]
struct RenderCache {
    session: Session,
    meshes: Option<(MeshKey, PreparedMeshes)>,
}

impl RenderCache {
    fn render(
        &mut self,
        scene: &Scene,
        request: &ViewRequest,
        motion: bool,
        export: (&AtomicBool, Duration),
        control: &RenderControl,
        publish_coarse: &dyn Fn(Image) -> bool,
    ) -> operandi_core::Result<Image> {
        let key = MeshKey {
            scene_serial: request.preview.scene_serial,
            render_subdivision: request.preview.render_subdivision,
            subdivision_cap: request.quality.subdivision_cap,
        };
        if self.meshes.as_ref().is_none_or(|(old, _)| *old != key) {
            let start = Instant::now();
            // Release the old export before allocating the new one.
            self.meshes = None;
            let simplified = capped_scene(scene, key.subdivision_cap);
            let meshes = operandi_cycles::scene_meshes_at(&simplified, key.render_subdivision)?;
            self.meshes = Some((key, PreparedMeshes::new(meshes)?));
            export.0.store(
                export.1 + start.elapsed() <= LIVE_EXPORT_BUDGET,
                Ordering::Relaxed,
            );
        }
        let meshes = &self.meshes.as_ref().expect("exported above").1;
        if !motion {
            let coarse =
                self.session
                    .render_prepared(meshes, &request.settings(scene, true), control)?;
            if !publish_coarse(coarse) {
                return Err("Cancelled".into());
            }
        }
        self.session
            .render_prepared(meshes, &request.settings(scene, false), control)
    }
}

pub(crate) fn register(registry: &mut Commands) {
    cycles_view_settings::register(registry);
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
    cache: Arc<Mutex<RenderCache>>,
    worker: Option<JoinHandle<()>>,
    export_fast: Arc<AtomicBool>,
    evaluated: Option<(u64, Scene, Duration)>,
    last_scene: Option<Scene>,
    scene_serial: u64,
    wanted: Option<(ViewRequest, Instant)>,
    started: bool,
    motion: bool,
    cover: bool,
    divider: u32,
    motion_start: Option<Instant>,
    missing_since: Option<Instant>,
    picture: Option<ViewportPicture>,
    next_key: u64,
    background: ViewportPicture,
    note: Option<&'static str>,
}

impl CyclesView {
    fn new(view: u32) -> Self {
        Self {
            view,
            preview: PreviewState::default(),
            cache: Default::default(),
            worker: None,
            export_fast: Default::default(),
            evaluated: None,
            last_scene: None,
            scene_serial: 0,
            wanted: None,
            started: false,
            motion: false,
            cover: false,
            divider: INITIAL_DIVIDER,
            motion_start: None,
            missing_since: None,
            picture: None,
            next_key: 0,
            // Replace raster fill while waiting for the current camera.
            // Transparent colour reveals the regular viewport background.
            background: ViewportPicture {
                key: 0,
                width: 1,
                height: 1,
                rgba: Arc::new(vec![0; 4]),
                depth: None,
                perspective: true,
                near_or_range: 0.,
            },
            note: None,
        }
    }

    fn cancel(&mut self) {
        self.preview.drop_job();
        self.preview.picture = None;
        self.preview.texture_stale = false;
        self.preview.error = None;
        self.started = false;
        self.motion_start = None;
    }

    fn suspend(&mut self, note: &'static str) {
        self.cancel();
        self.picture = None;
        self.cover = false;
        self.motion = false;
        self.missing_since = None;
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

    /// Invalidate before polling. A camera change clears both the presented
    /// image and its receiver, including frames queued by the old worker.
    fn update_request(&mut self, request: ViewRequest, now: Instant) {
        self.note = None;
        if let Some((old, since)) = &self.wanted {
            if *old == request {
                if self.motion
                    && now.duration_since(*since) >= SETTLE
                    && (self.motion_start.is_none() || self.preview.error.is_some())
                {
                    // Keep the current pose's navigation image while the
                    // coarse and full passes start for that same pose.
                    self.cancel();
                    self.motion = false;
                    self.missing_since = None;
                }
                return;
            }
            let edited = old.preview.scene_serial != request.preview.scene_serial;
            self.motion = if edited {
                self.export_fast.load(Ordering::Relaxed)
            } else {
                old.preview.view != request.preview.view
            };
        }
        self.cancel();
        self.picture = None;
        self.cover = self.motion;
        let adaptive = request.quality.navigation == Navigation::Auto;
        self.wanted = Some((request, now));
        // If input repeatedly outruns completion, there are no delivered
        // timings to learn from. Try larger pixels after a missed window.
        if self.motion && adaptive {
            let since = self.missing_since.get_or_insert(now);
            if now.duration_since(*since) > SLOW_FRAME {
                self.divider = navigation_divider(self.divider, now.duration_since(*since));
                *since = now;
            }
        } else {
            self.missing_since = None;
        }
    }

    fn ready(&mut self, now: Instant, ctx: &egui::Context) -> Option<(ViewRequest, bool)> {
        let (request, since) = self.wanted.as_ref()?;
        let remaining = SETTLE.saturating_sub(now.duration_since(*since));
        if !remaining.is_zero() {
            ctx.request_repaint_after(remaining);
        }
        if self.started || (!self.motion && !remaining.is_zero()) {
            return None;
        }
        // Only the latest request can start when cancellation clears the
        // worker. This also bounds the queue during expensive mesh exports.
        if self
            .worker
            .as_ref()
            .is_some_and(|worker| !worker.is_finished())
        {
            ctx.request_repaint_after(CANCEL_POLL);
            return None;
        }
        self.started = true;
        let mut request = request.clone();
        if self.motion {
            let divider = request.quality.navigation.divider(self.divider);
            request.preview = navigation_request(request.preview, divider);
            self.motion_start = Some(now);
        }
        Some((request, self.motion))
    }

    fn start(
        &mut self,
        editor: &operandi_core::Editor,
        request: ViewRequest,
        motion: bool,
        ctx: &egui::Context,
    ) {
        if self
            .evaluated
            .as_ref()
            .is_none_or(|(serial, ..)| *serial != request.preview.scene_serial)
        {
            let start = Instant::now();
            let scene = editor.evaluated(Purpose::Final).into_owned();
            self.evaluated = Some((request.preview.scene_serial, scene, start.elapsed()));
        }
        let (_, scene, evaluate_time) = self.evaluated.as_ref().expect("evaluated above").clone();
        let work = request.clone();
        let cache = Arc::clone(&self.cache);
        let export_fast = Arc::clone(&self.export_fast);
        self.worker = self.preview.start_cycles_job(
            request.preview,
            Some(ctx.clone()),
            move |control, publish_coarse| {
                let mut cache = cache.lock().unwrap_or_else(|error| error.into_inner());
                cache.render(
                    &scene,
                    &work,
                    motion,
                    (&export_fast, evaluate_time),
                    control,
                    publish_coarse,
                )
            },
        );
    }

    fn take_picture(&mut self, ctx: &egui::Context, now: Instant) -> Option<ViewportPicture> {
        self.preview.take_cycles_pictures(ctx, now);
        if std::mem::take(&mut self.preview.texture_stale)
            && let Some(picture) = self.preview.picture.take()
            // The settle pass can start coarser than the current pose's
            // image. Keep the sharper picture until refinement catches up.
            && self.picture.as_ref().is_none_or(|current| {
                picture.width >= current.width && picture.height >= current.height
            })
        {
            if let Some(start) = self.motion_start.take() {
                if self
                    .wanted
                    .as_ref()
                    .is_some_and(|(request, _)| request.quality.navigation == Navigation::Auto)
                {
                    self.divider = navigation_divider(self.divider, now.duration_since(start));
                }
                self.missing_since = None;
                ctx.request_repaint();
            }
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

    fn displayed_picture(&self) -> Option<ViewportPicture> {
        self.picture.clone().or_else(|| {
            (self.cover && self.preview.error.is_none()).then(|| self.background.clone())
        })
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

fn cycles_raster_look(look: &mut crate::gpu::Look) {
    // Preserve the effective fade before switching a wire-only look to a
    // depth-writing style. The wire pass reads the same overlay and opacity.
    look.fade_small_wire = look.fades_small_wire();
    look.style = crate::view_display::Style::Solid;
    look.transparency = Default::default();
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
        let quality = self.render_preferences.cycles_viewport.quality;
        let request = ViewRequest {
            quality,
            preview: Request {
                width,
                height,
                view: camera_view,
                samples: scene.render.preview_samples(quality.samples),
                threshold: quality.threshold,
                denoise: quality.denoise,
                time_limit: scene.render.preview_seconds() as f32,
                light_paths: quality.light_paths(),
                threads: preview::Threads::Multiple
                    .count(std::thread::available_parallelism().map_or(1, |count| count.get())),
                transparent: false,
                render_subdivision: false,
                only_selected: false,
                only_visible: true,
                scene_serial: cycles.scene_serial(scene),
            },
        };
        cycles.update_request(request, now);
        if let Some((request, motion)) = cycles.ready(now, ctx) {
            cycles.start(&self.editor, request, motion, ctx);
        }
        cycles.take_picture(ctx, now);
        cycles.displayed_picture()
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
                    cycles_raster_look(look);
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

    pub(super) fn app() -> Operandi {
        let mut app = box_app();
        app.camera.view = View::Perspective;
        app
    }

    pub(super) fn enable_test_view(app: &mut Operandi) {
        app.storm_views.cycles = Some(CyclesView::new(app.active_view));
    }

    fn requested(app: &Operandi) -> ViewRequest {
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
    fn cycles_view_keeps_mesh_wire_settings() {
        use crate::view_display::{Overlay, Style};
        let mut app = app();
        app.display.settings.active.overlay = Overlay::None;
        app.display.settings.inactive.style = Style::Advanced;
        app.display.settings.inactive.overlay = Overlay::Colored;
        app.display.settings.inactive.opacity = 40;
        app.display.settings.inactive.wire_color = Some([15, 80, 180]);
        for mode in [operandi_core::Mode::Polygon, operandi_core::Mode::Item] {
            let looks = crate::gpu::Look::pair(&app.display, mode).map(|mut look| {
                look.fade_small_wire = true;
                look
            });
            for normal in looks {
                let mut cycles = normal;
                cycles_raster_look(&mut cycles);
                assert_eq!(cycles.overlay, normal.overlay);
                assert_eq!(cycles.opacity, normal.opacity);
                assert_eq!(cycles.plain_wire, normal.plain_wire);
                assert_eq!(cycles.colored, normal.colored);
                assert_eq!(cycles.fades_small_wire(), normal.fades_small_wire());
            }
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
    fn cycles_view_adapts_navigation_resolution_to_frame_time() {
        assert_eq!(navigation_divider(4, Duration::from_millis(19)), 2);
        assert_eq!(navigation_divider(2, Duration::from_millis(19)), 2);
        assert_eq!(navigation_divider(4, FAST_FRAME), 4);
        assert_eq!(navigation_divider(4, SLOW_FRAME), 4);
        assert_eq!(navigation_divider(4, Duration::from_millis(61)), 8);
        assert_eq!(navigation_divider(8, Duration::from_millis(61)), 16);
        assert_eq!(navigation_divider(16, Duration::from_millis(61)), 16);
    }

    #[test]
    fn cycles_view_camera_changes_cancel_and_reject_stale_frames_without_raster_fallback() {
        let mut app = app();
        enable_test_view(&mut app);
        let view = app.active_view;
        let ctx = egui::Context::default();
        assert!(app.cycles_frame(&ctx, view, PIXELS).is_none());
        // Hold the worker slot so no real frame can race the assertions.
        let (release, blocked) = std::sync::mpsc::channel::<()>();
        app.storm_views.cycles.as_mut().unwrap().worker = Some(std::thread::spawn(move || {
            let _ = blocked.recv();
        }));

        for _ in 0..8 {
            let old = requested(&app);
            let cycles = app.storm_views.cycles.as_mut().unwrap();
            cycles.preview.drop_job();
            assert!(cycles.preview.test_picture_sender()(flat_image()));
            assert!(cycles.take_picture(&ctx, Instant::now()).is_some());
            let send_late = cycles.preview.test_picture_sender();
            let control = cycles.preview.test_control();
            assert!(send_late(flat_image())); // Queued for the old camera.

            app.camera.yaw += 0.3;
            let frame = app
                .cycles_frame(&ctx, view, PIXELS)
                .expect("Cycles colour layer");
            assert_eq!(frame.key, 0, "displayed a frame from an older camera");
            assert_ne!(requested(&app).preview.view, old.preview.view);
            assert!(app.cycles_on(view));
            assert!(control.cancelled());
            assert!(!send_late(flat_image()));
        }
        drop(release);
    }

    #[test]
    fn cycles_view_navigation_starts_small_then_refines_the_same_pose() {
        let mut app = app();
        enable_test_view(&mut app);
        let ctx = egui::Context::default();
        app.cycles_frame(&ctx, app.active_view, PIXELS);
        let mut request = requested(&app);
        request.preview.view.position.x += 1.;
        let cycles = app.storm_views.cycles.as_mut().unwrap();
        let now = Instant::now();
        cycles.update_request(request.clone(), now);
        let (small, motion) = cycles.ready(now, &ctx).unwrap();
        assert!(motion);
        assert_eq!(
            [small.preview.width, small.preview.height],
            PIXELS.map(|n| n / 4)
        );
        assert_eq!(small.preview.samples, 1);
        assert!(!small.preview.denoise);
        assert!(cycles.preview.test_picture_sender()(flat_image()));
        let key = cycles.take_picture(&ctx, now + FAST_FRAME).unwrap().key;

        let settled = now + SETTLE;
        cycles.update_request(request.clone(), settled);
        assert_eq!(cycles.ready(settled, &ctx), Some((request, false)));
        assert_eq!(cycles.displayed_picture().unwrap().key, key);
        let mut coarser = flat_image();
        coarser.width = 1;
        coarser.height = 1;
        coarser.rgba.truncate(4);
        assert!(cycles.preview.test_picture_sender()(coarser));
        assert_eq!(cycles.take_picture(&ctx, settled).unwrap().key, key);
    }

    #[test]
    fn cycles_view_fast_edits_render_live_and_slow_edits_wait() {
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
        assert!(app.cycles_frame(&ctx, view, PIXELS).is_none());
        let cycles = app.storm_views.cycles.as_mut().unwrap();
        let (want, since) = cycles.wanted.clone().unwrap();
        assert_ne!(want.preview.scene_serial, first.preview.scene_serial);
        assert_eq!(want.preview.view, first.preview.view);
        assert!(cycles.ready(since, &ctx).is_none());
        assert_eq!(
            cycles.ready(since + SETTLE, &ctx),
            Some((want.clone(), false))
        );

        cycles.export_fast.store(true, Ordering::Relaxed);
        let mut edit = want;
        edit.preview.scene_serial += 1;
        let now = since + SETTLE;
        cycles.update_request(edit, now);
        let (small, motion) = cycles.ready(now, &ctx).unwrap();
        assert!(motion);
        assert_eq!(small.preview.width, PIXELS[0] / INITIAL_DIVIDER);
    }

    #[test]
    fn cycles_view_settings_reach_every_session_pass() {
        let mut app = app();
        enable_test_view(&mut app);
        app.preview.saved.samples = 19;
        app.preview.saved.denoise = false;
        app.editor.scene.render.diffuse_depth = 5;
        let ctx = egui::Context::default();
        app.cycles_frame(&ctx, app.active_view, PIXELS);
        let scene = &app.editor.scene;
        let before = requested(&app).settings(scene, false);
        assert_eq!(before.samples, preview::DEFAULT_SAMPLES);
        assert_eq!(before.adaptive_threshold, preview::DEFAULT_THRESHOLD);
        assert!(before.denoise && before.light_paths.shadows);
        assert_eq!(before.rays.depths[0], 5);
        assert!(before.light_paths.bounce_limits(before.rays.depths)[1] > 0);
        assert_eq!(before.rays.caustics, [false; 2]);

        app.execute("operandi.view.cyclesSettings samples:37 noiseThreshold:0.2 denoise:false shadows:false reflections:false refraction:false totalBounces:6 diffuseBounces:2 glossyBounces:3 transmissionBounces:4 caustics:true navigationResolution:1/16 textureCap:512");
        app.cycles_frame(&ctx, app.active_view, PIXELS);
        let request = requested(&app);
        let scene = &app.editor.scene;
        for (coarse, samples, threshold) in [(false, 37, 0.2), (true, 1, 0.)] {
            let settings = request.settings(scene, coarse);
            assert_eq!(settings.samples, samples);
            assert_eq!(settings.adaptive_threshold, threshold);
            assert!(!settings.denoise);
            assert!(!settings.light_paths.shadows);
            assert_eq!(settings.rays.max_bounces, 6);
            assert_eq!(settings.rays.depths, [2, 3, 4]);
            assert_eq!(
                settings.light_paths.bounce_limits(settings.rays.depths),
                [2, 0, 0]
            );
            assert_eq!(settings.rays.caustics, [true; 2]);
            assert_eq!(settings.texture_size_limit, 512);
        }

        let cycles = app.storm_views.cycles.as_mut().unwrap();
        let mut moved = request;
        moved.preview.view.position.x += 1.;
        let now = Instant::now();
        cycles.update_request(moved, now);
        let (nav, moving) = cycles.ready(now, &ctx).unwrap();
        assert!(moving);
        assert_eq!(
            [nav.preview.width, nav.preview.height],
            PIXELS.map(|n| n / 16)
        );
        assert_eq!(nav.preview.samples, 1);
    }

    #[test]
    fn cycles_view_subdivision_cap_reduces_export_without_editing_the_scene() {
        use operandi_core::subdivision::{Toggle, toggle};
        let mut app = app();
        let item = &mut app.editor.scene.items[0];
        let all: Vec<u32> = (0..item.mesh.faces.len() as u32).collect();
        item.mesh = toggle(&item.mesh, &all, Toggle::CatmullClark)
            .unwrap()
            .into();
        let scene = &app.editor.scene;
        let triangles = |scene: &Scene| {
            operandi_cycles::scene_meshes_at(scene, false).unwrap()[0]
                .triangles
                .len()
        };
        assert_eq!(triangles(scene), 6 * 32);
        assert_eq!(triangles(&capped_scene(scene, 1)), 6 * 8);
        assert_eq!(triangles(scene), 6 * 32);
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
        app.render_preferences.cycles_viewport.quality.samples = 2;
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
        app.display.settings.drawing.item_mode_wireframe = true;
        draw(&mut app, &ctx, size, vec![]);
        let (_, _, with_wire) = app.viewport_gpu.as_ref().unwrap().read_views().remove(0);
        assert_ne!(
            picture, with_wire,
            "the Item mode wire setting changes the Cycles overlay"
        );
        app.set_cycles_view(false);
        draw(&mut app, &ctx, size, vec![]);
        let (_, _, picture) = app.viewport_gpu.as_ref().unwrap().read_views().remove(0);
        assert!(!picture.as_chunks::<4>().0.contains(&[0, 255, 0, 255]));
    }
}
