//! The numbers a canvas is tuned by. The three editors that move onto the
//! canvas (rig Schematic, material Node View board, Node Material graph)
//! each use slightly different ones today; each keeps its own preset next
//! to its code (`rigging/`, `nodes/`), so their look doesn't change when
//! they move. The canvas itself names no editor. `Default` is a neutral
//! style for tests and new canvases.
use eframe::egui::Color32;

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

/// When the Delete and Backspace keys reach the canvas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeyFocus {
    /// Only while the pointer is over it (the Node View).
    Hovered,
    /// While the pointer is over it or it has keyboard focus (the
    /// Schematic, which takes focus when clicked).
    HoveredOrFocused,
}

impl KeyFocus {
    /// Whether keys reach the canvas this frame.
    pub(crate) fn applies(self, hovered: bool, focused: bool) -> bool {
        match self {
            Self::Hovered => hovered,
            Self::HoveredOrFocused => hovered || focused,
        }
    }
}

/// How wide a wire is drawn, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum WireWidth {
    Fixed(f32),
    /// `base * zoom`, but at least `min`.
    Scaled {
        base: f32,
        min: f32,
    },
}

impl WireWidth {
    pub(crate) fn at(self, zoom: f32) -> f32 {
        match self {
            Self::Fixed(w) => w,
            Self::Scaled { base, min } => (base * zoom).max(min),
        }
    }
}

/// Colours and sizes the canvas draws with. Boxes, ports and wires bring
/// their own colours in the model; these are the canvas's own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PaintStyle {
    /// `None` leaves the panel's own background.
    pub background: Option<Color32>,
    pub wire_width: WireWidth,
    /// Selected wires and boxes, and the wire being drawn.
    pub accent: Color32,
    /// The wire being drawn while it is over a port that refuses it.
    pub refused: Color32,
    /// Stub rings and tails.
    pub stub: Color32,
    /// Port dots: `port_radius * zoom` points, at least `port_min`.
    pub port_radius: f32,
    pub port_min: f32,
    /// Port labels are left out below this zoom.
    pub label_min_zoom: f32,
    /// Title and label text size in page units, and the smallest size in
    /// points drawn at all.
    pub text_size: f32,
    pub text_min: f32,
    /// Box corner rounding in page units.
    pub corner: f32,
    /// The wire being drawn is a curve like a finished wire (true) or a
    /// straight line (false).
    pub drag_curve: bool,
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
    pub keys: KeyFocus,
    /// Escape cancels a drag. Off for every editor today; turning it on
    /// is a behaviour change that waits for the maintainer.
    pub escape_cancels: bool,
    /// While a box is dragged the canvas draws it (and its wires) where
    /// the pointer has taken it, so the level may apply the move only on
    /// `MoveEnded`.
    pub preview_move: bool,
    pub paint: PaintStyle,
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
/// A neutral dark look for tests and new canvases.
const PAINT: PaintStyle = PaintStyle {
    background: Some(Color32::from_gray(32)),
    wire_width: WireWidth::Fixed(2.),
    accent: Color32::from_rgb(240, 170, 40),
    refused: Color32::from_rgb(220, 70, 60),
    stub: Color32::from_gray(160),
    port_radius: 4.,
    port_min: 2.,
    label_min_zoom: 0.5,
    text_size: 12.,
    text_min: 6.,
    corner: 4.,
    drag_curve: true,
};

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
            keys: KeyFocus::Hovered,
            escape_cancels: false,
            preview_move: false,
            paint: PAINT,
        }
    }
}
