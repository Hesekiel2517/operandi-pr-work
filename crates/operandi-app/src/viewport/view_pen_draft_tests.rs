//! How the Pen's points look while they are being placed.
use crate::tests::{draw, pointer};
use crate::*;

const SIZE: egui::Vec2 = vec2(1440., 900.);
const POINTS: [DVec3; 3] = [
    DVec3::new(-1., -1., 0.),
    DVec3::new(1., -1., 0.),
    DVec3::new(1., 1., 0.),
];

/// A Pen session of `output` type with [`POINTS`] clicked in the view.
fn pen(output: PenType) -> (Operandi, Context) {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.camera.view = View::Front;
    a.execute("tool.set prim.pen on");
    let mut options = a.editor.session.pen_draft.as_ref().unwrap().options();
    options.output = output;
    assert!(a.run_ok(Command::PenOptions(options)), "{}", a.status);
    let ctx = Context::default();
    theme::install(&ctx);
    draw(&mut a, &ctx, SIZE, vec![]);
    for p in POINTS {
        click(&mut a, &ctx, p);
    }
    (a, ctx)
}

fn click(a: &mut Operandi, ctx: &Context, p: DVec3) {
    let at = a.camera.project(p, a.viewport_rect).unwrap().0;
    let events = [true, false].map(|down| pointer(at, down, Modifiers::NONE));
    draw(a, ctx, SIZE, events.to_vec());
}

/// Which of [`POINTS`] are painted filled in the active colour; the others
/// must be hollow, in the idle handle colour.
fn filled(a: &mut Operandi, ctx: &Context) -> Vec<usize> {
    let shapes = draw(a, ctx, SIZE, vec![]).shapes;
    let circle_at = |p: DVec3| {
        let at = a.camera.project(p, a.viewport_rect).unwrap().0;
        shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Circle(c) if c.center.distance(at) < 0.5 => Some(*c),
                _ => None,
            })
            .expect("the point is drawn")
    };
    (0..POINTS.len())
        .filter(|&i| {
            let c = circle_at(POINTS[i]);
            let active = c.fill == theme::viewport::handle_active();
            if !active {
                assert_eq!(c.fill, Color32::TRANSPARENT, "point {i} is hollow");
                assert_eq!(c.stroke.color, theme::viewport::handle());
            }
            active
        })
        .collect()
}

/// #3067: the current point stands out from the others, as in the curve
/// tools: the last one placed, then the one clicked.
#[test]
fn the_pens_current_point_is_the_only_filled_one() {
    for output in [PenType::Polyline, PenType::Polygon, PenType::Vertices] {
        let (mut a, ctx) = pen(output);
        assert_eq!(filled(&mut a, &ctx), [2], "{output:?}: the last placed");
        click(&mut a, &ctx, POINTS[1]);
        assert_eq!(filled(&mut a, &ctx), [1], "{output:?}: the one clicked");
        let draft = a.editor.session.pen_draft.as_ref().unwrap();
        assert_eq!(draft.points().len(), POINTS.len(), "no point added");
    }
}
