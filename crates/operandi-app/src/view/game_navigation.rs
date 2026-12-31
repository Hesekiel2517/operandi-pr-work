//! Game Navigation (GAME-NAVIGATION.md, GNV-01..22): walk through the scene
//! with the keyboard and look round with the mouse, in a Perspective or
//! Camera view. Esc leaves.
//!
//! While it is on, the window's keys, wheel and pointer go to it alone
//! (`game_navigation_take_input`, from `raw_input_hook`, help_mode.rs's
//! way), and once a frame the view moves (`tick_game_navigation`). In a
//! Camera view the camera item is written once, on leaving, as one undo
//! step (`navigation_settled` waits for that).
use crate::camera::{View, up_frame};
use crate::*;
use std::collections::BTreeSet;
use std::time::Instant;

pub(crate) const COMMAND: &str = "operandi.view.gameNavigation";
/// Metres a second at Speed 1 (GNV-05).
const WALK: f64 = 0.2;
/// Degrees the view turns per point of mouse travel at Turn Speed 1
/// (GNV-06).
const LOOK: f64 = 0.29;
/// GNV-04: what one press adds, which is also the least there is.
const SPEED_STEP: f64 = 0.01;
const TURN_STEP: f64 = 0.1;
/// How far from a surface Collision stops (GNV-12).
const CLEARANCE: f64 = 0.02;
/// Longest step one frame may make, seconds: a hitch doesn't jump the view.
const LONGEST_STEP: f64 = 0.1;
/// Trackpad travel that counts as one wheel notch, points.
const NOTCH: f32 = 20.;

/// The held keys, by their place on the keyboard: W A S D are Z Q S D on a
/// French one.
const MOVES: [Key; 6] = [Key::W, Key::S, Key::A, Key::D, Key::Space, Key::C];

pub(crate) struct GameNavigation {
    pub(crate) on: bool,
    /// GNV-03: how it starts, and kept until the app quits.
    pub(crate) fly: bool,
    pub(crate) collision: bool,
    pub(crate) invert_y: bool,
    pub(crate) show_info: bool,
    pub(crate) speed: f64,
    pub(crate) turn_speed: f64,
    held: BTreeSet<Key>,
    /// Shift (Run) and Ctrl (Crawl).
    run: bool,
    crawl: bool,
    /// Mouse travel not turned into a look yet, points.
    look: Vec2,
    /// The platform sends the mouse's own travel; the pointer's place is
    /// then not needed.
    travels: bool,
    pointer: Option<Pos2>,
    wheel: f32,
    reset: bool,
    leave: bool,
    /// Esc's press was taken: its release goes too.
    escape_held: bool,
    last: Option<Instant>,
}

impl Default for GameNavigation {
    fn default() -> Self {
        Self {
            on: false,
            fly: true,
            collision: false,
            invert_y: false,
            show_info: false,
            speed: 1.,
            turn_speed: 1.,
            held: BTreeSet::new(),
            run: false,
            crawl: false,
            look: Vec2::ZERO,
            travels: false,
            pointer: None,
            wheel: 0.,
            reset: false,
            leave: false,
            escape_held: false,
            last: None,
        }
    }
}

/// `value` after `presses` steps, on whole steps and never below one.
fn stepped(value: f64, presses: f64, step: f64) -> f64 {
    ((value / step + presses).round() * step).max(step)
}

impl GameNavigation {
    /// Takes one frame's input out of the window.
    fn take(&mut self, input: &mut RawInput) {
        let ppp = input
            .viewports
            .get(&input.viewport_id)
            .and_then(|v| v.native_pixels_per_point)
            .unwrap_or(1.);
        let mut travel = Vec2::ZERO;
        let mut pointer = Vec2::ZERO;
        let mut kept = Vec::new();
        for event in std::mem::take(&mut input.events) {
            match event {
                // Quit, Hide and the like still work on a Mac.
                Event::Key { modifiers, .. } if modifiers.mac_cmd => kept.push(event),
                Event::Key {
                    key,
                    physical_key,
                    pressed,
                    repeat,
                    ..
                } => self.key(key, physical_key.unwrap_or(key), pressed, repeat),
                // Ctrl+C, Crawl with Down, arrives as Copy on Windows and
                // Linux; its release comes as the key.
                Event::Copy => {
                    self.held.insert(Key::C);
                }
                Event::MouseMoved(d) => {
                    self.travels = true;
                    // macOS counts in points, the others in pixels.
                    travel += if cfg!(target_os = "macos") {
                        d
                    } else {
                        d / ppp
                    };
                }
                Event::PointerMoved(p) => {
                    if let Some(from) = self.pointer.replace(p) {
                        pointer += p - from;
                    }
                }
                Event::MouseWheel { unit, delta, .. } => {
                    self.wheel += match unit {
                        egui::MouseWheelUnit::Point => delta.y / NOTCH,
                        _ => delta.y.signum() * f32::from(u8::from(delta.y != 0.)),
                    };
                }
                Event::WindowFocused(false) => {
                    self.leave = true;
                    kept.push(event);
                }
                Event::Text(_)
                | Event::Cut
                | Event::Paste(_)
                | Event::PointerButton { .. }
                | Event::Zoom(_)
                | Event::Touch { .. } => {}
                event => kept.push(event),
            }
        }
        self.look += if self.travels { travel } else { pointer };
        let notches = self.wheel.trunc();
        self.wheel -= notches;
        self.speed = stepped(self.speed, f64::from(notches), SPEED_STEP);
        self.run = input.modifiers.shift;
        self.crawl = input.modifiers.ctrl;
        if !input.modifiers.mac_cmd {
            input.modifiers = Modifiers::NONE;
        }
        input.events = kept;
    }

    fn key(&mut self, key: Key, place: Key, pressed: bool, repeat: bool) {
        if MOVES.contains(&place) {
            if pressed {
                self.held.insert(place);
            } else {
                self.held.remove(&place);
            }
            return;
        }
        if !pressed {
            return;
        }
        match key {
            Key::Equals | Key::Plus => self.speed = stepped(self.speed, 1., SPEED_STEP),
            Key::Minus => self.speed = stepped(self.speed, -1., SPEED_STEP),
            Key::CloseBracket => self.turn_speed = stepped(self.turn_speed, 1., TURN_STEP),
            Key::OpenBracket => self.turn_speed = stepped(self.turn_speed, -1., TURN_STEP),
            _ if repeat => {}
            Key::F => self.fly = !self.fly,
            Key::G => self.collision = !self.collision,
            Key::Y => self.invert_y = !self.invert_y,
            Key::I => self.show_info = !self.show_info,
            Key::R => self.reset = true,
            Key::Escape => {
                self.leave = true;
                self.escape_held = true;
            }
            _ => {}
        }
    }

    /// Metres a second now (GNV-02, GNV-05).
    fn pace(&self) -> f64 {
        let run = if self.run { 2. } else { 1. };
        let crawl = if self.crawl { 0.5 } else { 1. };
        WALK * self.speed * run * crawl
    }

    /// The held keys as forward, right and up, one long at most.
    fn heading(&self) -> DVec3 {
        let way = |plus, minus| {
            f64::from(u8::from(self.held.contains(&plus)))
                - f64::from(u8::from(self.held.contains(&minus)))
        };
        DVec3::new(
            way(Key::W, Key::S),
            way(Key::D, Key::A),
            way(Key::Space, Key::C),
        )
        .clamp_length_max(1.)
    }
}

impl Operandi {
    /// The Game Navigation button: starts it, in a view it works in.
    pub(crate) fn start_game_navigation(&mut self) {
        let flat = self.camera.view != View::Perspective && !self.camera.looks_through();
        if flat || self.is_uv_view(self.active_view) {
            self.refuse("Game Navigation needs a Perspective or Camera view");
            return;
        }
        // The walk takes over from a turntable, and in a Camera view starts
        // with nothing left to write.
        self.view_motion = None;
        self.flush_camera_view();
        let g = &mut self.game_navigation;
        *g = GameNavigation {
            on: true,
            fly: g.fly,
            collision: g.collision,
            invert_y: g.invert_y,
            show_info: g.show_info,
            speed: g.speed,
            turn_speed: g.turn_speed,
            ..Default::default()
        };
        self.status = "Game Navigation: Esc leaves".into();
        if let Some(ctx) = &self.frame_ctx {
            // The Mac holds the pointer still; the others keep it in the
            // window, and it goes back to the middle after every move.
            let grab = if cfg!(target_os = "macos") {
                egui::CursorGrab::Locked
            } else {
                egui::CursorGrab::Confined
            };
            ctx.send_viewport_cmd(ViewportCommand::CursorGrab(grab));
            ctx.send_viewport_cmd(ViewportCommand::CursorVisible(false));
        }
    }

    fn leave_game_navigation(&mut self, ctx: &Context) {
        let g = &mut self.game_navigation;
        g.on = false;
        g.held.clear();
        // GNV-20, GNV-21: the camera item, once.
        self.flush_camera_view();
        ctx.send_viewport_cmd(ViewportCommand::CursorGrab(egui::CursorGrab::None));
        ctx.send_viewport_cmd(ViewportCommand::CursorVisible(true));
        self.status = "Left Game Navigation".into();
    }

    /// The raw-input step: while it is on, nothing else sees the keys or
    /// the mouse.
    pub(crate) fn game_navigation_take_input(&mut self, input: &mut RawInput) {
        if input.viewport_id != ViewportId::ROOT {
            return;
        }
        let g = &mut self.game_navigation;
        if g.on {
            g.take(input);
            // Nothing under the held pointer stays lit.
            input.events.push(Event::PointerGone);
        } else if g.escape_held {
            input.events.retain(|e| {
                let release = matches!(
                    e,
                    Event::Key {
                        key: Key::Escape,
                        pressed: false,
                        ..
                    }
                );
                g.escape_held &= !release;
                !release
            });
        }
    }

    /// Once a frame: look, walk, or leave.
    pub(crate) fn tick_game_navigation(&mut self, ctx: &Context) {
        if !self.game_navigation.on {
            return;
        }
        let now = Instant::now();
        let since = self.game_navigation.last.replace(now);
        let dt = since.map_or(0., |t| now.duration_since(t).as_secs_f64());
        let moved = self.game_navigation.look != Vec2::ZERO;
        self.game_navigation_step(dt.min(LONGEST_STEP));
        if std::mem::take(&mut self.game_navigation.leave) {
            self.leave_game_navigation(ctx);
            return;
        }
        if moved && !cfg!(target_os = "macos") {
            let home = self.nav_rect().center();
            self.game_navigation.pointer = Some(home);
            ctx.send_viewport_cmd(ViewportCommand::CursorPosition(home));
        }
        ctx.request_repaint();
    }

    /// `dt` seconds of walking with the keys held now, after the mouse's
    /// travel turned the view.
    pub(crate) fn game_navigation_step(&mut self, dt: f64) {
        let g = &mut self.game_navigation;
        let mut look = std::mem::take(&mut g.look);
        if g.invert_y {
            look.y = -look.y;
        }
        let turn = LOOK * g.turn_speed;
        let reset = std::mem::take(&mut g.reset);
        if look != Vec2::ZERO {
            self.camera
                .look_by(f64::from(look.x) * turn, f64::from(look.y) * turn);
        }
        if reset {
            self.reset_game_navigation();
        }
        let g = &self.game_navigation;
        let step = g.heading() * g.pace() * dt;
        if step == DVec3::ZERO {
            return;
        }
        let (_, _, _, along) = self.camera.basis();
        let yaw = self.camera.yaw;
        let frame = up_frame();
        // GNV-13: left and right are always level, and with Fly off so are
        // forward and back, at the same speed.
        let right = frame * DVec3::new(yaw.cos(), 0., -yaw.sin());
        let level = frame * DVec3::new(-yaw.sin(), 0., -yaw.cos());
        let forward = if g.fly { along } else { level };
        let ways = [(forward, step.x), (right, step.y)];
        for (way, length) in ways {
            // GNV-02: Collision stops forward, left and right, not back.
            let stops = self.game_navigation.collision && (way == right || length > 0.);
            let length = if stops {
                self.clear_way(way * length.signum(), length.abs()) * length.signum()
            } else {
                length
            };
            self.camera.target += way * length;
        }
        self.camera.target += frame * DVec3::Y * step.z;
    }

    /// GNV-14: both speeds back to 1, and a straight front view of the
    /// origin from as far as the view is now.
    fn reset_game_navigation(&mut self) {
        self.game_navigation.speed = 1.;
        self.game_navigation.turn_speed = 1.;
        let c = &mut self.camera;
        c.target = DVec3::ZERO;
        c.yaw = 0.;
        c.pitch = 0.;
        c.roll = 0.;
    }

    /// How much of `length` the eye can go along `way` before it is
    /// `CLEARANCE` from a surface (GNV-12).
    fn clear_way(&self, way: DVec3, length: f64) -> f64 {
        if length == 0. || self.gpu_memory.frozen {
            return length;
        }
        // The view's own surface, picked by an eye turned that way.
        let (eye, _, up, _) = self.camera.basis();
        let mut looking = self.camera.clone();
        looking.view = View::Perspective;
        looking.set_orientation(-way, up);
        looking.target = eye + way * looking.distance;
        let r = self.nav_rect();
        match self.pick_surface().pick(&looking, r.center(), r) {
            Some((_, _, hit)) => (hit - CLEARANCE).clamp(0., length),
            None => length,
        }
    }

    /// The panel with the keys at the bottom of the view and, with Show
    /// Info on, the numbers at its top left (GNV-07).
    pub(crate) fn draw_game_navigation(&self, painter: &Painter, r: Rect) {
        let g = &self.game_navigation;
        if !g.on || self.drawing_view != self.active_view {
            return;
        }
        let panel = |text: String, anchor: Align2, at: Pos2| {
            let galley = painter.layout_no_wrap(text, FontId::proportional(11.), theme::text());
            let rect = anchor.anchor_size(at, galley.size());
            painter.rect_filled(rect.expand(6.), 3., theme::panel());
            painter.galley(rect.min, galley, theme::text());
        };
        let on = |on: bool| if on { "on" } else { "off" };
        panel(
            format!(
                "W S A D: move · Space C: up, down · Shift: run · Ctrl: crawl · Mouse: look · R: reset · Esc: leave\n\
                 = - or wheel: speed · ] [: turn speed · F: fly {} · G: collision {} · Y: invert Y {} · I: info {}",
                on(g.fly),
                on(g.collision),
                on(g.invert_y),
                on(g.show_info),
            ),
            Align2::CENTER_BOTTOM,
            r.center_bottom() - vec2(0., 14.),
        );
        if g.show_info {
            let eye = self.camera.basis().0;
            panel(
                format!(
                    "Speed {:.2}\nTurn Speed {:.1}\nX {:.3} m\nY {:.3} m\nZ {:.3} m",
                    g.speed, g.turn_speed, eye.x, eye.y, eye.z
                ),
                Align2::LEFT_TOP,
                r.left_top() + vec2(14., 14. + viewport_buttons::HEADER_CLEARANCE),
            );
        }
    }
}
