//! Undo for the transient tool falloff. Mesh Stack falloffs are scene data.
use crate::tools::mid_tool_undo::TweakState;
use crate::{Command, Editor, Falloff, LinearFalloff, MixMode, RadialFalloff, Result, Scene};
use std::collections::BTreeMap;
use std::sync::Arc;

pub(crate) const LABEL: &str = "Edit Falloff";

#[derive(Clone, PartialEq)]
pub(crate) struct FalloffState {
    field: Option<Falloff>,
    added: Vec<(Falloff, MixMode)>,
    mix: MixMode,
    element: Option<crate::TweakGrab>,
    stamps: BTreeMap<(usize, u64), Arc<Vec<f64>>>,
    path: Vec<glam::DVec3>,
    outline: Arc<Vec<glam::DVec2>>,
    image: Option<(String, Arc<crate::GrayImage>)>,
    linear: LinearFalloff,
    radial: RadialFalloff,
}

impl FalloffState {
    pub(crate) fn capture(editor: &Editor) -> Self {
        Self {
            field: editor.spatial_falloff,
            added: editor.added_falloffs.clone(),
            mix: editor.spatial_falloff_mix,
            element: editor.falloff_element,
            stamps: editor.falloff_stamps.clone(),
            path: editor.falloff_path.clone(),
            outline: editor.falloff_outline.clone(),
            image: editor.falloff_image.clone(),
            linear: editor.linear_falloff_preset,
            radial: editor.radial_falloff_preset,
        }
    }

    pub(crate) fn restore(&self, editor: &mut Editor) {
        editor.spatial_falloff = self.field;
        editor.added_falloffs = self.added.clone();
        editor.spatial_falloff_mix = self.mix;
        editor.falloff_element = self.element;
        editor.falloff_stamps = self.stamps.clone();
        editor.falloff_path = self.path.clone();
        editor.falloff_outline = self.outline.clone();
        editor.falloff_image = self.image.clone();
        editor.linear_falloff_preset = self.linear;
        editor.radial_falloff_preset = self.radial;
        editor.remember_tool_curves();
    }
}

#[derive(Clone, PartialEq)]
pub struct FalloffChange {
    pub(crate) before: Arc<FalloffState>,
    pub(crate) after: Arc<FalloffState>,
}

#[derive(Clone, PartialEq)]
pub(crate) struct FalloffEdit {
    before: Arc<FalloffState>,
    scene: Scene,
    tweak: Option<TweakState>,
}

/// The tool falloff a scene was left with. The falloff follows the person
/// from scene to scene (document_state.rs), but a new or opened scene starts
/// with none, and one with a saved Curve brings its own. Without this the
/// scene left behind had lost its falloff on return (2026-12-29).
#[derive(Clone, PartialEq)]
pub(crate) struct FalloffLeft {
    state: FalloffState,
    weight_map: Option<String>,
}

impl Editor {
    /// The falloff to leave with `scene`; one with a Curve is in the scene
    /// already.
    pub(crate) fn falloff_to_leave(&self, scene: &Scene) -> Option<Box<FalloffLeft>> {
        (self.spatial_falloff.is_some() && scene.tool_curve_stack.is_none()).then(|| {
            Box::new(FalloffLeft {
                state: FalloffState::capture(self),
                weight_map: self.selected_weight_map.clone(),
            })
        })
    }

    /// Before a new or opened scene takes this one's place on screen.
    pub fn leave_falloff_with_scene(&mut self) {
        self.history.falloff_left = self.falloff_to_leave(&self.scene);
    }

    /// Back in a scene: its own falloff, unless one followed the person here.
    pub(crate) fn take_back_falloff(&mut self) {
        let Some(left) = self.history.falloff_left.take() else {
            return;
        };
        if self.spatial_falloff.is_some() {
            return;
        }
        left.state.restore(self);
        if self.selected_weight_map.is_none() {
            self.selected_weight_map = left.weight_map;
        }
    }

    /// UIC-53. Keep one starting snapshot for a multi-field change or
    /// a held gesture. The caller that opens it owns its completion.
    pub fn begin_falloff_edit(&mut self) -> bool {
        if self.history.falloff_edit.is_some() {
            return false;
        }
        let before = Arc::new(FalloffState::capture(self));
        self.history.falloff_edit = Some(Arc::new(FalloffEdit {
            tweak: self.falloff_tweak_snapshot(before.clone()),
            before,
            scene: self.scene.clone(),
        }));
        true
    }

    pub fn finish_falloff_edit(&mut self) {
        let Some(edit) = self.history.falloff_edit.take().map(Arc::unwrap_or_clone) else {
            return;
        };
        let after = Arc::new(FalloffState::capture(self));
        if edit.before == after {
            return;
        }
        if self.falloff_shapes_live_result() {
            // UIC-78: the edit reshaped the live Spike or Bridge result,
            // which stays one undo step.
            self.join_falloff_to_live_step(FalloffChange {
                before: edit.before,
                after,
            });
        } else if let Some(tweak) = edit.tweak {
            // #743: store the matching mesh preview and repeat state in the
            // same in-tool step as the falloff settings.
            self.keep_falloff_tweak(tweak);
        } else {
            self.record_step(
                LABEL.into(),
                edit.scene,
                Some(FalloffChange {
                    before: edit.before,
                    after,
                }),
            );
        }
    }

    /// The last Apply of Spike or Bridge is live and a falloff edit
    /// reshapes it (FO-14, FET-10).
    fn falloff_shapes_live_result(&self) -> bool {
        self.spike_result_live() || self.bridge_result_live()
    }

    pub(super) fn reshape_live_result(&mut self) -> Result<()> {
        self.reshape_live_spike()?;
        self.reshape_live_bridge()
    }

    /// Makes the newest undo step also take back (and redo) `change`.
    fn join_falloff_to_live_step(&mut self, change: FalloffChange) {
        let Some(step) = self.history.undo.last_mut().map(Arc::make_mut) else {
            return;
        };
        step.join_falloff(change);
        self.history.history_serial = self.history.history_serial.wrapping_add(1);
        self.history.history_mark += 1;
    }

    /// Soft Drag places its center as part of the transform press, like
    /// an Element pick. The placement itself is not a falloff edit.
    pub fn forget_falloff_edit(&mut self) {
        self.history.falloff_edit = None;
    }

    /// The painted weight of point `v` before the stroke under way.
    pub fn weight_before_stroke(&self, layer: usize, item: u64, v: usize) -> f64 {
        self.history
            .falloff_edit
            .as_ref()
            .and_then(|edit| edit.before.stamps.get(&(layer, item)))
            .and_then(|weights| weights.get(v))
            .copied()
            .unwrap_or(0.)
    }

    pub fn falloff_edit_pending(&self) -> bool {
        self.history.falloff_edit.is_some()
    }

    pub fn cancel_falloff_edit(&mut self) -> Result<()> {
        if let Some(edit) = self.history.falloff_edit.take().map(Arc::unwrap_or_clone) {
            if self.falloff_shapes_live_result() {
                edit.before.restore(self);
                self.reshape_live_result()?;
            } else if let Some(tweak) = edit.tweak {
                self.restore_snapshot(tweak)?;
            } else {
                edit.before.restore(self);
            }
            self.revision = self.revision.wrapping_add(1);
        }
        Ok(())
    }

    pub(super) fn dispatch_falloff_edit(&mut self, cmd: Command) -> Result<()> {
        let reweight =
            self.session.last_transform_step.is_some() && self.falloff_edit_changes_weights(&cmd);
        // FSD-23: switching the falloff off leaves the mesh as it is.
        let switched_off =
            self.spatial_falloff.is_some() && matches!(&cmd, Command::SpatialFalloff(None));
        // Element picks are transform input, like picking the action center.
        let tracked = !matches!(&cmd, Command::FalloffElementPick(_));
        let started = tracked && self.begin_falloff_edit();
        if tracked {
            // The nested Preview belongs to the falloff edit, including
            // when it changes the mesh without changing the tool fields.
            self.without_preview_tweak(|editor| editor.dispatch_falloff(cmd))?;
        } else {
            self.dispatch_falloff(cmd)?;
        }
        if switched_off {
            self.end_transform_total();
        } else if reweight {
            self.reapply_transform_falloff()?;
        }
        self.remember_tool_curves();
        if started && !self.session.tweak_held {
            self.finish_falloff_edit();
        }
        Ok(())
    }
}
