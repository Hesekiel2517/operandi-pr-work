//! Playblast with a transparent background (#807).
//!
//! Each frame is shot twice, over a black and over a white background,
//! with the grid and the environment left out. Where the two shots agree
//! the view is opaque; where they differ by the full black-to-white step
//! it is empty; in between (antialiased edges, see-through materials) the
//! difference is how much of the background shows. Over black the shot is
//! the picture already multiplied by its alpha, so the colour is that
//! divided by the alpha.

use crate::*;

impl Operandi {
    /// The background a transparent playblast is shooting over this frame:
    /// black for a frame's first shot, white for its second. `None`
    /// outside such a playblast: the view draws its own background.
    pub(crate) fn playblast_matte(&self) -> Option<Color32> {
        let job = self.anim_ui.job.as_ref().filter(|j| j.alpha)?;
        Some(if job.over_black.is_some() {
            Color32::WHITE
        } else {
            Color32::BLACK
        })
    }
}

/// One pixel from its shots over black and over white: the colour
/// multiplied by its alpha, and the alpha.
pub(crate) fn matte(black: Color32, white: Color32) -> [u8; 4] {
    let shows = |b: u8, w: u8| f32::from(w.saturating_sub(b));
    // How much of the background shows through, averaged over the
    // channels so a tinted see-through surface gets one alpha.
    let through =
        (shows(black.r(), white.r()) + shows(black.g(), white.g()) + shows(black.b(), white.b()))
            / 3.;
    let alpha = (255. - through).round().clamp(0., 255.) as u8;
    // Over black the shot is the premultiplied colour; it can't be more
    // than the alpha.
    let [r, g, b] = [black.r(), black.g(), black.b()].map(|c| c.min(alpha));
    [r, g, b, alpha]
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
    fn the_two_shots_give_colour_and_alpha() {
        // Empty background: black over black, white over white.
        assert_eq!(matte(Color32::BLACK, Color32::WHITE), [0, 0, 0, 0]);
        // An opaque surface looks the same over both.
        let red = Color32::from_rgb(200, 30, 10);
        assert_eq!(matte(red, red), [200, 30, 10, 255]);
        // Half see-through red: 100 over black, 100 + 128 over white.
        let over_black = Color32::from_rgb(100, 15, 5);
        let over_white = Color32::from_rgb(228, 143, 133);
        let [r, g, b, a] = matte(over_black, over_white);
        assert_eq!((r, g, b, a), (100, 15, 5, 127));
        let mut picture = image::RgbaImage::from_raw(1, 1, vec![r, g, b, a]).unwrap();
        unpremultiply(&mut picture);
        let p = picture.get_pixel(0, 0).0;
        assert!(p[0].abs_diff(200) <= 2 && p[3] == 127, "{p:?}");
    }
}
