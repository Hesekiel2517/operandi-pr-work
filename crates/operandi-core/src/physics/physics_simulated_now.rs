//! The simulated scene at the current frame, for Freeze Simulation (cloth
//! and Dynamic Replicators). A command's result may depend only on the
//! scene and its arguments (docs/CODE_REVIEW.md), so Freeze can't rest on
//! whatever cache happens to be loaded: when the current frame isn't
//! cached and shown, it simulates a copy of the scene up to it, the same
//! frames the cache would hold (the solvers are deterministic).
use std::borrow::Cow;

use crate::{Editor, Result, Scene};

impl Editor {
    /// The scene with the simulation shown at its current frame: this one
    /// when `shown` finds it there and the frame is cached, otherwise a
    /// copy simulated up to that frame.
    pub(crate) fn physics_simulated_now(
        &self,
        shown: impl Fn(&Scene) -> bool,
    ) -> Result<Cow<'_, Scene>> {
        let frame = self.scene.time.current_frame();
        if self.physics_ready_at(frame) && shown(&self.scene) {
            return Ok(Cow::Borrowed(&self.scene));
        }
        let mut probe = Editor {
            scene: self.scene.clone(),
            ..Editor::default()
        };
        probe.physics_simulate_headless(Some(frame))?;
        Ok(Cow::Owned(probe.scene))
    }
}
