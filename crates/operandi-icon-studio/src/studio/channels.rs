//! The Channels panel's header icons (CHL-130, the spec's ICONS.md H1-H7
//! and the view-options gear): a lock, Load Selected, group members,
//! animated only, transform and item channel lists, the search funnel
//! (plain and lit, CHL-190) and the gear; and the Haul column's marks
//! (CHL-181..184): a mouse with no button or one button lit, and the
//! sideways, up-and-down and any-way drag arrows.
use super::*;
use super::frame_modes;

/// Teeth on the options gear.
const GEAR_TEETH: u32 = 8;
/// Pieces in the gear's ring; a multiple of the teeth so each tooth sits
/// on a piece.
const GEAR_RING_PIECES: u32 = 24;
/// Pieces in a rounded path (shackle, hook, wave).
const PATH_STEPS: usize = 8;

/// The slug of a Channels header sample, or `None` for any other sample.
pub(super) fn slug(sample: Sample) -> Option<&'static str> {
    Some(match sample {
        Sample::ChannelsAnimatedOnly => "channels-animated-only",
        Sample::ChannelsGroupMembers => "channels-group-members",
        Sample::ChannelsItem => "channels-item",
        Sample::ChannelsLoadSelected => "channels-load-selected",
        Sample::ChannelsLock => "channels-lock",
        Sample::ChannelsOptions => "channels-options",
        Sample::ChannelsSearch => "channels-search",
        Sample::ChannelsSearchOn => "channels-search-on",
        Sample::ChannelsTransform => "channels-transform",
        Sample::HaulDragAny => "haul-drag-any",
        Sample::HaulDragSideways => "haul-drag-sideways",
        Sample::HaulDragUpDown => "haul-drag-updown",
        Sample::HaulMouse => "haul-mouse",
        Sample::HaulMouseLeft => "haul-mouse-left",
        Sample::HaulMouseMiddle => "haul-mouse-middle",
        Sample::HaulMouseRight => "haul-mouse-right",
        // Further modules chain on here, so the allowlisted `slug` and
        // `sample_mesh` in studio.rs keep a single fall-through line.
        _ => return frame_modes::slug(sample),
    })
}

/// The mesh of a Channels header sample, or `None` for any other sample.
pub(super) fn sample_mesh(sample: Sample) -> Result<Option<Mesh>> {
    Ok(Some(match sample {
        Sample::ChannelsAnimatedOnly => animated_only()?,
        Sample::ChannelsGroupMembers => group_members()?,
        Sample::ChannelsItem => channel_list(["Ink", "Ink", CLAY, CLAY, CLAY])?,
        Sample::ChannelsLoadSelected => load_selected()?,
        Sample::ChannelsLock => lock()?,
        Sample::ChannelsOptions => gear()?,
        Sample::ChannelsSearch => funnel(CLAY)?,
        Sample::ChannelsSearchOn => funnel("Selected")?,
        Sample::ChannelsTransform => channel_list(["Axis X", "Axis Y", "Axis Z", CLAY, CLAY])?,
        Sample::HaulDragAny => drag_arrows(&[DVec3::X, DVec3::Y])?,
        Sample::HaulDragSideways => drag_arrows(&[DVec3::X])?,
        Sample::HaulDragUpDown => drag_arrows(&[DVec3::Y])?,
        Sample::HaulMouse => mouse(None)?,
        Sample::HaulMouseLeft => mouse(Some(0))?,
        Sample::HaulMouseMiddle => mouse(Some(1))?,
        Sample::HaulMouseRight => mouse(Some(2))?,
        _ => return frame_modes::sample_mesh(sample),
    }))
}

/// A closed padlock: a Clay body with an Ink keyhole, the shackle on top.
fn lock() -> Result<Mesh> {
    let body = [
        (-0.36, -0.42),
        (0.36, -0.42),
        (0.4, -0.38),
        (0.4, 0.02),
        (0.36, 0.06),
        (-0.36, 0.06),
        (-0.4, 0.02),
        (-0.4, -0.38),
    ];
    let arc: Vec<DVec3> = (0..=PATH_STEPS * 2)
        .map(|k| {
            let a = std::f64::consts::PI * k as f64 / (PATH_STEPS * 2) as f64;
            DVec3::new(0.22 * a.cos(), 0.06 + 0.3 * a.sin(), 0.)
        })
        .collect();
    let shackle = [
        vec![DVec3::new(0.22, 0.0, 0.)],
        arc,
        vec![DVec3::new(-0.22, 0.0, 0.)],
    ]
    .concat();
    let raise = |v: DVec3| v + DVec3::Z * 0.15;
    symbol(vec![
        slab(&body, 0.28, CLAY)?,
        tube(&shackle, 0.07, 10, CLAY)?,
        deformed(ball(DVec3::new(0., -0.12, 0.), 0.07, "Ink")?, raise),
        deformed(bar(0., -0.14, 0., -0.3, 0.06, 0.04, "Ink")?, raise),
    ])
}

/// Load Selected: an arrow running right, then bending down into a
/// downward head (a step down and in).
fn load_selected() -> Result<Mesh> {
    let corner: Vec<DVec3> = (0..=PATH_STEPS)
        .map(|k| {
            let a = std::f64::consts::FRAC_PI_2 * k as f64 / PATH_STEPS as f64;
            DVec3::new(0.05 + 0.2 * a.sin(), 0.12 + 0.2 * a.cos(), 0.)
        })
        .collect();
    let path = [vec![DVec3::new(-0.48, 0.32, 0.)], corner].concat();
    symbol(vec![
        tube(&path, 0.07, 10, "New")?,
        arrow(
            DVec3::new(0.25, 0.14, 0.),
            DVec3::new(0.25, -0.5, 0.),
            0.07,
            "New",
        )?,
    ])
}

/// Load Group Members: a cube between square brackets.
fn group_members() -> Result<Mesh> {
    let mut parts = vec![deformed(cube_at(DVec3::ZERO, 0.42, CLAY)?, |v| {
        symbol_frame().inverse() * v
    })];
    for s in [-1., 1.] {
        let x = s * 0.48;
        parts.push(bar(x, -0.45, x, 0.45, 0.08, 0.12, "Ink")?);
        parts.push(bar(x, 0.41, x - s * 0.16, 0.41, 0.08, 0.12, "Ink")?);
        parts.push(bar(x, -0.41, x - s * 0.16, -0.41, 0.08, 0.12, "Ink")?);
    }
    symbol(parts)
}

/// Load Animated Only: one smooth S wave, a single sine period.
fn animated_only() -> Result<Mesh> {
    let wave: Vec<DVec3> = (0..=PATH_STEPS * 4)
        .map(|k| {
            let t = k as f64 / (PATH_STEPS * 4) as f64;
            DVec3::new(
                -0.48 + 0.96 * t,
                0.3 * (std::f64::consts::TAU * t).sin(),
                0.,
            )
        })
        .collect();
    symbol(vec![tube(&wave, 0.08, 10, "New")?])
}

/// A list sheet: a Clay page with five lines, coloured `lines` top down
/// (Transform: X/Y/Z then grey; Item: two dark then grey).
fn channel_list(lines: [&str; 5]) -> Result<Mesh> {
    let mut parts = vec![slab(
        &[(-0.42, -0.5), (0.42, -0.5), (0.42, 0.5), (-0.42, 0.5)],
        0.08,
        CLAY,
    )?];
    for (k, tag) in lines.into_iter().enumerate() {
        let y = 0.34 - 0.17 * k as f64;
        // Grey lines stand higher than the page so their shadow draws them.
        let lift = if tag == CLAY { 0.1 } else { 0.06 };
        parts.push(deformed(bar(-0.3, y, 0.3, y, 0.09, 0.08, tag)?, move |v| {
            v + DVec3::Z * lift
        }));
    }
    symbol(parts)
}

/// The search funnel, wide at the top narrowing to a short spout; `tag`
/// Selected for the lit, open-search look (CHL-190).
fn funnel(tag: &str) -> Result<Mesh> {
    revolve(
        &[
            (0., 0.42),
            (0.46, 0.42),
            (0.46, 0.34),
            (0.1, -0.08),
            (0.1, -0.48),
            (0., -0.48),
        ],
        32,
        false,
        tag,
    )
}

/// The view options gear: a ring with teeth round a hole.
fn gear() -> Result<Mesh> {
    let (inner, outer, tip) = (0.16, 0.36, 0.5);
    let at = |r: f64, a: f64| (r * a.cos(), r * a.sin());
    let step = std::f64::consts::TAU / f64::from(GEAR_RING_PIECES);
    let mut parts = Vec::new();
    for k in 0..GEAR_RING_PIECES {
        let (a0, a1) = (step * f64::from(k), step * f64::from(k + 1));
        parts.push(slab(
            &[at(inner, a0), at(outer, a0), at(outer, a1), at(inner, a1)],
            0.2,
            CLAY,
        )?);
    }
    let per_tooth = GEAR_RING_PIECES / GEAR_TEETH;
    for t in 0..GEAR_TEETH {
        let a0 = step * f64::from(t * per_tooth);
        let a1 = a0 + step;
        let tooth = [
            at(outer - 0.02, a0),
            at(tip, a0 + step * 0.15),
            at(tip, a1 - step * 0.15),
            at(outer - 0.02, a1),
        ];
        parts.push(slab(&tooth, 0.2, CLAY)?);
    }
    symbol(parts)
}

/// Gap between a mouse's buttons and between the buttons and its body.
const MOUSE_GAP: f64 = 0.04;

/// A mouse seen from above: a Clay body and three buttons along its top,
/// `lit` (0 left, 1 middle, 2 right) Selected (CHL-181..183); `None` is
/// the unassigned look (CHL-184).
fn mouse(lit: Option<usize>) -> Result<Mesh> {
    let (half, split, top, bottom) = (0.32, -0.04, 0.5, -0.5);
    let body = [
        (-half, split),
        (-half, bottom + 0.14),
        (-half + 0.14, bottom),
        (half - 0.14, bottom),
        (half, bottom + 0.14),
        (half, split),
    ];
    let mut parts = vec![slab(&body, 0.26, CLAY)?];
    let width = (2. * half - 2. * MOUSE_GAP) / 3.;
    let y0 = split + MOUSE_GAP;
    for b in 0..3 {
        let x0 = -half + (width + MOUSE_GAP) * b as f64;
        let x1 = x0 + width;
        // The outer buttons round off the mouse's top corners.
        let outline: Vec<(f64, f64)> = match b {
            0 => vec![
                (x0, y0),
                (x1, y0),
                (x1, top),
                (x0 + 0.12, top),
                (x0, top - 0.12),
            ],
            2 => vec![
                (x0, y0),
                (x1, y0),
                (x1, top - 0.12),
                (x1 - 0.12, top),
                (x0, top),
            ],
            _ => vec![(x0, y0), (x1, y0), (x1, top), (x0, top)],
        };
        let tag = if lit == Some(b) { "Selected" } else { CLAY };
        parts.push(slab(&outline, 0.26, tag)?);
    }
    symbol(parts)
}

/// Double-headed New drag arrows along each of `axes` (in the picture's
/// plane: X sideways, Y up and down).
fn drag_arrows(axes: &[DVec3]) -> Result<Mesh> {
    let mut parts = Vec::new();
    for &axis in axes {
        for sign in [-1., 1.] {
            parts.push(arrow(DVec3::ZERO, axis * sign * 0.55, 0.05, "New")?);
        }
    }
    symbol(parts)
}
