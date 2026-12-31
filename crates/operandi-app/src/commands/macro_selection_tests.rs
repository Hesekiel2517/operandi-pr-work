//! Clicks, lassos, mode changes and item picks in a recording (UIC-224):
//! they come out as lines, and the replay selects the same.
use crate::tests::{box_app, draw};
use crate::*;
use operandi_core::Mesh;

const SIZE: Vec2 = vec2(1440., 900.);

type Pick = Box<dyn Fn(&mut Scene)>;

fn app() -> (Operandi, Context) {
    let mut a = box_app();
    a.camera.view = View::Front;
    a.run(Command::Mode(Mode::Polygon));
    a.run(Command::ClearSelection);
    let ctx = Context::default();
    theme::install(&ctx);
    draw(&mut a, &ctx, SIZE, vec![]);
    (a, ctx)
}

fn click(a: &mut Operandi, ctx: &Context, pos: Pos2, modifiers: Modifiers) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        let button = Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers,
        };
        draw(a, ctx, SIZE, vec![button]);
    }
    draw(a, ctx, SIZE, vec![]);
}

fn run(a: &mut Operandi, ctx: &Context, command: Command) {
    a.run(command);
    draw(a, ctx, SIZE, vec![]);
}

fn recorded(a: &Operandi) -> Vec<String> {
    a.macros.recorder.lines(&a.editor)
}

fn mesh(a: &Operandi) -> &Mesh {
    &a.editor.scene.active().unwrap().mesh
}

#[test]
fn a_click_then_a_bevel_replays_to_the_same_mesh() {
    let (mut a, ctx) = app();
    let start = a.editor.scene.clone();
    a.execute("macro.record");
    let center = a.viewport_rect.center();
    click(&mut a, &ctx, center, Modifiers::NONE);
    let face = a.editor.scene.selection.faces.to_vec();
    assert_eq!(face.len(), 1);
    assert_eq!(
        recorded(&a),
        [format!("select.element 1 polygon set {}", face[0])]
    );
    a.execute("poly.flip");
    a.execute("macro.record");
    let flipped = mesh(&a).clone();
    a.execute("app.undo");
    a.execute("app.undo");
    assert!(a.editor.scene == start);
    a.execute("macro.replayRecorded");
    assert!(*mesh(&a) == flipped, "{}", a.status);
    assert_eq!(a.editor.scene.selection.faces.to_vec(), face);
}

#[test]
fn an_empty_click_and_undo_are_followed() {
    let (mut a, ctx) = app();
    a.execute("macro.record");
    let center = a.viewport_rect.center();
    click(&mut a, &ctx, center, Modifiers::NONE);
    let one = recorded(&a);
    let corner = a.viewport_rect.right_bottom() - vec2(60., 60.);
    click(&mut a, &ctx, corner, Modifiers::NONE);
    assert!(a.editor.scene.selection.faces.is_empty());
    let both = recorded(&a);
    assert_eq!(
        both[1..],
        ["operandi.select.elements layer:1 type:polygon mode:set numbers:{}"]
    );
    run(&mut a, &ctx, Command::Undo);
    assert_eq!(recorded(&a), one);
    run(&mut a, &ctx, Command::Redo);
    assert_eq!(recorded(&a), both);
    a.execute("app.undo");
    assert_eq!(recorded(&a), one);
}

/// Every kind of change, replayed from where the recording began.
#[test]
fn modes_many_elements_and_items_replay() {
    let (mut a, ctx) = app();
    a.run(Command::DuplicateItem);
    draw(&mut a, &ctx, SIZE, vec![]);
    // The list's order doesn't count, only which mesh was made first.
    a.editor.scene.items.reverse();
    let mut ids: Vec<u64> = a.editor.scene.items.iter().map(|i| i.id).collect();
    ids.sort_unstable();
    assert!(ids.len() > 1, "{}", a.status);
    a.execute(&format!("select.item item:{} mode:set", ids[0]));
    a.editor.scene.selection.faces = vec![1].into();
    let start = a.editor.scene.clone();
    a.execute("macro.record");
    let mut picks: Vec<Pick> = vec![
        Box::new(|s| s.selection.faces = vec![1, 2, 3, 5].into()),
        Box::new(|s| s.selection.faces = vec![2, 5].into()),
        Box::new(|s| s.selection.mode = Mode::Edge),
        Box::new(|s| {
            let edges = s.active().unwrap().mesh.edges();
            s.selection.edges = vec![edges[7], edges[1], edges[2]].into();
        }),
        Box::new(|s| s.selection.mode = Mode::Vertex),
        Box::new(|s| s.selection.vertices = vec![6].into()),
        Box::new(|s| s.selection.mode = Mode::Item),
    ];
    let other = ids[1];
    picks.push(Box::new(move |s| s.toggle_item(other)));
    for pick in picks {
        pick(&mut a.editor.scene);
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    let lines = recorded(&a);
    a.execute("macro.record");
    let end = a.editor.scene.selection.clone();
    a.editor.scene = start;
    a.execute("macro.replayRecorded");
    assert!(a.editor.scene.selection == end, "{lines:#?} {}", a.status);
    assert_eq!(
        lines,
        [
            "operandi.select.elements layer:1 type:polygon mode:add numbers:{2-3 5}",
            "operandi.select.elements layer:1 type:polygon mode:set numbers:{2 5}",
            "Edges",
            "operandi.select.elements layer:1 type:edge mode:set numbers:{7 1-2}",
            "Vertices",
            "select.element 1 vertex set 6",
            "Items",
            &format!("select.item item:{other} mode:add"),
        ]
    );
}
