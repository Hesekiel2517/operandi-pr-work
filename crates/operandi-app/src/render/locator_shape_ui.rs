//! Locator shapes in the viewport and Properties (LS-01..LS-08, issue
//! #148; locator_shape.rs in the core). A Locator draws an axis cross, a
//! Group Locator its corner brackets (GL-10), both sized by Display Size;
//! Shape: Custom adds or replaces that with one of nine shapes. The marks
//! go through `glyph_marks_posed`, so drawing and picking (LS-07) share
//! them.
//!
//! Panel rows follow the option-row layout (UIC-100..124). Settings that
//! don't apply grey out in place (UIC-92, UIC-117), including the custom
//! rows under Shape: Default, which the spec hides (LS-Q6).
use crate::camera_light_ui::Mark;
use crate::unavailable::Gate;
use crate::*;
use operandi_core::locator_shape::{
    AXIS_NAMES, CustomShape, DrawShape, LocatorShape, ShapeStyle, shape_geometry,
};

/// Why the custom rows are greyed under Shape: Default (UIC-92).
const CUSTOM_ONLY: &str = "Only used when Shape is Custom";
/// Why a Size or Radius row is greyed (LS-04).
const SHAPE_ONLY: &str = "Not used by this Custom Shape and Axis";

/// The Properties tab name for a plain Locator.
pub(crate) const LOCATOR_TAB: &str = "Locator";

/// LS-05: each half of a Locator's axis cross at Display Size 0, in
/// screen points (measured: about 20 pixels at any zoom).
pub(crate) const LOCATOR_CROSS_POINTS: f64 = 20.0;

/// LS-05: a Locator's default drawing, three lines through the centre
/// along its own axes, `half` long each way in its space. The positive
/// halves take the axis colours, the negative ones the wire colour.
pub(crate) fn axis_cross_marks(world: glam::DMat4, half: f64) -> Vec<Mark> {
    let p = |v: DVec3| world.transform_point3(v);
    let mut marks = Vec::with_capacity(6);
    for (k, axis) in [DVec3::X, DVec3::Y, DVec3::Z].into_iter().enumerate() {
        marks.push(Mark::Axis([p(DVec3::ZERO), p(axis * half)], k));
        marks.push(Mark::Line([p(DVec3::ZERO), p(-axis * half)]));
    }
    marks
}

/// The frame a custom shape draws in (LS-06): the item's own space moved
/// by Offset; with Align to View, turned so the shape's Axis points at the
/// eye (`eye`, with the view's `up`), keeping the item's position, Offset
/// and size (LS-Q5).
pub(crate) fn shape_frame(
    world: glam::DMat4,
    s: &LocatorShape,
    eye: DVec3,
    up: DVec3,
) -> glam::DMat4 {
    let offset = DVec3::from_array(s.offset);
    if !s.align {
        return world * glam::DMat4::from_translation(offset);
    }
    let centre = world.transform_point3(offset);
    let scale = operandi_core::scene::uniform_scale(world);
    let back = (eye - centre).normalize_or(DVec3::Z);
    let right = up.cross(back).normalize_or(DVec3::X);
    let up = back.cross(right);
    // The Axis looks back at the eye; the cross axes follow the screen
    // (first right, second up), as a Z-axis shape lies on the screen.
    let a = s.axis.min(2);
    let mut cols = [DVec3::ZERO; 3];
    cols[a] = back * scale;
    cols[(a + 1) % 3] = right * scale;
    cols[(a + 2) % 3] = up * scale;
    glam::DMat4::from_cols(
        cols[0].extend(0.0),
        cols[1].extend(0.0),
        cols[2].extend(0.0),
        centre.extend(1.0),
    )
}

/// LS-06: the custom shape's marks in `frame` (from [`shape_frame`]):
/// lit faces with Solid on (Point ignores it), wire lines otherwise.
pub(crate) fn custom_shape_marks(frame: glam::DMat4, s: &LocatorShape) -> Vec<Mark> {
    let g = shape_geometry(s);
    let p = |v: DVec3| frame.transform_point3(v);
    if g.dot {
        return vec![Mark::Dot(p(DVec3::ZERO))];
    }
    if s.solid {
        g.faces
            .into_iter()
            .map(|f| Mark::Solid {
                points: f.into_iter().map(p).collect(),
                two_sided: g.two_sided,
            })
            .collect()
    } else {
        g.lines
            .into_iter()
            .map(|[a, b]| Mark::Line([p(a), p(b)]))
            .collect()
    }
}

impl Operandi {
    /// A Locator's or Group Locator's marks in view `r` (LS-05, LS-06):
    /// its default glyph unless a custom shape replaces it, then the
    /// custom shape. `grow` is the scene's item draw size.
    pub(crate) fn locator_shape_marks(
        &self,
        item: &operandi_core::Item,
        r: Rect,
        grow: f64,
    ) -> Option<Vec<Mark>> {
        let world = self.editor.scene.world_matrix(item.id).ok()?;
        let s = item.locator_shape();
        let mut marks = Vec::new();
        if s.draws_default() {
            // Display Size 0: a constant size on screen; above 0, metres in
            // the item's space (LS-05).
            let world_sized = s.display_size > 0.0;
            if item.is_group_locator() {
                // GL-10 brackets, a cube Display Size across (LS-Q4).
                let size = if world_sized {
                    s.display_size
                } else {
                    let mpp = self.camera.metres_per_pixel(world.w_axis.truncate(), r)?;
                    mpp * operandi_core::camera_light_defaults::GROUP_LOCATOR_GLYPH_POINTS * grow
                };
                marks.extend(crate::camera_light_ui::group_locator_marks(world, size));
            } else {
                let half = if world_sized {
                    operandi_core::locator_shape::cross_half_length(s.display_size)
                } else {
                    let mpp = self.camera.metres_per_pixel(world.w_axis.truncate(), r)?;
                    mpp * LOCATOR_CROSS_POINTS * grow
                };
                marks.extend(axis_cross_marks(world, half));
            }
        }
        if s.draws_custom() {
            let (eye, _, up, _) = self.camera.basis();
            marks.extend(custom_shape_marks(shape_frame(world, &s, eye, up), &s));
        }
        Some(marks)
    }

    /// The Display Size and Shape rows of a Locator or Group Locator
    /// (LS-03). Each change is one undo step (`Command::EditLocatorShape`).
    pub(crate) fn locator_shape_properties(&mut self, ui: &mut Ui, item: &operandi_core::Item) {
        let current = item.locator_shape();
        let mut next = current.clone();
        crate::form::rows::section(ui, "Display", true, |ui| {
            locator_number(
                ui,
                "Display Size",
                &mut next.display_size,
                (false, false),
                "0 keeps the default drawing a constant size on screen; above 0 it is this many metres across",
            );
        });
        crate::form::rows::section(ui, "Shape", true, |ui| shape_rows(ui, item.id, &mut next));
        if next != current && next.validate().is_ok() {
            self.run(Command::EditLocatorShape {
                item: item.id,
                shape: Box::new(next),
            });
        }
    }
}

/// The Shape rows: Shape, then the custom settings, greyed where they
/// don't apply (LS-04, UIC-92). Controlling rows sit above the rows they
/// grey (UIC-93).
fn shape_rows(ui: &mut Ui, id: u64, next: &mut LocatorShape) {
    let shapes: Vec<(DrawShape, &str)> = DrawShape::ALL
        .into_iter()
        .zip(DrawShape::NAMES.iter().copied())
        .collect();
    crate::option_row::choice(
        ui,
        &format!("locator-draw-shape-{id}"),
        "Shape",
        &mut next.draw_shape,
        &shapes,
    )
    .response
    .on_hover_text("Default draws the locator's own glyph; Custom draws the shape below");
    let custom = next.draw_shape == DrawShape::Custom;
    let why = crate::unavailable::unless(custom, CUSTOM_ONLY);
    ui.gated_ui(why, |ui| {
        let styles: Vec<(ShapeStyle, &str)> = ShapeStyle::ALL
            .into_iter()
            .zip(ShapeStyle::NAMES.iter().copied())
            .collect();
        crate::option_row::choice(
            ui,
            &format!("locator-style-{id}"),
            "Style",
            &mut next.style,
            &styles,
        )
        .response
        .on_hover_text("Add draws the shape and the default glyph; Replace only the shape");
        let kinds: Vec<(CustomShape, &str)> = CustomShape::ALL
            .into_iter()
            .map(|k| (k, k.label()))
            .collect();
        crate::option_row::choice(
            ui,
            &format!("locator-shape-{id}"),
            "Custom Shape",
            &mut next.shape,
            &kinds,
        )
        .response
        .on_hover_text("The shape drawn at the locator");
        crate::option_row::check(ui, "Solid", &mut next.solid)
            .on_hover_text("Draw the shape filled and lit instead of as lines (Point ignores it)");
        crate::option_row::check(ui, "Align to View", &mut next.align)
            .on_hover_text("Turn the shape to face the view");
        let axes: Vec<(usize, &str)> = AXIS_NAMES.iter().copied().enumerate().collect();
        crate::option_row::choice(
            ui,
            &format!("locator-axis-{id}"),
            "Axis",
            &mut next.axis,
            &axes,
        )
        .response
        .on_hover_text("The axis a Pyramid, Rhombus, Cylinder or Cone points along, and a Plane or Circle lies across");
        let mut offset = next.offset;
        crate::option_row::vector(
            ui,
            "Offset",
            &["X", "Y", "Z"],
            "Moves the shape from the locator's centre, in its own axes",
            |ui, k| {
                ui.add(crate::numeric_tab::DragValue::new(&mut offset[k]).speed(0.01).distance());
            },
        );
        next.offset = offset;
        let uses = next.shape.uses_size(next.axis);
        for (k, axis) in ["X", "Y", "Z"].into_iter().enumerate() {
            let label = if k == 0 { "Size X".to_owned() } else { axis.to_owned() };
            locator_number(
                ui,
                &label,
                &mut next.size[k],
                (!uses[k], true),
                "The shape's size along this axis (which ones apply depends on Shape and Axis)",
            );
        }
        locator_number(
            ui,
            "Radius",
            &mut next.radius,
            (!next.shape.uses_radius(), true),
            CustomShape::RADIUS_NOTE,
        );
    });
}

/// A number row 0 or more; `(greyed, distance)`: greyed in place
/// (UIC-92), and read and shown as a distance (UIC-52) or a plain
/// multiplier.
fn locator_number(ui: &mut Ui, label: &str, value: &mut f64, how: (bool, bool), hint: &str) {
    let (greyed, distance) = how;
    ui.gated_ui(greyed.then_some(SHAPE_ONLY), |ui| {
        crate::option_row::field_row(ui, label, |ui| {
            let field = crate::numeric_tab::DragValue::new(value)
                .range(0.0..=operandi_core::locator_shape::MAX_SHAPE_VALUE)
                .speed(0.01);
            let field = if distance {
                field.distance()
            } else {
                field.max_decimals(3)
            };
            ui.add(field).on_hover_text(hint);
        })
        .response
        .on_hover_text(hint);
    });
}
