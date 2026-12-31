//! Linked Frame Width and Height on the Render item (#1479; UIC-56,
//! UIC-57): the link button every X/Y/Z group has, for two whole numbers of
//! pixels.
use crate::link_mode::LinkMode;
use operandi_core::render_settings::MAX_FRAME;

/// The link's place in `Operandi::link_modes`.
pub(crate) const KEY: &str = "render-frame";

/// The last linked edit. The next one starts from `from` while nothing else
/// changed the size, so a drag, or a value typed and typed back, doesn't
/// gather the rounding to whole pixels.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LinkedEdit {
    mode: LinkMode,
    from: [u32; 2],
    made: [u32; 2],
}

/// The frame size's link while its rows are drawn: the picked mode and the
/// last linked edit.
pub(crate) struct FrameLink {
    pub(crate) mode: LinkMode,
    pub(crate) last: Option<LinkedEdit>,
}

/// The frame size once `side` (0 width, 1 height) of `size` goes to `value`.
/// Scaled together, the size stops where its longer side reaches
/// [`MAX_FRAME`]: going on would lose the proportion.
pub(crate) fn linked(
    last: &mut Option<LinkedEdit>,
    mode: LinkMode,
    size: [u32; 2],
    side: usize,
    value: u32,
) -> [u32; 2] {
    let from = match last {
        // Unlinked sides have nothing to do with each other.
        _ if mode == LinkMode::Independent => size,
        Some(l) if l.mode == mode && l.made == size => l.from,
        _ => size,
    };
    let [w, h] = from.map(f64::from);
    let max = f64::from(MAX_FRAME);
    let mut value = f64::from(value);
    if mode == LinkMode::Proportional {
        value = value.min([w, h][side] * max / w.max(h));
    }
    // The link works on three values; there is no third here.
    let [w, h, _] = mode.apply([w, h, 0.], side, value);
    let made = [w, h].map(|v| v.round().clamp(1., max) as u32);
    *last = Some(LinkedEdit { mode, from, made });
    made
}

#[cfg(test)]
mod tests {
    use super::*;

    const HD: [u32; 2] = [1920, 1080];

    #[test]
    fn each_link_spreads_an_edit() {
        let edit = |mode, side, value| linked(&mut None, mode, HD, side, value);
        assert_eq!(edit(LinkMode::Independent, 0, 3840), [3840, 1080]);
        assert_eq!(edit(LinkMode::Copy, 0, 3840), [3840, 3840]);
        assert_eq!(edit(LinkMode::Proportional, 0, 3840), [3840, 2160]);
        assert_eq!(edit(LinkMode::Proportional, 1, 2160), [3840, 2160]);
        assert_eq!(edit(LinkMode::Relative, 0, 2000), [2000, 1160]);
    }

    #[test]
    fn a_proportion_survives_rounding() {
        let mut last = None;
        let mut size = HD;
        for width in [1000, 333, 7, 1, 1921, 1920] {
            size = linked(&mut last, LinkMode::Proportional, size, 0, width);
        }
        assert_eq!(size, HD);
        // An edit from elsewhere, or another link, starts afresh.
        linked(&mut last, LinkMode::Proportional, HD, 0, 1000);
        assert_eq!(
            linked(&mut last, LinkMode::Proportional, [1000, 1000], 0, 500),
            [500, 500]
        );
        assert_eq!(
            linked(&mut last, LinkMode::Relative, [500, 500], 0, 600),
            [600, 600]
        );
    }

    #[test]
    fn unlinked_sides_keep_their_own_edits() {
        let mut last = None;
        let size = linked(&mut last, LinkMode::Independent, HD, 0, 3840);
        let size = linked(&mut last, LinkMode::Independent, size, 1, 2160);
        assert_eq!(size, [3840, 2160]);
    }

    #[test]
    fn sizes_stay_in_range() {
        let tall = [1080, 1920];
        let [w, h] = linked(&mut None, LinkMode::Proportional, tall, 0, MAX_FRAME);
        assert_eq!(h, MAX_FRAME);
        assert_eq!(w, (f64::from(MAX_FRAME) * 1080. / 1920.).round() as u32);
        let small = linked(&mut None, LinkMode::Relative, HD, 0, 100);
        assert_eq!(small, [100, 1]);
    }
}
