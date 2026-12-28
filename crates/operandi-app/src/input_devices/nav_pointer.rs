//! The three navigation pointers (#1144, spec NC-21..23): orbit, pan and
//! zoom, drawn here in code as small white shapes with a dark outline so
//! they read on any background. The computer draws them as its pointer
//! (egui-winit's `operandi_cursor`), so they keep up with the mouse.
//! Original artwork: a ring with an arrowhead, four arrowheads, and a
//! magnifying glass.
use super::pointer_art::{Part, raster};
use crate::input::NavigationKind;

/// Side of a pointer image, in pixels; the hot spot is its centre (NC-20).
pub(crate) const SIZE: u16 = 24;

/// A navigation pointer shape, in the order the images are handed over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NavPointer {
    Orbit = 0,
    Pan = 1,
    Zoom = 2,
}

/// The navigation pointer for `kind`: it goes with the navigation family,
/// keyed to the action, not the keys (NC-11, NC-24): orbit, roll and look
/// around show orbit; every pan shows pan; zoom and box zoom show zoom.
pub(crate) fn pointer(kind: NavigationKind) -> NavPointer {
    match kind {
        NavigationKind::Orbit | NavigationKind::Roll | NavigationKind::Look => NavPointer::Orbit,
        NavigationKind::Pan | NavigationKind::PanVertical => NavPointer::Pan,
        NavigationKind::Zoom | NavigationKind::BoxZoom => NavPointer::Zoom,
    }
}

/// Shows `kind`'s pointer this frame: Operandi's own shape, or `fallback`
/// where that can't be made. Call it every frame it should stay; it wins
/// over any other pointer the frame asks for (a tool's, NC-29).
pub(crate) fn show(
    ctx: &eframe::egui::Context,
    kind: NavigationKind,
    fallback: eframe::egui::CursorIcon,
) {
    ctx.set_cursor_icon(fallback);
    egui_winit::operandi_cursor::request(ctx.viewport_id(), pointer(kind) as usize, None);
}

/// How many navigation pointers there are; the mode pointers' images come
/// after them (`mode_pointer.rs`).
pub(crate) const COUNT: usize = 3;

/// The navigation pointers' images, in `NavPointer` order.
pub(crate) fn images() -> [egui_winit::operandi_cursor::CursorImage; COUNT] {
    [NavPointer::Orbit, NavPointer::Pan, NavPointer::Zoom].map(|p| {
        let centre = SIZE / 2;
        egui_winit::operandi_cursor::CursorImage {
            rgba: image(p),
            width: SIZE,
            height: SIZE,
            hotspot_x: centre,
            hotspot_y: centre,
        }
    })
}

/// The parts of `pointer`, centred in a `SIZE` image.
fn parts(pointer: NavPointer) -> Vec<Part> {
    let c = f32::from(SIZE) / 2.;
    match pointer {
        NavPointer::Orbit => {
            // Three quarters of a ring, open at the top right, with an
            // arrowhead on the right-hand end pointing up the gap.
            let (r, w) = (6.5, 2.);
            let (from, to) = (100_f32.to_radians(), 370_f32.to_radians());
            let end = [c + r * to.cos(), c - r * to.sin()];
            // The way the arc runs at its end (counter-clockwise, y down).
            let along = [-to.sin(), -to.cos()];
            let across = [along[1], -along[0]];
            let (half, reach) = (3.5, 4.5);
            vec![
                Part::Arc([c, c], r, from, to, w),
                Part::Triangle([
                    [end[0] + across[0] * half, end[1] + across[1] * half],
                    [end[0] - across[0] * half, end[1] - across[1] * half],
                    [end[0] + along[0] * reach, end[1] + along[1] * reach],
                ]),
            ]
        }
        NavPointer::Pan => {
            // Four arrowheads around an empty centre.
            let (near, far, half) = (5., 10., 3.);
            [[0., -1.], [0., 1.], [-1., 0.], [1., 0.]]
                .into_iter()
                .map(|[x, y]: [f32; 2]| {
                    let base = [c + x * near, c + y * near];
                    Part::Triangle([
                        [base[0] + y * half, base[1] + x * half],
                        [base[0] - y * half, base[1] - x * half],
                        [c + x * far, c + y * far],
                    ])
                })
                .collect()
        }
        NavPointer::Zoom => {
            // A round lens up and left, its handle down to the right.
            let lens = [c - 2., c - 2.];
            let r = 5.;
            let rim = std::f32::consts::FRAC_1_SQRT_2 * r;
            vec![
                Part::Ring(lens, r, 2.),
                Part::Line([lens[0] + rim, lens[1] + rim], [c + 7., c + 7.], 3.),
            ]
        }
    }
}

/// `pointer` as straight RGBA, `SIZE` × `SIZE`.
pub(crate) fn image(pointer: NavPointer) -> Vec<u8> {
    raster(&parts(pointer), SIZE)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// NC-24: the shape goes with the navigation family.
    #[test]
    fn roll_and_look_show_orbit_every_pan_shows_pan_box_zoom_shows_zoom() {
        use NavigationKind::*;
        for (kind, shape) in [
            (Orbit, NavPointer::Orbit),
            (Roll, NavPointer::Orbit),
            (Look, NavPointer::Orbit),
            (Pan, NavPointer::Pan),
            (PanVertical, NavPointer::Pan),
            (Zoom, NavPointer::Zoom),
            (BoxZoom, NavPointer::Zoom),
        ] {
            assert_eq!(pointer(kind), shape, "{kind:?}");
        }
    }

    /// Each pointer is a white shape with a dark rim on a clear ground,
    /// and the three differ.
    #[test]
    fn pointers_are_white_with_a_dark_rim_and_distinct() {
        let images: Vec<_> = [NavPointer::Orbit, NavPointer::Pan, NavPointer::Zoom]
            .into_iter()
            .map(image)
            .collect();
        for im in &images {
            assert_eq!(im.len(), usize::from(SIZE) * usize::from(SIZE) * 4);
            let px = |i: usize| &im[i * 4..i * 4 + 4];
            let count = usize::from(SIZE) * usize::from(SIZE);
            assert!(
                (0..count).any(|i| px(i) == [255, 255, 255, 255]),
                "white fill"
            );
            assert!(
                (0..count).any(|i| px(i)[0] == 0 && px(i)[3] > 200),
                "dark rim"
            );
            assert_eq!(px(0)[3], 0, "clear corner");
        }
        assert_ne!(images[0], images[1]);
        assert_ne!(images[1], images[2]);
        // Pan has an empty centre (NC-22).
        let centre = (usize::from(SIZE) / 2 * usize::from(SIZE) + usize::from(SIZE) / 2) * 4;
        assert_eq!(images[1][centre + 3], 0);
    }
}
