//! The selection mode pointers (Jason, 2026-12-28): in Vertices, Edges and
//! Polygons the pointer over a 3D view is a crosshair with a small mark for
//! the mode beside it, so you can see which mode you are in without looking
//! away. Items keeps the plain arrow. Original artwork, drawn in code like
//! the navigation pointers (`nav_pointer.rs`) and shown by the computer, so
//! it keeps up with the mouse.
use super::nav_pointer;
use super::pointer_art::{Part, raster};
use eframe::egui::{Context, CursorIcon};
use operandi_core::Mode;

/// Side of a pointer image, in pixels.
const SIZE: u16 = 32;
/// The crosshair's middle and hot spot, in pixels from the top left.
const HOT_SPOT: u16 = 11;
/// Each arm starts this far from the middle, so the spot being picked stays
/// in the clear, and ends this far from it, in pixels.
const ARM: [f32; 2] = [3.5, 9.5];
/// How thick the arms are, in pixels.
const ARM_WIDTH: f32 = 1.;
/// The middle of the mode's mark, down and right of the crosshair.
const MARK: f32 = 23.5;
/// The system pointer shown where a pointer image can't be made.
const FALLBACK: CursorIcon = CursorIcon::Crosshair;

/// A mode with its own pointer, in the order the images are handed over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ModePointer {
    Vertex = 0,
    Edge = 1,
    Polygon = 2,
}

const ALL: [ModePointer; 3] = [ModePointer::Vertex, ModePointer::Edge, ModePointer::Polygon];

/// `mode`'s pointer; none for the modes that pick items, which keep the
/// arrow.
pub(crate) fn pointer(mode: Mode) -> Option<ModePointer> {
    match mode {
        Mode::Vertex => Some(ModePointer::Vertex),
        Mode::Edge => Some(ModePointer::Edge),
        Mode::Polygon => Some(ModePointer::Polygon),
        Mode::Item | Mode::Center | Mode::Pivot => None,
    }
}

/// Shows `pointer` this frame, unless something in the view already asked
/// for a pointer or asks for one later in the frame: a button's hand, a
/// resize arrow and the help question mark all win.
pub(crate) fn show(ctx: &Context, pointer: ModePointer) {
    if ctx.output(|o| o.cursor_icon) != CursorIcon::Default {
        return;
    }
    ctx.set_cursor_icon(FALLBACK);
    let image = nav_pointer::COUNT + pointer as usize;
    egui_winit::operandi_cursor::request(ctx.viewport_id(), image, Some(FALLBACK));
}

/// Hands every pointer image to egui-winit, once at start-up: the
/// navigation pointers, then the mode pointers.
pub(crate) fn install() {
    let modes = ALL.map(|p| egui_winit::operandi_cursor::CursorImage {
        rgba: raster(&parts(p), SIZE),
        width: SIZE,
        height: SIZE,
        hotspot_x: HOT_SPOT,
        hotspot_y: HOT_SPOT,
    });
    let images = nav_pointer::images().into_iter().chain(modes).collect();
    egui_winit::operandi_cursor::set_images(images);
}

/// The crosshair and `pointer`'s mark, in a `SIZE` image.
fn parts(pointer: ModePointer) -> Vec<Part> {
    // The middle of the hot spot's pixel, so the thin arms stay sharp.
    let c = f32::from(HOT_SPOT) + 0.5;
    let [near, far] = ARM;
    let mut parts: Vec<Part> = [[0., -1.], [0., 1.], [-1., 0.], [1., 0.]]
        .into_iter()
        .map(|[x, y]: [f32; 2]| {
            Part::Line(
                [c + x * near, c + y * near],
                [c + x * far, c + y * far],
                ARM_WIDTH,
            )
        })
        .collect();
    let m = MARK;
    match pointer {
        // A dot.
        ModePointer::Vertex => parts.push(Part::Dot([m, m], 3.)),
        // A slanted bar.
        ModePointer::Edge => parts.push(Part::Line([m - 4., m + 4.], [m + 4., m - 4.], 2.5)),
        // A filled four-sided face, leaning like one seen from the side.
        ModePointer::Polygon => {
            let quad = [
                [m - 2.5, m - 4.],
                [m + 5.5, m - 4.],
                [m + 2.5, m + 4.],
                [m - 5.5, m + 4.],
            ];
            parts.push(Part::Triangle([quad[0], quad[1], quad[2]]));
            parts.push(Part::Triangle([quad[0], quad[2], quad[3]]));
        }
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The three pointers differ, share the crosshair, and leave the spot
    /// being picked clear.
    #[test]
    fn each_mode_has_its_own_mark_beside_the_same_crosshair() {
        let side = usize::from(SIZE);
        let images = ALL.map(|p| raster(&parts(p), SIZE));
        let hot = usize::from(HOT_SPOT);
        let alpha = |im: &[u8], x: usize, y: usize| im[(y * side + x) * 4 + 3];
        for im in &images {
            assert_eq!(im.len(), side * side * 4);
            assert_eq!(alpha(im, hot, hot), 0, "the middle is clear");
            // An arm on every side.
            for [x, y] in [
                [hot - 6, hot],
                [hot + 6, hot],
                [hot, hot - 6],
                [hot, hot + 6],
            ] {
                assert_eq!(im[(y * side + x) * 4], 255, "a white arm");
            }
            let mark = MARK as usize;
            assert_eq!(im[(mark * side + mark) * 4], 255, "a white mark");
            assert_eq!(alpha(im, mark, mark), 255, "a solid mark");
            // Nothing is cut off at the picture's edge.
            for i in 0..side {
                for [x, y] in [[i, 0], [0, i], [i, side - 1], [side - 1, i]] {
                    assert_eq!(alpha(im, x, y), 0, "clear at {x},{y}");
                }
            }
        }
        assert_ne!(images[0], images[1]);
        assert_ne!(images[1], images[2]);
        assert_ne!(images[0], images[2]);
    }
}
