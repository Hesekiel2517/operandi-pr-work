//! `Command::ModeButton`: a click on Vertices, Edges, Polygons or Items
//! with a tool on (LSW-26..39; Jason, 2026-12-30). The tool's result is
//! finished as its own undo step, the mode changes as the next one, and
//! the tool stays on without touching the mesh: its next use starts a new
//! result on what the new mode covers. The mode keys still drop the tool
//! (`Command::Mode`, mode_eligibility.rs).
use crate::click_start::waits_on_its_own;
use crate::tool_card::HandleKind;
use crate::{ActiveTask, Command, Editor, Falloff, Live, Mode, Result};

impl Editor {
    /// Finish the open tool, change the mode, and leave the tool ready for
    /// its next use. All on a staged copy, so a result that can't be
    /// finished leaves everything as it was and says why. A tool that
    /// can't work in the new mode, or can't be set aside now, ends as it
    /// does with the mode's key.
    pub(crate) fn dispatch_mode_button(&mut self, mode: Mode) -> Result<()> {
        let Some(restart) = self.mode_button_restart() else {
            return self.dispatch(Command::Mode(mode));
        };
        // Soft Drag and the Soft Selection tools' falloff isn't fitted to
        // the selection, so it holds; the others fit theirs again (LSW-24).
        let row_falloff = matches!(restart, Command::ActivatePreset(_))
            .then_some(self.spatial_falloff)
            .flatten()
            .filter(|f| matches!(f, Falloff::Screen(_) | Falloff::SoftSelection(_)));
        let mut staged = Box::new(self.clone());
        staged.drop_tool_then(Command::Mode(mode))?;
        let dropped = staged.clone();
        let started = staged.dispatch(restart).is_ok();
        // A primitive without a mesh to add to would bring a new one.
        let new_item = staged.scene.items.len() != dropped.scene.items.len();
        if started && !new_item && staged.rest_until_used(&dropped) {
            if row_falloff.is_some() {
                staged.spatial_falloff = row_falloff;
            }
            staged.session.kept_by_mode_button = true;
        } else {
            staged = dropped;
        }
        *self = *staged;
        Ok(())
    }

    /// `restart_command`, and also the tools that keep their own falloff
    /// or draft: here they start afresh.
    fn mode_button_restart(&self) -> Option<Command> {
        if let Some(restart) = self.restart_command() {
            return Some(restart);
        }
        if self.session.tweak_held || self.selection_start.is_some() {
            return None;
        }
        match self.session.active_task()? {
            ActiveTask::Pen => Some(Command::PenStart),
            ActiveTask::Live(_) if !self.kit_events_held() => self
                .session
                .preset
                .as_ref()
                .map(|p| Command::ActivatePreset(p.id.clone())),
            _ => None,
        }
    }

    fn kit_events_held(&self) -> bool {
        let live = self.session.live.as_ref();
        live.is_some_and(|live| live.kit_events.holding())
    }

    /// The tool that just started again shows nothing and changes nothing
    /// until it is used: the first click brings its handles back and
    /// starts the new result (LSW-34..36, 38; click_start.rs). Tools that already wait by
    /// their own press code stay as they are. False when the start changed
    /// the scene and can't be held back.
    fn rest_until_used(&mut self, dropped: &Editor) -> bool {
        let Some(live) = self.session.live.as_mut() else {
            return self.scene.items == dropped.scene.items;
        };
        if waits_for_its_press(live) {
            return self.scene.items == dropped.scene.items;
        }
        self.scene = live.base.clone();
        live.applied = false;
        live.identity_preview = None;
        live.preview_error = None;
        self.session.armed = Some(live.tool);
        true
    }
}

/// Tools whose own press starts a result (primitives, slices, Duplicate
/// tools, a kit's event tool and the ones that grab or paint without
/// handles), so there is nothing to hold back or hide.
fn waits_for_its_press(live: &Live) -> bool {
    let tool = live.tool;
    let no_handles = tool.card().handles.kind == HandleKind::None;
    waits_on_its_own(tool)
        || matches!(tool, crate::Tool::Kit(kit) if kit.hears_events())
        || (no_handles && !tool.shows_result_at_once())
}
