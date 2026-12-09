//! Locator shapes in the viewport (locator_shape_ui.rs, LS-05..LS-07).
//!
//! Acceptance criteria:
//! 1. A new Locator draws a three-line axis cross, positive halves in the
//!    axis colours, each half about 20 points on screen at any zoom.
//! 2. Display Size 2 makes each half 1 m; it doesn't scale a custom shape.
//! 3. Shape Custom on a new Locator draws a solid 1 m box and no cross
//!    (Replace); Style Add draws both; Solid off draws wire lines.
//! 4. Point draws only a dot; Group Locators get the same options.
//! 5. Align to View turns a Circle to face the view.
//! 6. A click on a solid shape's face selects the locator.
use crate::camera_light_ui::Mark;
use crate::tests::box_app;
use crate::*;
use operandi_core::item_common::ItemCommonEdit;
use operandi_core::item_extras::{ExtraEdit, WireColor};
use operandi_core::item_list::AddItemKind;
use operandi_core::locator_shape::{CustomShape, DrawShape, LocatorShape, ShapeStyle};

fn view_rect() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))
}

/// The box app seen from the top in Item mode, with a new `kind` locator
/// at the origin (unselected); returns it.
fn app(kind: AddItemKind) -> (Operandi, u64) {
    let mut a = box_app();
    a.camera.distance = 20.;
    a.display.settings.drawing.locators = true;
    a.run(Command::Mode(Mode::Item));
    a.run(Command::AddItem(kind));
    let id = a.editor.scene.selection.item.unwrap();
    a.run(Command::ClearSelection);
    (a, id)
}

fn set(a: &mut Operandi, id: u64, edit: impl FnOnce(&mut LocatorShape)) {
    let mut s = a.editor.scene.item(id).unwrap().locator_shape();
    edit(&mut s);
    a.run(Command::EditLocatorShape {
        item: id,
        shape: Box::new(s),
    });
}

fn marks(a: &Operandi, id: u64) -> Vec<Mark> {
    a.glyph_marks(a.editor.scene.item(id).unwrap(), view_rect())
        .expect("drawn")
}

fn axis_lines(marks: &[Mark]) -> Vec<[DVec3; 2]> {
    marks
        .iter()
        .filter_map(|m| match m {
            Mark::Axis(s, _) => Some(*s),
            _ => None,
        })
        .collect()
}

fn solids(marks: &[Mark]) -> Vec<Vec<DVec3>> {
    marks
        .iter()
        .filter_map(|m| match m {
            Mark::Solid { points, .. } => Some(points.clone()),
            _ => None,
        })
        .collect()
}

fn edit_draw(a: &mut Operandi, id: u64, edit: ExtraEdit) {
    a.editor
        .dispatch(Command::EditItemCommon {
            items: vec![id],
            edit: ItemCommonEdit::Extra(edit),
        })
        .unwrap();
}

fn painted_colors(a: &Operandi) -> (Vec<Color32>, Vec<Color32>) {
    let ctx = Context::default();
    let frame = ctx.run(
        egui::RawInput {
            screen_rect: Some(view_rect()),
            ..Default::default()
        },
        |ctx| {
            let painter = ctx.layer_painter(egui::LayerId::background());
            a.draw_locators(&painter, view_rect());
        },
    );
    let (mut lines, mut fills) = (Vec::new(), Vec::new());
    for shape in frame.shapes {
        match shape.shape {
            egui::Shape::LineSegment { stroke, .. } => lines.push(stroke.color),
            egui::Shape::Mesh(mesh) => fills.extend(mesh.vertices.iter().map(|v| v.color)),
            _ => {}
        }
    }
    (lines, fills)
}

#[test]
fn locator_draw_options_recolor_glyphs_and_wire_shapes() {
    for kind in [AddItemKind::Locator, AddItemKind::GroupLocator] {
        let (mut a, id) = app(kind);
        a.editor.scene.items[0].visible = false; // Exclude the box's origin cross.
        let default_glyph = painted_colors(&a).0;
        edit_draw(&mut a, id, ExtraEdit::DrawOptions(true));
        edit_draw(&mut a, id, ExtraEdit::WireColor([1., 0., 1.]));
        for custom in [false, true] {
            set(&mut a, id, |s| {
                s.draw_shape = if custom {
                    DrawShape::Custom
                } else {
                    DrawShape::Default
                };
                s.solid = false;
            });
            for (mode, color) in [
                (WireColor::Default, theme::viewport::locator()),
                (WireColor::User, Color32::MAGENTA),
                (WireColor::BackgroundLight, theme::viewport::locator()),
                (WireColor::BackgroundDark, theme::viewport::colored_wire()),
            ] {
                edit_draw(&mut a, id, ExtraEdit::Wireframe(mode));
                let (wires, fills) = painted_colors(&a);
                assert!(fills.is_empty() && !wires.is_empty());
                if !custom && mode == WireColor::Default {
                    assert_eq!(wires, default_glyph);
                } else {
                    assert!(wires.iter().all(|c| *c == color), "{kind:?} {mode:?}");
                }
            }
        }
    }
}

#[test]
fn solid_locator_fill_is_independent_and_selection_color_wins() {
    let (mut a, id) = app(AddItemKind::Locator);
    a.editor.scene.items[0].visible = false;
    set(&mut a, id, |s| {
        s.draw_shape = DrawShape::Custom;
        s.shape = CustomShape::Plane;
        s.style = ShapeStyle::Add;
        s.align = true;
    });
    let (default_wires, default_fill) = painted_colors(&a);
    assert!(!default_wires.is_empty() && !default_fill.is_empty());
    edit_draw(&mut a, id, ExtraEdit::DrawOptions(true));
    edit_draw(&mut a, id, ExtraEdit::Wireframe(WireColor::User));
    edit_draw(&mut a, id, ExtraEdit::WireColor([1., 0., 1.]));
    edit_draw(&mut a, id, ExtraEdit::FillColor([0., 1., 0.]));
    for (mode, base) in [
        (WireColor::Default, theme::viewport::solid()),
        (WireColor::User, Color32::GREEN),
        (WireColor::BackgroundLight, theme::viewport::locator()),
        (WireColor::BackgroundDark, theme::viewport::colored_wire()),
    ] {
        edit_draw(&mut a, id, ExtraEdit::Fill(mode));
        let (wires, fill) = painted_colors(&a);
        assert!(!wires.is_empty() && wires.iter().all(|c| *c == Color32::MAGENTA));
        assert_facing_fill(&fill, base);
    }
    a.run(Command::SelectItem(Some(id)));
    let (wires, fill) = painted_colors(&a);
    let accent = theme::viewport::selection();
    assert!(!wires.is_empty() && wires.iter().all(|c| *c == accent));
    assert_facing_fill(&fill, accent);
    a.run(Command::ClearSelection);
    edit_draw(&mut a, id, ExtraEdit::DrawEnable(false));
    assert_eq!(painted_colors(&a), (default_wires, default_fill));
}

fn assert_facing_fill(fill: &[Color32], base: Color32) {
    assert!(!fill.is_empty());
    for color in fill {
        // The aligned face receives full light, up to byte rounding.
        assert!(
            color
                .to_array()
                .into_iter()
                .zip(base.to_array())
                .all(|(a, b)| a.abs_diff(b) <= 1),
            "painted {color:?}, expected {base:?}",
        );
    }
}

#[test]
fn a_new_locator_draws_a_20_point_axis_cross() {
    let (mut a, id) = app(AddItemKind::Locator);
    let r = view_rect();
    let m = marks(&a, id);
    assert_eq!(m.len(), 6);
    let axes: Vec<usize> = m
        .iter()
        .filter_map(|m| match m {
            Mark::Axis(_, k) => Some(*k),
            _ => None,
        })
        .collect();
    assert_eq!(axes, [0, 1, 2]);
    // The X half's screen length stays about 20 points at two zooms.
    for distance in [20., 80.] {
        a.camera.distance = distance;
        let [p, q] = axis_lines(&marks(&a, id))[0];
        let len = a
            .camera
            .project(p, r)
            .unwrap()
            .0
            .distance(a.camera.project(q, r).unwrap().0);
        assert!((len - 20.).abs() < 0.5, "{distance}: {len}");
    }
}

#[test]
fn display_size_makes_the_cross_world_sized() {
    let (mut a, id) = app(AddItemKind::Locator);
    set(&mut a, id, |s| s.display_size = 2.);
    for [p, q] in axis_lines(&marks(&a, id)) {
        assert!((p.distance(q) - 1.).abs() < 1e-9);
    }
    // It doesn't scale a custom shape (LS-05).
    set(&mut a, id, |s| {
        s.draw_shape = DrawShape::Custom;
        s.solid = false;
    });
    let xs: Vec<f64> = marks(&a, id)
        .iter()
        .filter_map(|m| match m {
            Mark::Line([p, q]) => Some([p.x, q.x]),
            _ => None,
        })
        .flatten()
        .collect();
    let width =
        xs.iter().copied().fold(f64::MIN, f64::max) - xs.iter().copied().fold(f64::MAX, f64::min);
    assert!((width - 1.).abs() < 1e-9, "{width}");
}

#[test]
fn custom_replaces_the_cross_and_add_keeps_it() {
    let (mut a, id) = app(AddItemKind::Locator);
    set(&mut a, id, |s| s.draw_shape = DrawShape::Custom);
    let m = marks(&a, id);
    assert!(axis_lines(&m).is_empty());
    let faces = solids(&m);
    assert_eq!(faces.len(), 6);
    assert!(
        faces
            .iter()
            .flatten()
            .all(|p| (p.abs().max_element() - 0.5).abs() < 1e-9)
    );
    set(&mut a, id, |s| s.style = ShapeStyle::Add);
    let m = marks(&a, id);
    assert_eq!((axis_lines(&m).len(), solids(&m).len()), (3, 6));
    set(&mut a, id, |s| s.solid = false);
    let m = marks(&a, id);
    assert!(solids(&m).is_empty());
    assert_eq!(
        m.iter().filter(|m| matches!(m, Mark::Line(_))).count(),
        3 + 12
    );
}

#[test]
fn point_is_a_dot_and_group_locators_have_shapes_too() {
    let (mut a, id) = app(AddItemKind::GroupLocator);
    set(&mut a, id, |s| {
        s.draw_shape = DrawShape::Custom;
        s.shape = CustomShape::Point;
        s.offset = [1., 0., 0.];
    });
    assert_eq!(marks(&a, id), [Mark::Dot(DVec3::X)]);
    set(&mut a, id, |s| s.shape = CustomShape::Sphere);
    assert!(!solids(&marks(&a, id)).is_empty());
    // Back to Default: the Group Locator's own brackets.
    set(&mut a, id, |s| s.draw_shape = DrawShape::Default);
    assert_eq!(marks(&a, id).len(), 27);
}

#[test]
fn align_to_view_turns_a_circle_to_face_the_view() {
    let (mut a, id) = app(AddItemKind::Locator);
    let r = view_rect();
    // Axis X: edge-on from the top without Align.
    set(&mut a, id, |s| {
        s.draw_shape = DrawShape::Custom;
        s.shape = CustomShape::Circle;
        s.solid = false;
        s.axis = 0;
        s.radius = 2.;
    });
    let radii = |a: &Operandi| -> Vec<f32> {
        let c = a.camera.project(DVec3::ZERO, r).unwrap().0;
        marks(a, id)
            .iter()
            .filter_map(|m| match m {
                Mark::Line([p, _]) => Some(a.camera.project(*p, r).unwrap().0.distance(c)),
                _ => None,
            })
            .collect()
    };
    let flat = radii(&a);
    let spread = |v: &[f32]| {
        v.iter().copied().fold(f32::MIN, f32::max) - v.iter().copied().fold(f32::MAX, f32::min)
    };
    assert!(spread(&flat) > 10., "edge-on: {flat:?}");
    set(&mut a, id, |s| s.align = true);
    let round = radii(&a);
    assert!(spread(&round) < 0.5, "facing: {round:?}");
}

#[test]
fn a_click_on_a_solid_shape_selects_the_locator() {
    let (mut a, id) = app(AddItemKind::Locator);
    let r = view_rect();
    set(&mut a, id, |s| {
        s.draw_shape = DrawShape::Custom;
        s.offset = [4., 0., 0.];
    });
    // Inside the top face, away from its edges.
    let p = a.camera.project(DVec3::new(4.2, 0.5, 0.1), r).unwrap().0;
    assert_eq!(a.pick_glyph(p, r), Some(id));
}

/// #490: a solid Cone's and Sphere's faces draw with no see-through
/// fringe. egui feathers a polygon's edge out to transparent, so two faces
/// meeting at an edge let the background through as a thin line (and a
/// fringe at the cone's tip). Tessellated as the app does (feathering on),
/// every drawn vertex must be fully opaque.
#[test]
fn solid_cone_and_sphere_faces_have_no_see_through_edges() {
    use crate::camera_light_ui::{MarkLook, solid_face};
    use egui::epaint::{Mesh, TessellationOptions, Tessellator};
    for shape in [CustomShape::Cone, CustomShape::Sphere] {
        let (mut a, id) = app(AddItemKind::Locator);
        a.camera.view = crate::camera::View::Perspective;
        a.camera.distance = 4.;
        set(&mut a, id, |s| {
            s.draw_shape = DrawShape::Custom;
            s.shape = shape;
        });
        let projector = a.camera.projector(view_rect());
        let look = MarkLook {
            color: Color32::WHITE,
            stroke: Stroke::NONE,
            axis_colors: true,
            solid_color: None,
            forward: a.camera.basis().3,
        };
        let mut tessellator = Tessellator::new(2.0, TessellationOptions::default(), [1, 1], vec![]);
        let mut mesh = Mesh::default();
        let mut drawn = 0;
        for points in solids(&marks(&a, id)) {
            if let Some(face) = solid_face(&projector, &points, false, &look) {
                drawn += 1;
                tessellator.tessellate_shape(face, &mut mesh);
            }
        }
        assert!(drawn > 10, "{shape:?}: {drawn} faces drawn");
        assert!(
            mesh.vertices.iter().all(|v| v.color.a() == 255),
            "{shape:?}: some face edges fade to transparent"
        );
    }
}
