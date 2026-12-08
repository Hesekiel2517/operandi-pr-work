//! Playblast with a transparent background (#807).
//!
//! The 3D view draws into its own picture on the graphics card, cleared
//! to transparent; the window shows it over the view's background. A
//! transparent playblast reads that picture straight back, with the grid
//! and the environment left out of the recorded view while it records. The
//! picture's colours are multiplied by their alpha (see-through blending
//! over a clear background); the PNG gets them divided back out.

use crate::*;

pub(super) struct AlphaCapture {
    pub(super) view: u32,
    pub(super) drawn: Option<(Rect, f32)>,
}

impl Operandi {
    /// Leave the grid and the environment out of the view being recorded.
    pub(crate) fn playblast_clear(&self) -> bool {
        self.anim_ui
            .job
            .as_ref()
            .and_then(|job| job.alpha.as_ref())
            .is_some_and(|capture| capture.view == self.drawing_view)
    }

    /// Mark the current pose as drawn, even if the renderer reused a picture
    /// because the scene held still. Hidden and UV views never mark a pose.
    pub(crate) fn note_playblast_view_drawn(&mut self, ctx: &Context, rect: Rect) {
        if let Some(capture) = self.anim_ui.job.as_mut().and_then(|job| job.alpha.as_mut())
            && capture.view == self.drawing_view
        {
            capture.drawn = Some((rect, ctx.pixels_per_point()));
        }
    }

    pub(super) fn alpha_view_gpu(
        &self,
        view: u32,
    ) -> std::result::Result<&gpu::ViewportGpu, String> {
        if self.is_uv_view(view) {
            return Err("a transparent playblast needs a 3D view".into());
        }
        // Storm can display a picture from an earlier pose while its helper updates.
        if self.storm_on(view) {
            return Err(
                "switch from Storm to a built-in shading style for a transparent playblast".into(),
            );
        }
        self.viewport_gpu
            .as_ref()
            .ok_or_else(|| "a transparent playblast needs the graphics card".into())
    }

    /// The posed view's own picture and its local rectangle in points.
    pub(super) fn playblast_view_picture(
        &self,
        capture: &mut AlphaCapture,
    ) -> std::result::Result<(egui::ColorImage, Rect, f32), String> {
        let gpu = self.alpha_view_gpu(capture.view)?;
        let (rect, ppp) = capture
            .drawn
            .take()
            .ok_or("the 3D view did not draw the frame")?;
        let (size, rgba) = gpu.read_view(capture.view)?;
        let image =
            egui::ColorImage::from_rgba_premultiplied([size[0] as usize, size[1] as usize], &rgba);
        Ok((image, Rect::from_min_size(Pos2::ZERO, rect.size()), ppp))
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
