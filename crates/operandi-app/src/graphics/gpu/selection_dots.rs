//! Selected polygons as dots over their own surface (#2832).
//!
//! A selected polygon keeps its material, picture and shading, and a fixed
//! pattern of dots locked to the screen covers it in the Selection Fill
//! colour: one pixel in four (SFT-01), or every second pixel in the
//! Advanced style (SFT-05). Selection Fill Opacity is how strongly a dot
//! covers its pixel. Wireframe views, which draw no surface, light the
//! same pixels (wire_marks.rs).
//!
//! The mesh only says that a polygon is selected, in its corners'
//! vertex-map alpha; the colours come from the Look uniform.
use eframe::egui::Color32;

/// Vertex-map alphas of selected polygons, all well under half (which
/// every shader reads as "a highlight") and under `LOCKED_MARK`. One step
/// apart is `STEP`.
const STEP: u8 = 8;
/// Selected, and selected as the symmetry half.
const SELECTED: u8 = STEP;
const MIRRORED: u8 = STEP * 2;
/// The same on a locked polygon, which keeps the locked colour under the
/// dots.
const LOCKED_SELECTED: u8 = STEP * 3;
const LOCKED_MIRRORED: u8 = STEP * 4;

/// The mark of a selected polygon's corners.
pub(crate) fn mark(mirrored: bool, locked: bool) -> u8 {
    match (locked, mirrored) {
        (false, false) => SELECTED,
        (false, true) => MIRRORED,
        (true, false) => LOCKED_SELECTED,
        (true, true) => LOCKED_MIRRORED,
    }
}

/// How many Look rows `rows` fills.
pub(super) const ROWS: usize = 2;

/// The Look uniform's dot colours: the selection's (its fourth number how
/// strongly a dot covers) and the symmetry half's.
pub(super) fn rows() -> [[f32; 4]; ROWS] {
    use crate::theme::viewport as palette;
    let row = |c: Color32| {
        let [r, g, b, _] = c.to_array().map(|v| f32::from(v) / 255.);
        [r, g, b, palette::selection_fill_strength()]
    };
    [
        row(palette::selection_fill()),
        row(palette::mirror_selection()),
    ]
}

/// Spliced into the world shader (gpu.rs `world_shader`).
const WGSL: &str = r#"
// Selected polygons as dots (#2832, gpu/selection_dots.rs).
fn op_selected_mark(map_a: f32) -> u32 {
  let k = u32(map_a * 255.0 / OP_MARK_STEP + 0.5);
  return select(0u, k, k <= 4u);
}
fn op_dotted(map_a: f32) -> bool { return op_selected_mark(map_a) != 0u; }
// Whether the polygon shows its own surface: unmarked, or selected (the
// dots go on top) and not locked.
fn op_own_surface(map_a: f32) -> bool {
  let k = op_selected_mark(map_a);
  return map_a >= 0.5 || k == 1u || k == 2u;
}
// A whole selected item's corner (Placement sel.x = 2): the same marks.
fn op_whole_mark(map_a: f32) -> f32 {
  return select(3.0, 1.0, op_own_surface(map_a)) * OP_MARK_STEP / 255.0;
}
fn op_dot_colour(map_a: f32) -> vec4<f32> {
  let k = op_selected_mark(map_a);
  return select(look.dots, look.mirror_dots, k == 2u || k == 4u);
}
// How much of `op_dot_colour` covers this pixel. Every fourth pixel of a
// row is a dot, and the next row is the same moved two pixels sideways;
// Advanced has a chess board.
fn op_dot_cover(in: FillOut) -> f32 {
  if (!op_dotted(in.map.a)) { return 0.0; }
  let p = vec2<u32>(in.position.xy);
  let every_fourth = ((p.x + 2u * (p.y & 1u)) & 3u) == 0u;
  let every_second = ((p.x + p.y) & 1u) == 0u;
  if (select(every_fourth, every_second, look.mode.x == OP_ADVANCED)) { return op_dot_colour(in.map.a).w; }
  return 0.0;
}
fn op_with_dots(in: FillOut, surface: vec3<f32>) -> vec3<f32> {
  return mix(surface, op_dot_colour(in.map.a).rgb, op_dot_cover(in));
}
"#;

/// `WGSL` with its numbers filled in.
pub(super) fn wgsl() -> String {
    WGSL.replace("OP_MARK_STEP", &format!("{:?}", f32::from(STEP)))
        .replace(
            "OP_ADVANCED",
            &format!("{:?}", crate::view_display::Style::Advanced.code() as f32),
        )
}
