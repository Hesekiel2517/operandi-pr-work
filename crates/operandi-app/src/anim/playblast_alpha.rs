//! Playblast with a transparent background (#807).
//!
//! The 3D view draws into its own picture on the graphics card, cleared
//! to transparent; the window shows it over the view's background. A
//! transparent playblast reads that picture straight back, with the grid
//! and the environment left out while it records, so what is not an
//! object stays clear: no second shot, nothing on screen changes. The
//! picture's colours are multiplied by their alpha (see-through blending
//! over a clear background); the PNG gets them divided back out.

use crate::*;

impl Operandi {
    /// Whether a transparent playblast is recording: the views then leave
    /// out the grid and the environment.
    pub(crate) fn playblast_clear(&self) -> bool {
        self.anim_ui.job.as_ref().is_some_and(|j| j.alpha)
    }

    /// The active view's own picture as last drawn, alpha and all, and
    /// the view's place in the window.
    pub(crate) fn playblast_view_picture(
        &self,
    ) -> std::result::Result<(egui::ColorImage, Rect), String> {
        let gpu = self
            .viewport_gpu
            .as_ref()
            .ok_or("a transparent playblast needs the graphics card")?;
        let rect = self
            .view_rects
            .get(&self.active_view)
            .copied()
            .unwrap_or(self.viewport_rect);
        let (size, rgba) = gpu
            .read_view(self.active_view)
            .ok_or("the view has no picture yet")?;
        let image =
            egui::ColorImage::from_rgba_premultiplied([size[0] as usize, size[1] as usize], &rgba);
        Ok((image, rect))
    }
}

/// Premultiplied to straight alpha, as PNG files and ffmpeg expect.
pub(crate) fn unpremultiply(picture: &mut image::RgbaImage) {
    for p in picture.pixels_mut() {
        let a = p[3];
        for c in &mut p.0[..3] {
            *c = match a {
                0 => 0,
                255 => *c,
                a => ((u32::from((*c).min(a)) * 255 + u32::from(a) / 2) / u32::from(a)) as u8,
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn premultiplied_colours_are_divided_out() {
        let mut picture =
            image::RgbaImage::from_raw(3, 1, vec![0, 0, 0, 0, 200, 30, 10, 255, 100, 15, 5, 127])
                .unwrap();
        unpremultiply(&mut picture);
        assert_eq!(picture.get_pixel(0, 0).0, [0, 0, 0, 0], "clear stays clear");
        assert_eq!(
            picture.get_pixel(1, 0).0,
            [200, 30, 10, 255],
            "opaque as is"
        );
        let p = picture.get_pixel(2, 0).0;
        assert!(p[0].abs_diff(200) <= 2 && p[3] == 127, "{p:?}");
    }
}
