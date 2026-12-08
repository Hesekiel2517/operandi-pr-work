//! The numbers a canvas is tuned by. The three editors that move onto the
//! canvas (rig Schematic, material Node View board, Node Material graph)
//! each use slightly different ones today; each keeps its own preset next
//! to its code (`rigging/`, `nodes/`), so their look doesn't change when
//! they move. The canvas itself names no editor. `Default` is a neutral
//! style for tests and new canvases.

/// Smallest and largest zoom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ZoomLimits {
    pub min: f32,
    pub max: f32,
}

impl ZoomLimits {
    pub(crate) fn clamp(self, zoom: f32) -> f32 {
        zoom.clamp(self.min, self.max)
    }
}

/// How the page is tied to the panel. `screen = origin + pan + page * zoom`,
/// where the origin is:
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PanAnchor {
    /// the panel's top-left corner plus `inset` (the view stays put inside
    /// the panel when the panel moves);
    Panel { inset: [f32; 2] },
    /// the window's top-left corner (the view stays put on the screen, so
    /// it shifts inside a panel that moves).
    Screen,
}

/// How much room Fit leaves around the boxes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum FitMargin {
    /// Shrink the panel by this many points on every side; bounds with no
    /// area leave the view as it is.
    ShrinkPanel(f32),
    /// Add this many page units to the bounds' width and height (each at
    /// least one unit).
    PadBounds(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FitStyle {
    pub margin: FitMargin,
    /// Fit's own zoom range (a fit shouldn't blow a single box up to the
    /// view's largest zoom).
    pub zoom: ZoomLimits,
}

/// How close the pointer must be to hit something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum HitRadius {
    /// Points on screen, whatever the zoom.
    Screen(f32),
    /// `base * max(zoom, min_zoom)` points: grows with the zoom but never
    /// gets smaller than at `min_zoom`.
    Scaled { base: f32, min_zoom: f32 },
}

impl HitRadius {
    pub(crate) fn at(self, zoom: f32) -> f32 {
        match self {
            Self::Screen(r) => r,
            Self::Scaled { base, min_zoom } => base * zoom.max(min_zoom),
        }
    }
}

/// How a stub is placed, which is also where it's hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum StubStyle {
    /// A ring round the port itself (the Schematic, SC-14).
    Ring,
    /// A short tail out of the port, `length` page units long, ending in a
    /// ring (the board, NE-07).
    Tail { length: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CanvasStyle {
    /// Wheel, pinch and drag zoom stay inside these.
    pub zoom: ZoomLimits,
    pub fit: FitStyle,
    pub anchor: PanAnchor,
    pub input_hit: HitRadius,
    pub output_hit: HitRadius,
    /// A wire's curve leaves its port horizontally by half the distance
    /// between its ends, but at least this many page units.
    pub wire_spread: f32,
    /// Screen points from a wire's curve that still hit it.
    pub wire_hit: f32,
    pub stub: StubStyle,
    pub stub_hit: HitRadius,
}

/// Zoom range every editor uses today (SC-65 and the Node View's own).
const ZOOM_LIMITS: ZoomLimits = ZoomLimits { min: 0.1, max: 3. };
/// Fit's zoom range and padding: the Node Material graph's first-show fit.
const FIT: FitStyle = FitStyle {
    margin: FitMargin::PadBounds(80.),
    zoom: ZoomLimits { min: 0.2, max: 1.5 },
};
/// The Schematic's port hover radius, in points.
const PORT_HIT: f32 = 7.;
/// The Node View's minimum curve spread, in page units.
const WIRE_SPREAD: f32 = 30.;
/// The Schematic's wire hover distance, in points.
const WIRE_HIT: f32 = 6.;
/// The Node View's stub hover radius, in points.
const STUB_HIT: f32 = 8.;

impl Default for CanvasStyle {
    fn default() -> Self {
        Self {
            zoom: ZOOM_LIMITS,
            fit: FIT,
            anchor: PanAnchor::Panel { inset: [0., 0.] },
            input_hit: HitRadius::Screen(PORT_HIT),
            output_hit: HitRadius::Screen(PORT_HIT),
            wire_spread: WIRE_SPREAD,
            wire_hit: WIRE_HIT,
            stub: StubStyle::Ring,
            stub_hit: HitRadius::Screen(STUB_HIT),
        }
    }
}
