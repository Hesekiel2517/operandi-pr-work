//! 2D Pan/Zoom in Camera views (#2551).
use super::pan_zoom_2d::{COMMAND, RESET};
use crate::camera_light_ui::SETTLE;
use crate::input::NavigationKind;
use crate::tests::draw;
use crate::*;
use glam::dvec3;
use operandi_core::camera_light::{CameraEdit, Projection, item_frame};
use operandi_core::item_list::AddItemKind;

const SIZE: Vec2 = vec2(1200., 800.);

fn rect() -> Rect {
    Rect::from_min_size(pos2(30., 40.), vec2(900., 600.))
}

/// A box in front of the new scene's own camera, looked at through it with
/// 2D Pan/Zoom on. The camera's id too.
fn app() -> (Operandi, u64) {
    let mut a = crate::tests::box_app();
    let id = a.editor.scene.render_camera().unwrap_or_else(|| {
        a.add_item(AddItemKind::Camera);
        a.editor.scene.selection.item.unwrap()
    });
    a.viewport_rect = rect();
    a.look_through(id).unwrap();
    a.sync_camera_view(rect());
    a.frame(false);
    a.sync_camera_view(rect());
    a.execute(COMMAND);
    assert!(a.camera.pans_in_2d(), "{}", a.status);
    (a, id)
}

fn wheel(a: &mut Operandi, at: Pos2) {
    a.wheel_zoom(Some(at), 120., rect());
    a.sync_camera_view(rect());
}

fn percent(a: &Operandi) -> f64 {
    let badge = a.pan_zoom_badge().unwrap();
    let number = badge.trim_start_matches("2D ").trim_end_matches('%');
    number.parse().unwrap()
}

/// Everything a camera move would change.
fn untouched(a: &Operandi, id: u64) -> (operandi_core::Item, usize, [f64; 6]) {
    let item = a.editor.scene.item(id).unwrap().clone();
    let undo = a.editor.history.undo.len();
    (item, undo, a.camera.placement())
}

fn same(a: &Operandi, id: u64, before: &(operandi_core::Item, usize, [f64; 6])) {
    let now = untouched(a, id);
    assert_eq!(now.0.transform, before.0.transform);
    assert_eq!(now.0.camera, before.0.camera);
    assert_eq!(now.1, before.1, "no undo step");
    assert_eq!(now.2, before.2, "the eye stays");
}

#[test]
fn the_wheel_enlarges_the_picture_about_the_pointer() {
    let (mut a, id) = app();
    let before = untouched(&a, id);
    let at = rect().center() + vec2(120., -70.);
    let (o, d) = a.camera.ray(at, rect());
    let seen = o + d * 5.;
    let lens = a.camera.lens;
    for _ in 0..6 {
        wheel(&mut a, at);
    }
    assert!(a.camera.lens > lens * 1.5, "{} from {lens}", a.camera.lens);
    let (now, _) = a.camera.project(seen, rect()).unwrap();
    assert!((now - at).length() < 0.05, "{now:?} vs {at:?}");
    assert!((percent(&a) - 100. * a.camera.lens / lens).abs() < 1.);
    same(&a, id, &before);
    // Back out: never smaller than the whole picture, and centred again.
    for _ in 0..40 {
        a.wheel_zoom(Some(at), -120., rect());
    }
    a.sync_camera_view(rect());
    assert_eq!(a.camera.lens, lens);
    assert_eq!(a.camera.view_shift(), glam::DVec2::ZERO);
}

#[test]
fn no_navigation_moves_the_camera_while_it_is_on() {
    let (mut a, id) = app();
    wheel(&mut a, rect().center());
    a.zoom_step(true);
    let before = untouched(&a, id);
    let c = rect().center();
    for kind in [
        NavigationKind::Pan,
        NavigationKind::PanVertical,
        NavigationKind::Orbit,
        NavigationKind::Look,
        NavigationKind::Roll,
        NavigationKind::Zoom,
    ] {
        let shown = a.camera_view_picture(rect()).unwrap();
        a.navigate_gesture(kind, c, c, c + vec2(8., 12.), rect());
        a.navigate(kind, vec2(3., 4.), rect());
        assert_ne!(a.camera_view_picture(rect()).unwrap(), shown, "{kind:?}");
    }
    a.box_zoom(Rect::from_center_size(c, vec2(200., 100.)), rect());
    a.nav_pointer = Some(c + vec2(40., 40.));
    a.recentre();
    assert!(a.push_in_2d(0.1, 0.1, rect()));
    a.frame(false);
    a.sync_camera_view(rect());
    std::thread::sleep(SETTLE);
    a.sync_camera_view(rect());
    a.flush_camera_view();
    same(&a, id, &before);
}

#[test]
fn a_pan_follows_the_pointer_and_stops_at_the_picture() {
    let (mut a, _) = app();
    for _ in 0..3 {
        a.zoom_step(true);
    }
    assert_eq!(percent(&a), 800.);
    let c = rect().center();
    let p = a.camera.target;
    let (from, _) = a.camera.project(p, rect()).unwrap();
    a.navigate_from(NavigationKind::Orbit, c, c + vec2(35., -20.), rect());
    let (to, _) = a.camera.project(p, rect()).unwrap();
    assert!((to - from - vec2(35., -20.)).length() < 0.01);
    a.navigate_from(NavigationKind::Pan, c, c + vec2(1e6, 1e6), rect());
    let picture = a.camera_view_picture(rect()).unwrap();
    assert!(
        (picture.left_top() - c).length() < 0.5,
        "its corner reaches the middle and no further: {picture:?}"
    );
}

#[test]
fn a_box_zoom_and_recentre_put_their_spot_in_the_middle() {
    let (mut a, _) = app();
    let area = Rect::from_center_size(rect().center() + vec2(90., 60.), vec2(225., 150.));
    let (o, d) = a.camera.ray(area.center(), rect());
    a.box_zoom(area, rect());
    assert_eq!(percent(&a), 400.);
    let (now, _) = a.camera.project(o + d * 3., rect()).unwrap();
    assert!((now - rect().center()).length() < 0.05, "{now:?}");
    let at = rect().center() + vec2(-50., 30.);
    let (o, d) = a.camera.ray(at, rect());
    a.nav_pointer = Some(at);
    a.recentre();
    let (now, _) = a.camera.project(o + d * 3., rect()).unwrap();
    assert!((now - rect().center()).length() < 0.05, "{now:?}");
}

/// The model, the picture's frame, the Background Image and the graphics
/// card's camera agree at every zoom, with a Film Offset too.
#[test]
fn everything_stays_aligned_while_zoomed() {
    for projection in [Projection::Perspective, Projection::Orthographic] {
        let (mut a, id) = app();
        for edit in [
            CameraEdit::Projection(projection),
            CameraEdit::FilmOffsetX(0.007),
            CameraEdit::FilmOffsetY(-0.003),
        ] {
            a.run(Command::EditCamera { item: id, edit });
        }
        let r = rect();
        a.sync_camera_view(r);
        // World points on the whole picture's corners.
        let corners = a.camera_frame_corners(r, 1., 1.).unwrap();
        a.zoom_step(true);
        a.navigate_from(
            NavigationKind::Pan,
            r.center(),
            r.center() + vec2(70., 40.),
            r,
        );
        a.sync_camera_view(r);
        a.wheel_zoom(Some(r.center() + vec2(200., 90.)), 120., r);
        a.sync_camera_view(r);
        let picture = a.camera_view_picture(r).unwrap();
        let shown = [
            picture.left_top(),
            picture.right_top(),
            picture.right_bottom(),
            picture.left_bottom(),
        ];
        let now = a.camera_frame_corners(r, 1., 1.).unwrap();
        let u = crate::gpu_scene::camera_uniform(&a.camera, r, false);
        let axis = |i: usize| dvec3(u[i].into(), u[i + 1].into(), u[i + 2].into());
        for ((world, corner), background) in corners.iter().zip(shown).zip(now) {
            let (p, z) = a.camera.project(*world, r).unwrap();
            assert!(
                (p - corner).length() < 0.05,
                "{projection:?} {p:?} {corner:?}"
            );
            assert!((background - *world).length() < 1e-4, "{projection:?}");
            assert_eq!(a.camera.projector(r).project(*world).unwrap().0, p);
            // As the shaders place it.
            let d = *world - axis(0);
            let w = if projection == Projection::Perspective {
                z
            } else {
                1.
            };
            let x = d.dot(axis(4)) * f64::from(u[16]) / w + f64::from(u[7]);
            let y = d.dot(axis(8)) * f64::from(u[17]) / w + f64::from(u[11]);
            let card = r.center() + vec2(x as f32 * r.width(), -y as f32 * r.height()) * 0.5;
            assert!((card - p).length() < 0.05, "{projection:?} {card:?} {p:?}");
            // And the painting tools and Project from View.
            if let Some((paint, _)) = a.paint_view(r).project(*world) {
                assert!((paint - glam::dvec2(p.x.into(), p.y.into())).length() < 0.01);
            } else {
                assert_eq!(projection, Projection::Orthographic, "behind its eye");
            }
            let uv = crate::uv_tool_forms::view_frame(&a.camera, r).matrix * world.extend(1.);
            let up = f64::from(r.center().y - p.y) / f64::from(r.height()) * 2.;
            assert!((uv.y / uv.w - up).abs() < 1e-3, "{projection:?}");
        }
    }
}

#[test]
fn a_click_picks_what_is_drawn_under_it_while_zoomed() {
    let (mut a, _) = app();
    let r = rect();
    let surface = a.pick_surface();
    // A spot on the box, seen from the camera.
    let at = (0..60)
        .flat_map(|x| (0..40).map(move |y| r.min + vec2(x as f32, y as f32) * 15.))
        .find(|&p| surface.pick(&a.camera, p, r).is_some())
        .expect("the camera sees the box");
    let (item, face, depth) = surface.pick(&a.camera, at, r).unwrap();
    let (o, d) = a.camera.ray(at, r);
    let spot = o + d * depth;
    for _ in 0..4 {
        a.zoom_step(true);
    }
    a.navigate_from(NavigationKind::Pan, r.center(), at, r);
    let (now, _) = a.camera.project(spot, r).unwrap();
    assert!((now - at).length() > 20., "it moved: {now:?} {at:?}");
    let hit = surface.pick(&a.camera, now, r).unwrap();
    assert_eq!((hit.0, hit.1), (item, face));
    assert!((hit.2 - depth).abs() < 1e-2);
}

/// Meshes the zoomed view shows part of aren't left undrawn, those it
/// slid out of the view are.
#[test]
fn nothing_shown_is_left_out_by_the_view_tests() {
    let (mut a, _) = app();
    let r = rect();
    a.zoom_step(true);
    a.zoom_step(true);
    a.navigate_from(NavigationKind::Pan, r.min, r.min + vec2(150., 90.), r);
    let u = crate::gpu_scene::camera_uniform(&a.camera, r, false);
    let test = crate::gpu_scene::ViewTest::new(&u, glam::Mat4::IDENTITY).unwrap();
    let (eye, right, up, forward) = a.camera.basis();
    let (mut kept, mut dropped) = (0, 0);
    for i in -40..=40 {
        for j in -40..=40 {
            let p = eye + forward * 4. + (right * f64::from(i) + up * f64::from(j)) * 0.05;
            let (at, _) = a.camera.project(p, r).unwrap();
            let out = test.out_of_view(p.as_vec3().to_array(), 0.001);
            if r.contains(at) {
                assert!(!out, "{at:?} is shown");
                kept += 1;
            } else if !r.expand(120.).contains(at) {
                assert!(out, "{at:?} is far outside");
                dropped += 1;
            }
        }
    }
    assert!(kept > 0 && dropped > 0);
}

#[test]
fn it_stays_on_while_the_time_changes_and_the_camera_is_animated() {
    let (mut a, id) = app();
    a.zoom_step(true);
    a.zoom_step(true);
    let picture = a.camera_view_picture(rect()).unwrap();
    let mut moved = a.editor.scene.item(id).unwrap().transform.clone();
    moved.translation += dvec3(1., 0., 0.);
    a.editor.scene.item_mut(id).unwrap().transform = moved;
    a.editor
        .set_current_time(operandi_core::time_tick::Tick(1), false)
        .unwrap();
    a.sync_camera_view(rect());
    assert_eq!(percent(&a), 400.);
    assert_eq!(a.camera_view_picture(rect()).unwrap(), picture);
    let eye = item_frame(&a.editor.scene, id).unwrap().position;
    assert!((a.camera.basis().0 - eye).length() < 1e-9, "it follows");
}

#[test]
fn off_shows_the_whole_picture_and_on_goes_back_to_the_spot() {
    let (mut a, _) = app();
    let whole = a.camera_view_picture(rect()).unwrap();
    let lens = a.camera.lens;
    a.wheel_zoom(Some(rect().center() + vec2(60., 10.)), 240., rect());
    let shown = a.camera_view_picture(rect()).unwrap();
    a.execute(&format!("{COMMAND} false"));
    assert_eq!(a.camera_view_picture(rect()).unwrap(), whole);
    assert!((a.camera.lens - lens).abs() < 1e-12);
    assert_eq!(a.pan_zoom_badge(), None);
    a.execute(&format!("{COMMAND} value:true"));
    assert_eq!(a.camera_view_picture(rect()).unwrap(), shown);
    a.execute(RESET);
    assert!(a.camera.pans_in_2d(), "still on");
    assert_eq!(a.pan_zoom_badge().unwrap(), "2D 100%");
    assert_eq!(a.camera_view_picture(rect()).unwrap(), whole);
    a.execute(&format!("{COMMAND} maybe"));
    assert!(a.status.starts_with("Use "), "{}", a.status);
}

/// Frame first shows the whole picture; again, it frames as ever.
#[test]
fn frame_shows_the_whole_picture_first() {
    let (mut a, id) = app();
    // The camera backs off, so that framing has something to do.
    a.execute(COMMAND);
    a.camera.distance *= 1.5;
    a.sync_camera_view(rect());
    std::thread::sleep(SETTLE);
    a.sync_camera_view(rect());
    a.execute(COMMAND);
    a.zoom_step(true);
    let before = untouched(&a, id);
    a.frame(false);
    same(&a, id, &before);
    assert_eq!(percent(&a), 100.);
    a.frame(false);
    assert_eq!(a.editor.history.undo.len(), before.1 + 1, "framed");
}

#[test]
fn another_camera_and_leaving_the_view_start_afresh() {
    let (mut a, first) = app();
    a.zoom_step(true);
    a.add_item(AddItemKind::Camera);
    let second = a.editor.scene.selection.item.unwrap();
    a.look_through(second).unwrap();
    a.sync_camera_view(rect());
    assert!(!a.camera.pans_in_2d());
    a.look_through(first).unwrap();
    a.sync_camera_view(rect());
    let lens = a.camera.lens;
    a.execute(COMMAND);
    a.zoom_step(true);
    assert!((a.camera.lens - 2. * lens).abs() < 1e-9);
    a.leave_camera_view();
    assert_eq!(a.camera.pan_zoom, Default::default());
    assert_eq!(a.camera.lens, crate::camera::DEFAULT_LENS);
    a.execute(COMMAND);
    assert_eq!(a.status, "2D Pan/Zoom needs a Camera view");
}

#[test]
fn a_locked_camera_can_be_looked_at_closely() {
    let (mut a, id) = app();
    a.editor.scene.item_mut(id).unwrap().common.assembly.lock =
        operandi_core::item_common::Choice::Yes;
    let before = untouched(&a, id);
    wheel(&mut a, rect().center());
    assert!(percent(&a) > 100.);
    same(&a, id, &before);
}

/// The window itself: the wheel over the view, the badge and the next
/// frames.
#[test]
fn the_wheel_over_a_drawn_camera_view_zooms_the_picture() {
    let (mut a, id) = app();
    let ctx = Context::default();
    for _ in 0..3 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    let at = a.viewport_rect.center();
    let before = untouched(&a, id);
    let wheel = Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0., 80.),
        modifiers: Modifiers::NONE,
    };
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(&mut a, &ctx, SIZE, vec![wheel]);
    for _ in 0..12 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    std::thread::sleep(SETTLE);
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(percent(&a) > 100., "{}", percent(&a));
    same(&a, id, &before);
}

/// A playblast records the camera's whole picture; the zoom is back after.
#[test]
fn a_playblast_ignores_it_and_gives_it_back() {
    let (mut a, _) = app();
    let ctx = Context::default();
    for _ in 0..3 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    let whole = a.camera_view_picture(a.viewport_rect).unwrap();
    a.zoom_step(true);
    let zoomed = a.camera_view_picture(a.viewport_rect).unwrap();
    assert_ne!(zoomed, whole);
    let dir = std::env::temp_dir().join(format!("operandi-pb-2d-{}", std::process::id()));
    a.execute(&format!(
        "operandi.view.playblast start:0 end:1 format:images open:false folder:{{{}}}",
        dir.display()
    ));
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(a.playblasting(), "{}", a.status);
    assert_eq!(a.camera_view_picture(a.viewport_rect).unwrap(), whole);
    a.execute("operandi.render.cancelRange");
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(!a.playblasting());
    assert_eq!(a.camera_view_picture(a.viewport_rect).unwrap(), zoomed);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The drawn camera view (a box, a volume and a Background Image of
/// coloured blocks), zoomed in by `steps` and slid by `pan`; where the
/// whole picture sits in it, in pixels from its corner.
fn drawn(steps: usize, pan: Vec2) -> Option<(image::RgbaImage, Rect)> {
    let state = crate::performance_tests::headless_gpu()?;
    let ctx = Context::default();
    theme::install(&ctx);
    let (mut a, id) = app();
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    let path = std::env::temp_dir().join(format!("operandi-2d-{}-{steps}.png", std::process::id()));
    image::RgbaImage::from_fn(8, 6, |x, y| {
        let on = |bit: u32| if (x + 3 * y) & bit == 0 { 40 } else { 220 };
        image::Rgba([on(1), on(2), on(4), 255])
    })
    .save(&path)
    .unwrap();
    a.camera_background_chosen(id, path.clone());
    a.run(Command::AddItem(AddItemKind::Volume));
    let volume = a.editor.scene.selection.item.unwrap();
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/volumes/sphere.vdb"
    );
    let target = operandi_core::channels::Target::Item(volume);
    operandi_core::channels::set(&mut a.editor, target, "vdbFile", file).unwrap();
    a.editor
        .scene
        .item_mut(volume)
        .unwrap()
        .transform
        .translation = dvec3(1.2, 0.3, 0.);
    let key = a.editor.scene.item(volume).unwrap().volume.clone().unwrap();
    a.volumes.get_blocking(&key.source_key());
    a.editor.scene.selection.item = None;
    // The grid's spacing follows the zoom, so it can't look the same.
    a.display.settings.drawing.grid = false;
    a.display.settings.drawing.grid_axes = false;
    for _ in 0..3 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    for _ in 0..steps {
        a.zoom_step(true);
    }
    let c = a.viewport_rect.center();
    a.navigate_from(NavigationKind::Pan, c, c + pan, a.viewport_rect);
    for _ in 0..3 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    let _ = std::fs::remove_file(path);
    let views = a.viewport_gpu.as_ref().unwrap().read_views();
    let (_, [w, h], rgba) = views.into_iter().max_by_key(|(_, [w, h], _)| w * h)?;
    let r = a.viewport_rect;
    let picture = a
        .camera_view_picture(r)
        .unwrap()
        .translate(-r.min.to_vec2());
    let scale = w as f32 / r.width();
    let picture = Rect::from_min_max(
        (picture.min.to_vec2() * scale).to_pos2(),
        (picture.max.to_vec2() * scale).to_pos2(),
    );
    Some((image::RgbaImage::from_raw(w, h, rgba)?, picture))
}

/// The zoomed picture is the unzoomed one, enlarged: mesh, volume and
/// Background Image alike.
#[test]
fn the_zoomed_picture_is_the_same_picture_enlarged() {
    let Some((whole, from)) = drawn(0, Vec2::ZERO) else {
        eprintln!("skipped: no graphics device");
        return;
    };
    let (zoomed, to) = drawn(2, vec2(-160., 90.)).unwrap();
    assert!((to.width() / from.width() - 4.).abs() < 0.01);
    let (mut off, mut seen) = (0, 0);
    for y in (2..zoomed.height() - 2).step_by(5) {
        for x in (2..zoomed.width() - 2).step_by(5) {
            let share = (pos2(x as f32 + 0.5, y as f32 + 0.5) - to.min) / to.size();
            let at = from.min + share * from.size();
            if !Rect::from_min_size(
                Pos2::ZERO,
                vec2(whole.width() as f32, whole.height() as f32),
            )
            .shrink(2.)
            .contains(at)
            {
                continue;
            }
            seen += 1;
            // Near an edge, one of the unzoomed neighbours has the colour.
            let p = zoomed.get_pixel(x, y).0;
            let close = (-1..=1).any(|dy| {
                (-1..=1).any(|dx| {
                    let q = whole
                        .get_pixel((at.x as i32 + dx) as u32, (at.y as i32 + dy) as u32)
                        .0;
                    p.iter().zip(q).all(|(a, b)| a.abs_diff(b) <= 16)
                })
            });
            off += usize::from(!close);
        }
    }
    assert!(seen > 5000, "{seen}");
    // Wires keep their width on screen, so a few points differ.
    assert!(off * 50 < seen, "{off} of {seen} points differ");
}

#[test]
fn the_grid_stays_under_the_model() {
    let (mut a, _) = app();
    for _ in 0..6 {
        wheel(&mut a, rect().center() + vec2(150., 90.));
    }
    let slid = a.camera.view_shift();
    assert!(slid.x.abs() > 0.1 && slid.y.abs() > 0.1, "{slid}");
    // Well under the eye, which this camera has at ground level.
    let eye = a.camera.basis().0;
    assert!(eye.y.abs() < 1e-6, "{eye}");
    let center = DVec3::new(0., -2., 0.);
    let display = crate::grid::Display {
        plane: 0,
        turn: None,
        center,
        axes: crate::grid::Axes::Hidden,
        workplane: false,
        visible: true,
        opacity: 1.,
        zero_axes: false,
        fade: true,
    };
    let grid = crate::grid::PlaneGrid::new(&a.camera, rect(), display, 2.);
    let mut checked = 0;
    for at in [vec2(100., 80.), vec2(450., 300.), vec2(800., 560.)] {
        let mesh = a.camera.plane_point(rect().min + at, rect(), 0, center);
        let Some(mesh) = mesh else { continue };
        let hit =
            super::viewport_center_tests::grid_shader_hit(&a.camera, &grid.data, at.to_pos2(), 2.)
                .expect("the grid hits the ground where the pointer does");
        let off = (hit - mesh).length();
        assert!(off < 1e-3 * (1. + mesh.length()), "{at}: {hit} vs {mesh}");
        checked += 1;
    }
    assert!(checked > 0);
}
