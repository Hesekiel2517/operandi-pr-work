//! 2D Pan/Zoom (#2551): a magnifying glass for a Camera view. The picture
//! is scaled and slid across the view while the camera item, its render,
//! undo and the scene file stay as they are.
//!
//! Scaling lengthens the view's lens. Sliding offsets the picture on
//! screen (`Camera::view_shift`): the eye never moves or turns, so the
//! picture keeps its perspective and lines up with the Background Image
//! at every zoom. Everything that places things on screen (`project`,
//! `ray`, the graphics card's `camera_uniform`) reads those two.
use crate::camera::Camera;
use crate::input::NavigationKind;
use crate::unavailable::Gate;
use crate::*;
use glam::DVec2;
use operandi_core::command_line;
use operandi_core::command_runtime::CommandState;

/// `[value:bool]`; bare toggles.
pub(crate) const COMMAND: &str = "operandi.view3d.panZoom2d";
pub(crate) const RESET: &str = "operandi.view3d.resetPanZoom2d";
/// The most the picture is enlarged (6400%): single pixels of a 4K
/// Background Image are easy to see, and the graphics card's single
/// precision still places points well within one.
const MAX_ZOOM: f64 = 64.;
/// Above this the picture counts as enlarged: a rounding error away from
/// 100% doesn't.
const HOME_SLACK: f64 = 1e-9;
/// Boxes dragged smaller than this (points) don't zoom, as in `box_zoom`.
const LEAST_BOX: f32 = 4.;
/// The badge's text size, its distance under the view's top edge (clear of
/// the header's buttons) and the room its plate leaves round it (points).
const BADGE_TEXT: f32 = 12.;
const BADGE_TOP: f32 = 34.;
const BADGE_ROOM: Vec2 = vec2(6., 3.);

/// A view's 2D Pan/Zoom: what the user set, and what the view's lens and
/// picture offset hold of it now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanZoom2d {
    pub on: bool,
    /// 1 shows the whole picture.
    zoom: f64,
    /// The spot of the picture shown where its centre sits at 100%, in
    /// picture widths right of and heights below that centre.
    focus: DVec2,
    /// How many times the camera item's own lens `Camera::lens` is now.
    drawn: f64,
    /// Where the eye's straight ahead lies, right of and above the view's
    /// centre, in view heights.
    shift: DVec2,
    /// The camera item this is for: looking through another one shows its
    /// whole picture.
    item: Option<u64>,
}
impl Default for PanZoom2d {
    fn default() -> Self {
        Self {
            on: false,
            zoom: 1.,
            focus: DVec2::ZERO,
            drawn: 1.,
            shift: DVec2::ZERO,
            item: None,
        }
    }
}

fn screen(v: Vec2) -> DVec2 {
    DVec2::new(v.x.into(), v.y.into())
}

impl PanZoom2d {
    /// The zoom shown now: 1 while it is off.
    fn shown(&self) -> f64 {
        if self.on { self.zoom } else { 1. }
    }
    fn at_home(&self) -> bool {
        self.zoom <= 1. + HOME_SLACK && self.focus.length() <= HOME_SLACK
    }
    /// Keep the zoom in range and the focus on the picture, with less room
    /// to slide the nearer to 100%, where the picture sits centred.
    fn limit(&mut self) {
        self.zoom = self.zoom.clamp(1., MAX_ZOOM);
        let room = 0.5 * (2. * (1. - 1. / self.zoom)).min(1.);
        self.focus = self.focus.clamp(DVec2::splat(-room), DVec2::splat(room));
    }
    /// Enlarge `times` more, keeping what is under `p` there. `picture` is
    /// where the whole picture sits at 100%.
    fn zoom_about(&mut self, p: Pos2, times: f64, picture: Rect) {
        if !(times.is_finite() && times > 0.) {
            return;
        }
        let from = screen(p - picture.center()) / screen(picture.size());
        let zoom = (self.zoom * times).clamp(1., MAX_ZOOM);
        self.focus += from / self.zoom - from / zoom;
        self.zoom = zoom;
        self.limit();
    }
    /// Slide the picture by `delta` points.
    fn slide(&mut self, delta: Vec2, picture: Rect) {
        self.focus -= screen(delta) / (screen(picture.size()) * self.zoom);
        self.limit();
    }
    /// Make `area` of the view `r` fill it.
    fn fill(&mut self, area: Rect, r: Rect, picture: Rect) {
        let share = (area.width() / r.width()).max(area.height() / r.height());
        // Limited only once enlarged: at 100% there is no room to slide.
        let aside = screen(area.center() - r.center());
        self.focus += aside / (screen(picture.size()) * self.zoom);
        self.zoom_about(r.center(), 1. / f64::from(share), picture);
    }
    /// The whole picture's rectangle as shown; `picture` is where it sits
    /// at 100%.
    pub fn shown_picture(&self, picture: Rect) -> Rect {
        let zoom = self.shown();
        if !self.on || self.at_home() {
            return picture;
        }
        let size = picture.size() * zoom as f32;
        let slid = self.focus * screen(picture.size()) * zoom;
        Rect::from_center_size(picture.center() - vec2(slid.x as f32, slid.y as f32), size)
    }
}

impl Camera {
    /// Whether 2D Pan/Zoom takes this view's navigation: it is on, and the
    /// view looks through a camera.
    pub fn pans_in_2d(&self) -> bool {
        self.through && self.pan_zoom.on
    }
    /// Where the eye's straight ahead lies in the view, right of and above
    /// its centre, in view heights. Zero but in a zoomed Camera view.
    pub fn view_shift(&self) -> DVec2 {
        self.pan_zoom.shift
    }
    /// The same on screen in `r`: the point straight ahead of the eye.
    pub fn straight_ahead(&self, r: Rect) -> Pos2 {
        let s = self.pan_zoom.shift * f64::from(r.height());
        r.center() + vec2(s.x as f32, -s.y as f32)
    }
    /// The lens was just set from the camera item: apply 2D Pan/Zoom anew.
    pub fn pan_zoom_from_item(&mut self, picture: Rect, r: Rect) {
        self.pan_zoom.drawn = 1.;
        self.apply_pan_zoom(picture, r);
    }
    /// Bring the lens and the picture's offset in line with `pan_zoom`.
    /// `picture` is where the whole picture sits in the view `r` at 100%.
    fn apply_pan_zoom(&mut self, picture: Rect, r: Rect) {
        let p = &mut self.pan_zoom;
        let zoom = p.shown();
        self.lens *= zoom / p.drawn;
        p.drawn = zoom;
        p.shift = DVec2::ZERO;
        if p.on && !p.at_home() && r.height() > 0. {
            // Straight ahead sits at the view's centre at 100%: scale its
            // place from the picture's centre, then slide it.
            let ahead = screen(r.center() - picture.center());
            let slid = (ahead - p.focus * screen(picture.size())) * zoom - ahead;
            p.shift = DVec2::new(slid.x, -slid.y) / f64::from(r.height());
        }
    }
    /// This Camera view shows camera `item` now: 2D Pan/Zoom starts afresh
    /// when that is another one than before.
    pub fn pan_zoom_for(&mut self, item: u64) {
        if self.pan_zoom.item != Some(item) {
            self.drop_pan_zoom();
            self.pan_zoom.item = Some(item);
        }
    }
    /// Forget 2D Pan/Zoom: the view shows something else from now on.
    pub fn drop_pan_zoom(&mut self) {
        self.lens /= self.pan_zoom.drawn;
        self.pan_zoom = PanZoom2d::default();
    }
}

impl Operandi {
    /// Change this Camera view's 2D Pan/Zoom and show it at once.
    /// `change` gets where the whole picture sits in `r` at 100%.
    fn change_pan_zoom(&mut self, r: Rect, change: impl FnOnce(&mut PanZoom2d, Rect)) {
        let (Some(picture), Some(id)) = (self.whole_camera_picture(r), self.through_camera())
        else {
            return;
        };
        self.camera.pan_zoom_for(id);
        change(&mut self.camera.pan_zoom, picture);
        self.camera.apply_pan_zoom(picture, r);
    }

    /// Zoom by `factor` (< 1 is closer, as for the view distance) about
    /// `p`. `false`, changing nothing, unless 2D Pan/Zoom is on here.
    pub(crate) fn zoom_in_2d(&mut self, p: Pos2, factor: f64, r: Rect) -> bool {
        if !self.camera.pans_in_2d() {
            return false;
        }
        self.change_pan_zoom(r, |z, picture| z.zoom_about(p, 1. / factor, picture));
        true
    }

    /// A navigation drag from `from` to `to`. `false`, changing nothing,
    /// unless 2D Pan/Zoom is on here. Then no drag moves the camera: those
    /// that would turn it slide the picture, as in the flat views.
    pub(crate) fn navigate_in_2d(
        &mut self,
        kind: NavigationKind,
        from: Pos2,
        to: Pos2,
        r: Rect,
    ) -> bool {
        if !self.camera.pans_in_2d() {
            return false;
        }
        let delta = to - from;
        match kind {
            // Nothing moves until release (`box_zoom`).
            NavigationKind::BoxZoom => {}
            NavigationKind::Zoom => {
                let factor = self.input_preferences.options.drag_zoom_factor(delta);
                self.zoom_in_2d(from, factor, r);
            }
            NavigationKind::PanVertical => {
                self.change_pan_zoom(r, |z, picture| z.slide(vec2(0., delta.y), picture));
            }
            NavigationKind::Pan
            | NavigationKind::Orbit
            | NavigationKind::Look
            | NavigationKind::Roll => {
                self.change_pan_zoom(r, |z, picture| z.slide(delta, picture));
            }
        }
        true
    }

    /// Box Zoom: the dragged `area` fills the view.
    pub(crate) fn box_zoom_in_2d(&mut self, area: Rect, r: Rect) -> bool {
        if !self.camera.pans_in_2d() {
            return false;
        }
        if area.width() >= LEAST_BOX && area.height() >= LEAST_BOX {
            self.change_pan_zoom(r, |z, picture| z.fill(area, r, picture));
        }
        true
    }

    /// Re-centre: what is under the pointer goes to the middle.
    pub(crate) fn recentre_in_2d(&mut self, r: Rect) -> bool {
        if !self.camera.pans_in_2d() {
            return false;
        }
        match self.nav_pointer.filter(|p| r.contains(*p)) {
            Some(p) => self.change_pan_zoom(r, |z, picture| z.slide(r.center() - p, picture)),
            None => self.status = "Re-centre: point at the view".into(),
        }
        true
    }

    /// A 3D mouse's push: `right` and `up` in view distances. Its zoom goes
    /// through `zoom_toward_surface`, as every other zoom's does.
    pub(crate) fn push_in_2d(&mut self, right: f64, up: f64, r: Rect) -> bool {
        if !self.camera.pans_in_2d() {
            return false;
        }
        // A view distance spans this many points at the unzoomed lens, so
        // the picture slides at one speed on screen at every zoom.
        let span = f64::from(r.height()) * self.camera.lens / self.camera.pan_zoom.drawn;
        let delta = vec2((-right * span) as f32, (up * span) as f32);
        self.change_pan_zoom(r, |z, picture| z.slide(delta, picture));
        true
    }

    /// Frame while 2D Pan/Zoom shows part of the picture: show all of it
    /// again and leave the camera alone. `false` with nothing to put back.
    pub(crate) fn frame_in_2d(&mut self) -> bool {
        if !self.camera.pans_in_2d() || self.camera.pan_zoom.at_home() {
            return false;
        }
        self.reset_pan_zoom();
        true
    }

    /// Reset 2D Pan/Zoom: the whole picture again. It stays on or off.
    pub(crate) fn reset_pan_zoom(&mut self) {
        let r = self.nav_rect();
        self.change_pan_zoom(r, |z, _| {
            z.zoom = 1.;
            z.focus = DVec2::ZERO;
        });
    }

    /// Turn 2D Pan/Zoom on or off in this view. Off shows the whole
    /// picture; on again goes back to the same spot.
    pub(crate) fn set_pan_zoom(&mut self, on: bool) {
        let r = self.nav_rect();
        // A camera move still waiting to be written goes first.
        self.flush_camera_view();
        self.change_pan_zoom(r, |z, _| z.on = on);
        self.status = if on {
            "2D Pan/Zoom on: zoom and pan the picture, the camera stays put".into()
        } else {
            "2D Pan/Zoom off: zoom and pan move the camera again".into()
        };
    }

    /// Why 2D Pan/Zoom can't be used in this view, if so.
    fn pan_zoom_unavailable(&self) -> Option<&'static str> {
        (!self.camera.through || self.is_uv_view(self.active_view))
            .then_some("2D Pan/Zoom needs a Camera view")
    }

    /// The Camera sub-menu's two entries. Returns whether one was picked.
    pub(crate) fn pan_zoom_entries(&mut self, ui: &mut Ui) -> bool {
        let unavailable = self.pan_zoom_unavailable();
        let on = self.camera.pans_in_2d();
        let toggle = ui
            .gated(
                crate::unavailable::unless(unavailable.is_none(), unavailable.unwrap_or_default()),
                egui::Button::selectable(on, "2D Pan/Zoom"),
            )
            .on_hover_text(
                "Zoom and pan the picture without moving the camera or changing the render",
            );
        let reset = ui.gated(
            crate::unavailable::unless(
                on && !self.camera.pan_zoom.at_home(),
                "The whole picture is shown",
            ),
            egui::Button::selectable(false, "Reset 2D Pan/Zoom"),
        );
        self.toolbox_rects
            .insert("Camera view: 2D Pan/Zoom".into(), toggle.rect);
        self.toolbox_rects
            .insert("Camera view: Reset 2D Pan/Zoom".into(), reset.rect);
        if toggle.clicked() {
            self.execute(&format!("{COMMAND} {}", !on));
        } else if reset.clicked() {
            self.execute(RESET);
        }
        toggle.clicked() || reset.clicked()
    }

    /// What the badge says ("2D 400%"), while 2D Pan/Zoom is on.
    pub(crate) fn pan_zoom_badge(&self) -> Option<String> {
        self.camera
            .pans_in_2d()
            .then(|| format!("2D {:.0}%", self.camera.pan_zoom.zoom * 100.))
    }

    /// The badge, at the top of the view's middle.
    pub(crate) fn draw_pan_zoom_badge(&self, painter: &egui::Painter, r: Rect) {
        let Some(text) = self.pan_zoom_badge() else {
            return;
        };
        let font = FontId::proportional(BADGE_TEXT);
        let galley = painter.layout_no_wrap(text, font, theme::text());
        let top = r.center_top() + vec2(-galley.size().x * 0.5, BADGE_TOP);
        painter.rect_filled(
            Rect::from_min_size(top, galley.size()).expand2(BADGE_ROOM),
            BADGE_ROOM.y,
            theme::viewport::camera_frame_shade(),
        );
        painter.galley(top, galley, theme::text());
    }

    /// `operandi.view3d.panZoom2d [value]`: bare toggles.
    pub(crate) fn pan_zoom_command(&mut self, rest: &str) {
        if let Some(why) = self.pan_zoom_unavailable() {
            self.status = why.into();
            return;
        }
        let mut words = rest.split_whitespace();
        let value = words.next().map(command_line::named);
        let on = match value.map(|(name, v)| (name, v.to_ascii_lowercase())) {
            None => Some(!self.camera.pan_zoom.on),
            Some((name, v)) if name.is_none_or(|n| n.eq_ignore_ascii_case("value")) => {
                match v.as_str() {
                    "1" | "true" | "on" => Some(true),
                    "0" | "false" | "off" => Some(false),
                    _ => None,
                }
            }
            Some(_) => None,
        };
        match on.filter(|_| words.next().is_none()) {
            Some(on) => self.set_pan_zoom(on),
            None => self.status = format!("Use {COMMAND} [value:true|false]"),
        }
    }

    /// `operandi.view3d.resetPanZoom2d`.
    pub(crate) fn reset_pan_zoom_command(&mut self) {
        match self.pan_zoom_unavailable() {
            Some(why) => self.status = why.into(),
            None => self.reset_pan_zoom(),
        }
    }

    /// The toggle's `?` answer: lit while on, greyed outside Camera views
    /// (UIC-223).
    pub(crate) fn pan_zoom_state(&self) -> CommandState {
        match self.pan_zoom_unavailable() {
            Some(why) => CommandState::unless(Some(why)),
            None => CommandState::lit(self.camera.pan_zoom.on),
        }
    }
}
