//! Python scripting in the app: the console and menu entries always show
//! (no switch since 2026-11-30); scripts run between frames through the
//! typed-line path, as one undo step, with their output and errors in the
//! Script Console.
use crate::python_ui::Line;
use crate::tests::{box_app, draw};
use crate::*;

const SIZE: egui::Vec2 = egui::vec2(1400., 900.);

fn frames(a: &mut Operandi, ctx: &Context, n: usize) {
    for _ in 0..n {
        let _ = draw(a, ctx, SIZE, vec![]);
    }
}

fn system_lines(a: &Operandi, ctx: &Context) -> Vec<String> {
    let model = a.menu_model(ctx);
    let Some(system) = model.iter().find(|m| m.title == "System") else {
        return Vec::new();
    };
    system
        .entries
        .iter()
        .filter_map(|e| match e {
            crate::app_menu::Entry::Item(crate::app_menu::Item {
                action: crate::app_menu::Action::Line(n),
                ..
            }) => crate::app_menu::action_line(*n),
            _ => None,
        })
        .collect()
}

#[test]
fn the_console_and_menu_entries_always_show() {
    let ctx = Context::default();
    let mut a = box_app();
    let lines = system_lines(&a, &ctx);
    assert!(
        lines.iter().any(|l| l == "operandi.python.console"),
        "{lines:?}"
    );
    assert!(lines.iter().any(|l| l == "operandi.python.runScript"));
    a.execute("operandi.python.console");
    assert!(a.python.open);
    a.python
        .log
        .push(Line::Error("Traceback: a red line".into()));
    a.python.log.push(Line::Output("an output line".into()));
    frames(&mut a, &ctx, 2);
    // The console keeps its place like other floating windows (UIC-183).
    assert!(a.palettes.places.contains_key("scriptConsole"));
    assert!(a.scripts_folder().ends_with("Scripts"));
}

/// One Python thread runs one script at a time; these tests take turns.
#[cfg(feature = "python")]
pub(crate) static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Runs a script from the command line and draws frames until it ends.
#[cfg(feature = "python")]
pub(crate) fn run_script(a: &mut Operandi, ctx: &Context, code: &str) -> operandi_python::Outcome {
    a.python.last = None;
    a.execute(&format!("operandi.python.run code:{{{code}}}"));
    for _ in 0..500 {
        frames(a, ctx, 1);
        if let Some(o) = a.python.last.take() {
            return o;
        }
    }
    panic!("the script didn't finish: {} {:?}", a.status, a.python.log);
}

#[cfg(feature = "python")]
#[test]
fn a_script_runs_typed_lines_as_one_undo_step() {
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    let ctx = Context::default();
    let mut a = box_app();
    a.run(Command::Mode(Mode::Item));
    let id = a.editor.scene.active().unwrap().id;
    let before = a.editor.history.undo.len();
    let out = run_script(
        &mut a,
        &ctx,
        &format!(
            "import operandi\nfor y in (1, 2, 3):\n    operandi.set_channel({id}, 'pos.Y', y)\nprint(operandi.run('no.such.thing', check=False))"
        ),
    );
    assert!(out.ok, "{:?}", out.error);
    assert_eq!(out.output, "False\n");
    assert_eq!(a.editor.scene.item(id).unwrap().transform.translation.y, 3.);
    assert_eq!(
        a.editor.history.undo.len(),
        before + 1,
        "one step (UIC-227)"
    );
    a.execute("app.undo");
    assert_eq!(a.editor.scene.item(id).unwrap().transform.translation.y, 0.);
}

#[cfg(feature = "python")]
#[test]
fn a_script_error_shows_in_the_console_and_the_app_carries_on() {
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    let ctx = Context::default();
    let mut a = box_app();
    let scene = a.editor.scene.clone();
    let out = run_script(&mut a, &ctx, "print('hi')\nraise ValueError('nope')");
    assert!(!out.ok);
    assert!(
        a.python
            .log
            .iter()
            .any(|l| matches!(l, Line::Error(t) if t.contains("ValueError: nope")))
    );
    assert!(a.status.starts_with("Script failed"), "{}", a.status);
    assert_eq!(a.editor.scene, scene);
    // A script can't start another one.
    let out = run_script(
        &mut a,
        &ctx,
        "import operandi\noperandi.run('operandi.python.run code:{1}')",
    );
    assert!(
        out.error
            .is_some_and(|t| t.contains("can't start another script"))
    );
    let out = run_script(&mut a, &ctx, "print(6 * 7)");
    assert_eq!(out.output, "42\n");
}

/// With USD in the build, the USD bridge carries a static Python of its
/// own and exports its symbols. Python must still start as ours: the
/// interpreter that runs finds the standard library of its own version
/// (2026-11-26: the app's calls bound to the bridge's Python, which looked
/// for its library under our Python's home and failed with "Failed to
/// import encodings module"; operandi-usd/build.rs links ours first).
#[cfg(all(feature = "python", feature = "usd"))]
#[test]
fn python_starts_as_our_own_beside_the_usd_bridge() {
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    let ctx = Context::default();
    let mut a = box_app();
    let out = run_script(
        &mut a,
        &ctx,
        "import os, sys, encodings\nv = sys.version_info\nlib = os.path.join(sys.base_prefix, 'lib', f'python{v.major}.{v.minor}', 'encodings')\nprint(os.path.dirname(encodings.__file__) == lib or os.path.dirname(encodings.__file__))",
    );
    assert!(out.ok, "{:?}", out.error);
    assert_eq!(out.output, "True\n");
}

/// Gaps from a scripted scene (#1960, #1963, #1965): a dict argument
/// reaches the command whole, keys_set writes many keys, mesh_set's
/// material tags get their Materials and material_set is a script call.
#[cfg(feature = "python")]
#[test]
fn scripts_pass_dicts_write_many_keys_and_make_materials() {
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    let ctx = Context::default();
    let mut a = box_app();
    a.run(Command::Mode(Mode::Item));
    let cube = a.editor.scene.active().unwrap().id;
    let before = a.editor.history.undo.len();
    let code = format!(
        "import operandi
cloud = operandi.create_item('mesh', name='Points')
operandi.mesh_set([(0, 0, 0), (2, 0, 0)], [], item=cloud)
rep = operandi.create_item('replicator')
operandi.run('operandi.replicator.set', item=rep, settings=dict(point_source=cloud, prototype={cube}, seed=5))
operandi.run('operandi.replicator.set', item=rep, merge=True, settings=dict(time=dict(offset=1.5)))
r = operandi.item_get(rep)['replicator']
print(r['prototype'], r['seed'], r['time']['offset'])
print(operandi.keys_set({cube}, dict([('pos.Y', [(0, 0), (6, 1), (12, 0.5)])]), slope='linear'))
operandi.mesh_set([(0, 0, 0), (1, 0, 0), (1, 1, 0)], [[0, 1, 2]], item=cloud, materials=['Sichtbeton'])
operandi.material_set('Sichtbeton', roughness=0.7)
print(round(operandi.material_get('Sichtbeton')['channels']['roughness'], 3))"
    );
    let out = run_script(&mut a, &ctx, &code);
    assert!(out.ok, "{:?}", out.error);
    assert_eq!(out.output, format!("{cube} 5 1.5\n3\n0.7\n"));
    assert_eq!(a.editor.history.undo.len(), before + 1, "one step");
    let keys = a
        .editor
        .scene
        .animation
        .channels
        .get(&operandi_core::animation::ChannelKey::new(cube, "pos.Y"))
        .map_or(0, |c| c.curve.keys.len());
    assert_eq!(keys, 3);
}

/// A face kit's script (reported 2026-12-30): it loads numbered frames,
/// puts them on a layer by the path of the first one, and sets their speed
/// by the id the layer answers. The layer got a second, still image of
/// frame 0, and nothing said that the last line had failed.
#[cfg(feature = "python")]
#[test]
fn a_kit_puts_an_image_sequence_on_a_layer_and_sets_its_speed() {
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    let dir = std::env::temp_dir().join(format!("operandi-kit-frames-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for n in 0..3 {
        image::RgbImage::from_pixel(4, 2, image::Rgb([n * 80, 0, 0]))
            .save(dir.join(format!("frame_{n:04}.png")))
            .unwrap();
    }
    let first = dir.join("frame_0000.png").display().to_string();
    let ctx = Context::default();
    let mut a = box_app();
    let code = format!(
        "import operandi as O
first = r'{first}'
loaded = O.run('operandi.clip.addSequence', filename=first)
O.material_set('gnmVideo', roughness=0.5)
layer = O.shader_layer_add('image_map', material='gnmVideo', image=first, effect='Diffuse Color')['layer']
image = O.shader_tree_get(layer)['image']
O.run('operandi.clip.sequence', image=str(image), speed=0.4, end='hold')
print(loaded == dict(id=image, name='frame_[####]'))
rows = O.query('image.list')['images']
print([(r['id'] == image, r['name'], r['width'], r['height'], r['sequence']) for r in rows])
for bad in (dict(image='99', speed=2), dict(image=str(image), end='sideways')):
    try:
        O.run('operandi.clip.sequence', **bad)
    except O.CommandError as e:
        print(e)
for name in ('rename', 'delete', 'replace'):
    print(O.run('operandi.clip.' + name, image='99', name='x', filename=first, check=False))
print(O.run('clip.reload', image='99', check=False), O.run('clip.reload', image=str(image)))
print(O.run('clip.addStill', filename=first + '.gone', check=False))
still = O.run('clip.addStill', filename=first)
print(still['id'] != image, still['name'])"
    );
    let out = run_script(&mut a, &ctx, &code);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(out.ok, "{:?}", out.error);
    assert_eq!(
        out.output,
        "True
[(True, 'frame_[####]', 4, 2, True)]
No scene image 99
end takes hold, repeat or mirror
False
False
False
False True
False
True frame_0000
"
    );
    let sequence = a.editor.scene.images[0].sequence.as_ref().unwrap();
    assert_eq!(sequence.settings.fps_multiplier, 0.4);
}
