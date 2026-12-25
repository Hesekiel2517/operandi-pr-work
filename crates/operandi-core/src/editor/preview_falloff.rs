//! The live tool under a falloff from a kit (`kits/kit_falloff_weights.rs`).
//!
//! Working out weights may take a kit longer than a frame. In the app a
//! preview takes the last weights there are and the newest ones are shown
//! when they come. Apply and Drop wait for them instead, so what is kept is
//! what the values say.
use super::*;
use crate::Falloff;
use crate::kits::kit_falloff_weights::sparing;

impl Editor {
    /// Previews `p`; with `spare` it does without weights a kit still has to
    /// work out, and remembers that it did.
    pub(super) fn preview_sparing(
        &mut self,
        spare: bool,
        p: Parameters,
        apply: bool,
    ) -> Result<()> {
        let (shown, owed) = sparing(spare, || self.preview_now(p, apply));
        self.session.falloff_owed = owed;
        shown
    }

    /// Whether the tool falloff has a kit's falloff in it.
    pub fn uses_kit_falloff(&self) -> bool {
        let added = self.added_falloffs.iter().map(|(falloff, _)| falloff);
        self.spatial_falloff
            .iter()
            .chain(added)
            .any(|falloff| matches!(falloff, Falloff::Kit(_)))
    }

    /// Whether the live tool did without weights a kit had to work out.
    pub(crate) fn owes_kit_weights(&self) -> bool {
        self.session.falloff_owed
    }

    /// Shows the live tool again when it did without weights that are there
    /// now. Part of the edit that asked for them, so not a step of its own
    /// in the tool's undo.
    pub(crate) fn show_kit_weights(&mut self) -> Result<()> {
        if !std::mem::take(&mut self.session.falloff_owed) {
            return Ok(());
        }
        let Some(live) = self.session.live.as_ref().filter(|live| live.applied) else {
            return Ok(());
        };
        let p = live.params.clone();
        let tweaks = std::mem::take(&mut self.session.tweaks);
        let shown = self.dispatch(Command::Preview(p));
        self.session.tweaks = tweaks;
        shown
    }

    /// Before the live tool's result is kept: waits for the weights it did
    /// without.
    pub(crate) fn settle_kit_falloff(&mut self) -> Result<()> {
        let Some(live) = self.session.live.as_ref() else {
            self.session.falloff_owed = false;
            return Ok(());
        };
        if !self.session.falloff_owed {
            return Ok(());
        }
        let p = live.params.clone();
        self.preview_sparing(false, p, false)
    }
}
