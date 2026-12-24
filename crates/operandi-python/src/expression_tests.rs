//! Python Expressions (operandi-core rig_python.rs) on the embedded
//! interpreter: a script drives a channel from its inputs, the approval
//! gate, errors, `state` springing behind a keyed item (played, scrubbed
//! back, jumped), `history`, and a look back that meets a stateful
//! expression without posing again from inside itself.
use super::*;
use operandi_core::animation::{self, AnimChannel, ChannelKey};
use operandi_core::evaluate::Purpose;
use operandi_core::meshop_python::trust_token;
use operandi_core::rig_python;
use std::sync::Mutex;

/// State lives in one store per process keyed by item and piece id, and
/// every test's editor numbers them the same: these tests take turns.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn lock() -> std::sync::MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner())
}

fn line(e: &mut Editor, text: &str) -> Result<Option<String>, String> {
    operandi_core::command_line::run_line(e, text).expect("headless")
}

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = line(e, text) {
        panic!("{text}: {err}");
    }
}

fn item(e: &mut Editor, name: &str) -> u64 {
    e.scene.new_mesh().unwrap();
    let id = e.scene.items.last().unwrap().id;
    e.scene.item_mut(id).unwrap().name = name.into();
    id
}

fn key(e: &mut Editor, item: u64, name: &str, keys: &[(i64, f64)]) {
    let key = ChannelKey::new(item, name);
    let mut channel = AnimChannel {
        rest: animation::read(&e.scene, &key).unwrap(),
        curve: Default::default(),
    };
    for &(frame, value) in keys {
        channel.curve.set(e.scene.time.rate.tick_of(frame), value);
    }
    e.scene.animation.channels.insert(key, channel);
}

fn newest_piece(e: &Editor) -> u64 {
    e.scene.animation.rig.pieces.last().unwrap().id
}

/// Adds a Python Expression driving `output` with `inputs`, approved.
fn add(e: &mut Editor, output: &str, inputs: &str, code: &str) -> u64 {
    install_meshop_engine();
    let mut a = serde_json::json!({ "output": output, "code": code, "trust": trust_token(code) });
    if !inputs.is_empty() {
        a["inputs"] = inputs.into();
    }
    let args = a.as_object().unwrap().clone();
    operandi_core::command_exec::run(e, "operandi.rig.pythonAdd", &args).expect("pythonAdd");
    newest_piece(e)
}

fn shown(e: &mut Editor, item: u64, channel: &str, frame: i64) -> f64 {
    ok(e, &format!("operandi.time.set frame:{frame}"));
    let s = e.evaluated(Purpose::Final);
    animation::read(&s, &ChannelKey::new(item, channel)).unwrap()
}

#[test]
fn a_script_drives_its_output_from_its_inputs_and_the_time() {
    let _one = lock();
    let mut e = Editor::default();
    let a = item(&mut e, "A");
    let b = item(&mut e, "B");
    key(&mut e, a, "pos.X", &[(0, 0.), (10, 2.)]);
    let code =
        "# inputs: x\n\ndef run(inputs):\n    return remap(inputs['x'], 0, 10, 0, 2) + frame * 0\n";
    let piece = add(&mut e, &format!("{b}:pos.Y"), &format!("x={a}:pos.X"), code);
    assert!((shown(&mut e, b, "pos.Y", 5) - 5.).abs() < 1e-9);
    assert!((shown(&mut e, b, "pos.Y", 10) - 10.).abs() < 1e-9);
    let last = rig_python::outcome(piece).unwrap();
    assert_eq!(last.error, None);
    assert_eq!(last.value, Some(10.));
}

#[test]
fn an_unapproved_or_failing_script_leaves_its_channel_alone() {
    let _one = lock();
    let mut e = Editor::default();
    let b = item(&mut e, "B");
    e.scene.item_mut(b).unwrap().transform.translation.y = 3.;
    let piece = add(
        &mut e,
        &format!("{b}:pos.Y"),
        "",
        "def run(inputs):\n    return 7\n",
    );
    assert_eq!(shown(&mut e, b, "pos.Y", 0), 7.);
    // New code without a token: not approved any more.
    let args = serde_json::json!({"piece": piece, "code": "def run(inputs):\n    return 8\n"});
    operandi_core::command_exec::run(&mut e, "operandi.rig.pythonSet", args.as_object().unwrap())
        .unwrap();
    assert_eq!(shown(&mut e, b, "pos.Y", 0), 3.);
    let why = rig_python::outcome(piece).unwrap().error.unwrap();
    assert!(why.contains("not approved"), "{why}");
    // A traceback names the script's line; the channel keeps its value.
    let bad = "def run(inputs):\n    x = 1\n    return x / 0\n";
    let args = serde_json::json!({"piece": piece, "code": bad, "trust": trust_token(bad)});
    operandi_core::command_exec::run(&mut e, "operandi.rig.pythonSet", args.as_object().unwrap())
        .unwrap();
    assert_eq!(shown(&mut e, b, "pos.Y", 0), 3.);
    let why = rig_python::outcome(piece).unwrap().error.unwrap();
    assert!(
        why.contains("line 3") && why.contains("ZeroDivisionError"),
        "{why}"
    );
    // The sandbox holds: no os.
    let escape = "import os\ndef run(inputs):\n    return 1\n";
    let args = serde_json::json!({"piece": piece, "code": escape, "trust": trust_token(escape)});
    operandi_core::command_exec::run(&mut e, "operandi.rig.pythonSet", args.as_object().unwrap())
        .unwrap();
    assert_eq!(shown(&mut e, b, "pos.Y", 0), 3.);
    assert!(
        rig_python::outcome(piece)
            .unwrap()
            .error
            .unwrap()
            .contains("isn't available")
    );
}

/// A spring that follows input x: state keeps its position and speed.
const SPRING: &str = "\
# inputs: x

def run(inputs):
    x = inputs['x']
    if state_reset:
        state['p'] = x
        state['v'] = 0.0
    dt = 1.0 / fps
    a = 200.0 * (x - state['p']) - 8.0 * state['v']
    state['v'] += a * dt
    state['p'] += state['v'] * dt
    return state['p'] - x
";

#[test]
fn state_springs_behind_a_keyed_item_and_scrubbing_back_is_exact() {
    let _one = lock();
    let mut e = Editor::default();
    let base = item(&mut e, "Base");
    let tip = item(&mut e, "Tip");
    // Moves for 10 frames, then stops.
    key(&mut e, base, "pos.X", &[(0, 0.), (10, 1.)]);
    let piece = add(
        &mut e,
        &format!("{tip}:rot.Z"),
        &format!("x={base}:pos.X"),
        SPRING,
    );
    let played: Vec<f64> = (0..=30).map(|f| shown(&mut e, tip, "rot.Z", f)).collect();
    // It lags while the base moves and overshoots after it stops.
    assert!(played[5] < -1e-3, "{played:?}");
    assert!(played[14..].iter().any(|v| *v > 1e-3), "{played:?}");
    // Back inside what was played: the same numbers.
    for f in [20, 12, 25] {
        assert_eq!(shown(&mut e, tip, "rot.Z", f), played[f as usize]);
        // The script window reports that frame, not the last one played.
        let last = rig_python::outcome(piece).unwrap();
        assert_eq!(last.value, Some(played[f as usize]));
    }
    assert!(crate::expression::state_stats().0 >= 30);
    // A jump past what was played starts over: at rest on the input.
    assert_eq!(shown(&mut e, tip, "rot.Z", 60), 0.);
}

#[test]
fn history_watches_an_item_over_earlier_frames() {
    let _one = lock();
    let mut e = Editor::default();
    let base = item(&mut e, "Base");
    let out = item(&mut e, "Out");
    key(&mut e, base, "pos.X", &[(0, 0.), (24, 2.)]);
    let code = "\
# history: 0.25
# watch:
#   base: item = \"Base\"

def run(inputs):
    return history.velocity('base')[0] + 1000 * (len(history.times) - 7)
";
    add(&mut e, &format!("{out}:pos.Y"), "", code);
    // 0.25 s at 24 fps: 6 frames back and now; 2 units in 1 s.
    let v = shown(&mut e, out, "pos.Y", 12);
    assert!(v > 1.0 && v < 4.0, "{v}");
}

#[test]
fn a_look_back_meets_a_stateful_expression_without_posing_again() {
    let _one = lock();
    let mut e = Editor::default();
    let base = item(&mut e, "Base");
    let tip = item(&mut e, "Tip");
    let watcher = item(&mut e, "Watcher");
    key(&mut e, base, "pos.X", &[(0, 0.), (10, 1.)]);
    add(
        &mut e,
        &format!("{tip}:rot.Z"),
        &format!("x={base}:pos.X"),
        SPRING,
    );
    // Looks back at Tip, whose rotation the spring drives.
    let code = "\
# history: 0.5
# watch:
#   bend: channel = \"Tip:rot.Z\"

def run(inputs):
    return min(history['bend'])
";
    add(&mut e, &format!("{watcher}:pos.Y"), "", code);
    let played: Vec<f64> = (0..=14).map(|f| shown(&mut e, tip, "rot.Z", f)).collect();
    let low = shown(&mut e, watcher, "pos.Y", 14);
    // The poses of earlier frames read the spring from what playing kept.
    let expect = played[2..=14].iter().copied().fold(f64::INFINITY, f64::min);
    assert!((low - expect).abs() < 1e-9, "{low} vs {expect}");
    // And they didn't overwrite it: scrubbing back is still exact.
    assert_eq!(shown(&mut e, tip, "rot.Z", 8), played[8]);
}
