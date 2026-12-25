//! Work Plane Settings as a popover (Jason, 2026-12-25), with the Snapping
//! popover's frame and rules (UIC-62/64/181/185/187): it opens under the
//! mode bar's Work Plane button or at the pointer, the circle pins it, and
//! a pinned one comes back next launch. The position and rotation rows are
//! in `viewport/work_plane_moves.rs`.
use crate::prefs_file::PrefsFile;
use crate::snapping::{HeaderAction, PopoverState, popover_header, show_popover};
use crate::*;
use serde::{Deserialize, Serialize};

/// The same width as the Snapping popover.
const WIDTH: f32 = 300.;
/// Kept free above and below the rows, so a short window scrolls them
/// instead of cutting off the last ones.
const SCREEN_MARGIN: f32 = 60.;

/// The popover between frames.
#[derive(Default)]
pub(crate) struct WorkPlanePopover {
    /// `None` while closed.
    pub(crate) state: Option<PopoverState>,
    /// The pinned place last saved (or loaded).
    saved: PinnedPlace,
}

/// A pinned popover's place, so it comes back next launch (UIC-64).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PinnedPlace {
    version: u8,
    pinned_at: Option<[f32; 2]>,
}
impl Default for PinnedPlace {
    fn default() -> Self {
        Self {
            version: 1,
            pinned_at: None,
        }
    }
}
impl PrefsFile for PinnedPlace {
    const INVALID: &'static str = "Invalid Work Plane Settings place";
    fn valid(&self) -> bool {
        self.version == 1
            && self
                .pinned_at
                .is_none_or(|[x, y]| x.is_finite() && y.is_finite())
    }
}

impl Operandi {
    /// Open the settings at `at` (under the button), or at the pointer.
    /// Pressed again while open and not pinned, they close.
    pub(crate) fn open_work_plane_settings(&mut self, at: Option<Pos2>) {
        if self.close_unpinned_work_plane_settings() {
            return;
        }
        // UIC-181: one unpinned popover at a time.
        if self.snapping_options.is_some() && !self.snapping_pinned {
            self.close_snapping_options();
        }
        if self.panel_popovers.mesh_constraint.is_some()
            && !self.panel_popovers.mesh_constraint_pinned
        {
            self.close_mesh_constraint_popover();
        }
        if self.corner.properties.view.is_some() && !self.corner.properties.pinned {
            self.close_view_properties();
        }
        let pinned = self.work_plane_popover.state.is_some_and(|s| s.pinned);
        self.work_plane_popover.state = Some(PopoverState {
            at: at.unwrap_or(Pos2::new(f32::NAN, f32::NAN)),
            pinned,
            entered: false,
            // The click on the button isn't a click outside.
            opening: at.is_some(),
        });
    }

    /// UIC-181: another popover opens. Whether this one was open unpinned,
    /// and so closed.
    pub(crate) fn close_unpinned_work_plane_settings(&mut self) -> bool {
        let close = self.work_plane_popover.state.is_some_and(|s| !s.pinned);
        if close {
            self.work_plane_popover.state = None;
        }
        close
    }

    /// At launch: Snapping and Work Plane Settings come back where they
    /// were pinned (UIC-64). Mesh Constraint loads with its settings.
    pub(crate) fn restore_pinned_popovers(&mut self) {
        self.restore_snapping_popover();
        self.restore_work_plane_settings();
    }

    /// At launch: a popover pinned at the last quit comes back.
    pub(crate) fn restore_work_plane_settings(&mut self) {
        let saved = PinnedPlace::load(&self.environment.paths().work_plane_popover());
        self.work_plane_popover.state = saved.pinned_at.map(|[x, y]| PopoverState {
            at: Pos2::new(x, y),
            pinned: true,
            entered: false,
            opening: false,
        });
        self.work_plane_popover.saved = saved;
    }

    /// The popover, each frame it is open.
    pub(crate) fn work_plane_settings_window(&mut self, ctx: &Context) {
        if let Some(state) = self.work_plane_popover.state {
            let fallback = self.viewport_rect.left_top() + vec2(40., 40.);
            let click_off = self.ui_preferences.click_off();
            let next = show_popover(
                ctx,
                "work-plane-popover",
                state,
                fallback,
                click_off,
                |ui| self.work_plane_popover_ui(ui, state.pinned),
            );
            self.work_plane_popover.state = next.map(|s| PopoverState {
                opening: false,
                ..s
            });
        }
        self.save_work_plane_place(ctx);
    }

    /// Save where it is pinned, once a drag of it ends.
    fn save_work_plane_place(&mut self, ctx: &Context) {
        let pinned_at = self
            .work_plane_popover
            .state
            .filter(|s| s.pinned)
            .map(|s| [s.at.x, s.at.y]);
        if pinned_at == self.work_plane_popover.saved.pinned_at
            || ctx.input(|i| i.pointer.any_down())
        {
            return;
        }
        self.work_plane_popover.saved.pinned_at = pinned_at;
        if let Err(error) = self
            .work_plane_popover
            .saved
            .save(&self.environment.paths().work_plane_popover())
        {
            self.status = format!("Could not save where Work Plane Settings is pinned: {error}");
        }
    }

    /// UIC-181: no title bar (the button names it), only the pin circle;
    /// then the rows. Settings, not channels, so no status lights
    /// (UIC-112), as in the Snapping popover.
    fn work_plane_popover_ui(&mut self, ui: &mut Ui, pinned: bool) -> HeaderAction {
        use crate::form::rows;
        // Before the strip is drawn: it moves where the next row goes.
        // Without it the rows stop at egui's default popup height, which
        // hides the last section.
        let height = ui.ctx().content_rect().height() - SCREEN_MARGIN;
        ui.set_max_height(height.max(SCREEN_MARGIN));
        ui.set_width(WIDTH);
        ui.spacing_mut().item_spacing.y = 2.;
        let action = popover_header(ui, pinned);
        ScrollArea::vertical().show(ui, |ui| {
            rows::plain(|| {
                rows::scope(ui, "work-plane-settings", |ui| {
                    self.work_plane_placement_rows(ui);
                    self.work_plane_settings_rows(ui);
                    rows::section(ui, "Display", false, |ui| {
                        self.work_plane_display_rows(ui);
                    });
                });
            });
        });
        action
    }

    /// Fixed, Plane, Align to Selection and Reset.
    fn work_plane_placement_rows(&mut self, ui: &mut Ui) {
        use crate::form::rows;
        let mut plane = self.editor.scene.workplane.clone();
        rows::check(ui, "Fixed", &mut plane.fixed)
            .on_hover_text("Keep the work plane where it is instead of following the view");
        // UIC-113: a choice is a dropdown here; picking a plane fixes it.
        let mut axis = if plane.fixed {
            plane.plane
        } else {
            self.actual_plane()
        };
        let shown = axis;
        rows::choice_d(
            ui,
            "Plane",
            &mut axis,
            &shown,
            &[(0, "XZ"), (1, "YZ"), (2, "XY")],
            "The major plane the work plane lies in",
        );
        if axis != shown {
            plane.plane = axis;
            plane.fixed = true;
            plane.rotation = None;
        }
        // UIC-04/160: the tooltips use the editable shortcuts, and the
        // buttons run the same commands as those keys.
        let align = rows::button(ui, "Align to Selection")
            .on_hover_text(format!(
                "Align to Selection{}\nFits the selection or visible polygons",
                self.shortcut("Align Work Plane to Selection"),
            ))
            .clicked();
        let reset = rows::button(ui, "Reset / Automatic")
            .on_hover_text(format!(
                "Reset / Automatic{}\nRestores the view-following plane",
                self.shortcut("Reset Work Plane"),
            ))
            .clicked();
        if reset || (!plane.fixed && self.editor.scene.workplane.fixed) {
            self.execute("operandi.workPlane.reset");
        } else if align {
            self.execute(operandi_core::workplane_fit::ALIGN_TO_SELECTION);
        } else if plane != self.editor.scene.workplane {
            self.set_workplane(plane, "Work plane set");
        }
    }

    /// What draws. Work Plane Opacity is the popover's last row (Jason,
    /// 2026-12-25), the same setting as in Preferences > Display.
    fn work_plane_display_rows(&mut self, ui: &mut Ui) {
        use crate::form::{Unit, rows};
        rows::check(ui, "Ground Grid", &mut self.display.settings.drawing.grid)
            .on_hover_text("Draw the ground grid in this view");
        rows::check(ui, "Ground X/Z Axes", &mut self.ground_axes).on_hover_text(
            "World X and Z axes, fading toward the viewport edges. Independent of workplane opacity.",
        );
        rows::check(ui, "Work Plane Axes", &mut self.axes)
            .on_hover_text("Draw the work plane's own axes");
        rows::check(ui, "Actual Plane Badge", &mut self.plane_widget)
            .on_hover_text("Show which plane the work plane is on");
        let before = self.viewport_preferences;
        let v = &mut self.viewport_preferences;
        rows::check(ui, "Show Work Plane", &mut v.workplane_display)
            .on_hover_text("Draw the work plane's own grid, apart from the ground grid");
        rows::number_d(
            ui,
            "Work Plane Opacity",
            &mut v.workplane_opacity,
            crate::viewport_preferences::ViewportPreferences::default().workplane_opacity,
            Unit::Percent,
            0..=100,
            "How strongly the work plane grid draws. Ground grid and tool handles are unaffected.",
        );
        if self.viewport_preferences != before
            && let Err(error) = self
                .viewport_preferences
                .save(&self.environment.paths().viewport_display())
        {
            self.status =
                format!("Work plane display changed; could not save display preference: {error}");
        }
    }
}
