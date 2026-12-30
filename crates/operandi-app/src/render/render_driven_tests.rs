//! A render takes its camera and its lights where the rig has them now
//! (#2952), as it does its meshes.
use crate::tests::{box_app, draw};
use crate::*;
use operandi_core::camera_light::LightKind;
use operandi_core::item_list::AddItemKind;
use operandi_cycles::{SceneLight, View};
use std::sync::Mutex;

/// The view and the lights the last stand-in render got.
static SEEN: Mutex<Option<(View, Vec<SceneLight>)>> = Mutex::new(None);
/// One render at a time: `SEEN` is shared.
static TURN: Mutex<()> = Mutex::new(());

const SIZE: Vec2 = Vec2::new(800., 600.);
/// Where the driving item is.
const DRIVEN_X: f64 = 3.;

/// One way of moving the camera without touching its own channels.
type Drive = fn(&mut Rig);

struct Rig {
    a: Operandi,
    ctx: egui::Context,
    camera: u64,
    light: u64,
    /// The item that drives the others.
    lead: u64,
}

fn add(a: &mut Operandi, kind: AddItemKind) -> u64 {
    a.run(Command::AddItem(kind));
    a.editor.scene.items.last().unwrap().id
}

fn line(a: &mut Operandi, text: &str) {
    operandi_core::command_line::run_line(&mut a.editor, text)
        .expect("headless")
        .unwrap_or_else(|e| panic!("{text}: {e}"));
}

/// A box, a camera, a light and a driving locator at `DRIVEN_X`.
fn rig() -> Rig {
    let mut a = box_app();
    let ctx = egui::Context::default();
    draw(&mut a, &ctx, SIZE, vec![]);
    let lead = add(&mut a, AddItemKind::Locator);
    a.editor
        .scene
        .item_mut(lead)
        .unwrap()
        .transform
        .translation
        .x = DRIVEN_X;
    let light = add(&mut a, AddItemKind::Light(LightKind::Point));
    let camera = add(&mut a, AddItemKind::Camera);
    a.editor.scene.render_camera = Some(camera);
    let folder = std::env::temp_dir().join(format!("operandi-driven-{}", std::process::id()));
    a.render.set_renderer(
        |_, settings, _, _| {
            let lights = settings.lights.clone().unwrap_or_default();
            *SEEN.lock().unwrap() = Some((settings.view, lights));
            Err("looked at the camera and the lights".into())
        },
        folder,
    );
    Rig {
        a,
        ctx,
        camera,
        light,
        lead,
    }
}

impl Rig {
    /// Renders, and gives the view and the lights the renderer got.
    fn rendered(&mut self) -> (View, Vec<SceneLight>) {
        *SEEN.lock().unwrap() = None;
        self.a.execute("render");
        assert!(self.a.render.busy(), "{}", self.a.status);
        while self.a.render.busy() {
            std::thread::sleep(std::time::Duration::from_millis(5));
            self.a.poll_render(&self.ctx);
        }
        SEEN.lock().unwrap().take().expect("a render")
    }

    /// Drives `channel` of `item` by the lead's X with a link.
    fn link(&mut self, item: u64, channel: &str) {
        let lead = self.lead;
        let text = format!("operandi.rig.linkAdd driven:{item}:{channel} driver:{lead}:pos.X");
        line(&mut self.a, &text);
    }

    /// Puts `item` under a new locator that a link moves.
    fn under_a_linked_parent(&mut self, item: u64) {
        let parent = add(&mut self.a, AddItemKind::Locator);
        self.link(parent, "pos.X");
        self.a.editor.scene.item_mut(item).unwrap().parent = Some(parent);
    }
}

#[test]
fn a_render_looks_from_where_the_rig_has_the_camera() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let ways: [(&str, Drive); 4] = [
        ("a link", |r| r.link(r.camera, "pos.X")),
        ("an expression", |r| {
            let (camera, lead) = (r.camera, r.lead);
            line(
                &mut r.a,
                &format!(
                    "operandi.rig.modifierAdd kind:expression item:0 expr:{{lead}} \
                     inputs:lead={lead}:pos.X output:{camera}:pos.X"
                ),
            );
        }),
        ("a linked parent", |r| r.under_a_linked_parent(r.camera)),
        ("a position constraint", |r| {
            let (camera, lead) = (r.camera, r.lead);
            let text =
                format!("operandi.rig.constrain kind:position items:{camera} targets:{lead}");
            line(&mut r.a, &text);
        }),
    ];
    for (what, drive) in ways {
        let mut r = rig();
        r.a.editor
            .scene
            .item_mut(r.camera)
            .unwrap()
            .transform
            .translation
            .x = 0.;
        assert!(r.rendered().0.position.x.abs() < 1e-6, "{what}: undriven");
        drive(&mut r);
        let before = r.a.editor.scene.clone();
        let x = r.rendered().0.position.x;
        assert!((x - DRIVEN_X).abs() < 1e-6, "{what}: {x}");
        assert!(r.a.editor.scene == before, "{what}: the scene stays");
        // The Preview window looks from there too.
        let view = r.a.preview_request().expect("a preview").view;
        assert!((view.position.x - DRIVEN_X).abs() < 1e-6, "{what}: Preview");
    }
}

#[test]
fn a_render_uses_the_cameras_driven_lens() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = rig();
    let focal = |r: &mut Rig, x: f64| {
        r.a.editor
            .scene
            .item_mut(r.lead)
            .unwrap()
            .transform
            .translation
            .x = x;
        r.rendered().0.half_height_tan
    };
    r.link(r.camera, "focalLength");
    let (wide, long) = (focal(&mut r, 0.05), focal(&mut r, 0.1));
    assert!((wide / long - 2.).abs() < 1e-6, "{wide} {long}");
}

#[test]
fn a_render_uses_lights_as_the_rig_has_them() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let lit = |r: &mut Rig| {
        let lights = r.rendered().1;
        assert_eq!(lights.len(), 1);
        lights[0].clone()
    };
    let only_this_light = |r: &mut Rig| {
        let keep = r.light;
        let others = r.a.editor.scene.items.iter_mut();
        for item in others.filter(|i| i.light.is_some() && i.id != keep) {
            item.visible = false;
        }
    };
    let mut r = rig();
    only_this_light(&mut r);
    r.link(r.light, "pos.X");
    assert!((lit(&mut r).position.x - DRIVEN_X).abs() < 1e-6);

    let mut r = rig();
    only_this_light(&mut r);
    r.a.editor
        .scene
        .item_mut(r.light)
        .unwrap()
        .transform
        .translation
        .x = 0.;
    r.under_a_linked_parent(r.light);
    assert!((lit(&mut r).position.x - DRIVEN_X).abs() < 1e-6, "parent");

    let mut r = rig();
    only_this_light(&mut r);
    r.link(r.light, "intensity");
    let one = lit(&mut r).strength[0];
    r.a.editor
        .scene
        .item_mut(r.lead)
        .unwrap()
        .transform
        .translation
        .x = 2. * DRIVEN_X;
    let two = lit(&mut r).strength[0];
    assert!(one > 0. && (two / one - 2.).abs() < 1e-4, "{one} {two}");
}
