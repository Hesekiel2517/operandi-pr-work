//! Reset Falloff (FRS): one falloff's settings back to its type's starting
//! values, and the falloff fitted again. The tool, the other falloffs and
//! whatever was painted, drawn or picked for it stay.
use crate::{ActiveTask, Editor, Falloff, LinearFalloff, MixMode, Scene, Symmetry, Tool};

impl Falloff {
    /// This type with its starting settings (FRS-11), still in the same
    /// place: `Editor::reset_falloff` fits it.
    fn with_starting_settings(self) -> Self {
        match self {
            Self::Linear(f) => Self::Linear(LinearFalloff {
                start: f.start,
                end: f.end,
                ..Default::default()
            }),
            Self::Radial(f) => Self::Radial(crate::RadialFalloff {
                center: f.center,
                size: f.size,
                ..Default::default()
            }),
            Self::Cylinder(f) => Self::Cylinder(crate::CylinderFalloff {
                center: f.center,
                size: f.size,
                ..Default::default()
            }),
            // The pointer places these two, so they stay where they are.
            Self::Screen(f) => Self::Screen(crate::ScreenFalloff {
                center: f.center,
                ..Default::default()
            }),
            Self::Airbrush(f) => Self::Airbrush(crate::AirbrushFalloff {
                center: f.center,
                ..Default::default()
            }),
            Self::VertexMap(_) => Self::VertexMap(Default::default()),
            Self::Invert => Self::Invert,
            Self::Selection(_) => Self::Selection(Default::default()),
            Self::SoftSelection(_) => Self::SoftSelection(Default::default()),
            Self::Element(_) => Self::Element(Default::default()),
            Self::Coplanar(_) => Self::Coplanar(Default::default()),
            Self::Lasso(_) => Self::Lasso(Default::default()),
            Self::Noise(_) => Self::Noise(Default::default()),
            Self::Image(_) => Self::Image(Default::default()),
            Self::Path(_) => Self::Path(Default::default()),
            Self::Curvature(_) => Self::Curvature(Default::default()),
            Self::Random(_) => Self::Random(Default::default()),
            Self::Kit(f) => Self::Kit(f.kind().falloff()),
        }
    }

    /// Fitted to `scene`'s selection, or its whole mesh with nothing
    /// selected (FRS-21). With nothing to fit to, it stays where it is.
    fn fitted_again(self, scene: &Scene, symmetry: Symmetry) -> Self {
        let fitted = match self {
            Self::Linear(f) => f.fit_longest(scene, symmetry).map(Self::Linear),
            Self::Radial(f) => f.auto_size_with_symmetry(scene, symmetry).map(Self::Radial),
            Self::Cylinder(f) => f
                .auto_size_with_symmetry(scene, symmetry)
                .map(Self::Cylinder),
            _ => return self,
        };
        fitted.unwrap_or(self)
    }
}

impl LinearFalloff {
    /// Along the box's longest axis with Start (full effect) at its high
    /// end, as the Deform tools' own Linear falloff starts
    /// (`ToolPresetRow::fitted_falloff`).
    fn fit_longest(self, scene: &Scene, symmetry: Symmetry) -> crate::Result<Self> {
        let mut longest = self;
        let mut length = 0.;
        for axis in 0..3 {
            let fit = self.auto_size_with_symmetry(scene, axis, symmetry)?;
            let extent = fit.end[axis] - fit.start[axis];
            if extent > length {
                length = extent;
                longest = Self {
                    start: fit.end,
                    end: fit.start,
                    ..fit
                };
            }
        }
        Ok(longest)
    }
}

impl Editor {
    /// Falloff `layer` (0 is the active one) as Reset Falloff leaves it,
    /// with its Mix Mode. `None` when there is no such falloff.
    pub fn reset_falloff(&mut self, layer: usize) -> Option<(Falloff, MixMode)> {
        let falloff = match layer.checked_sub(1) {
            None => self.spatial_falloff?,
            Some(added) => self.added_falloffs.get(added)?.0,
        };
        let reset = falloff.with_starting_settings();
        let in_uv = self
            .session
            .live
            .as_ref()
            .is_some_and(|l| l.params.uv.is_some());
        let fitted = if self.draws_a_shape() {
            reset
        } else if in_uv {
            // UVT-132: placed in U and V, and without symmetry (UVT-136).
            match self.uv_tool_proxy() {
                Some(proxy) => reset.fitted_again(&proxy.scene, Symmetry::OFF),
                None => reset,
            }
        } else {
            reset.fitted_again(self.falloff_fit_scene(), self.active_symmetry())
        };
        Some((fitted, MixMode::default()))
    }

    /// A shape being drawn isn't in the mesh yet, so there is nothing to fit
    /// its falloff to.
    fn draws_a_shape(&self) -> bool {
        matches!(
            self.session.active_task(),
            Some(
                ActiveTask::Cone
                    | ActiveTask::Ellipsoid
                    | ActiveTask::Shape(_)
                    | ActiveTask::Live(Tool::Box | Tool::Sphere | Tool::Cylinder)
            )
        )
    }
}
