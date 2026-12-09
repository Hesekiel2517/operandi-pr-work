//! Host-owned widget lifetimes. Lane B provides a nonblocking callback
//! adapter and lane C validates and publishes the resolved edits.
mod content;
mod input;
#[cfg(test)]
mod tests;

use crate::unavailable::{self, Gate};
use eframe::egui::{Id, Key, Ui, ViewportId};
use operandi_core::Editor;
use operandi_kit_api::fixture::{ChannelEdit, Reply, Request, Response, Target};
use operandi_kit_api::identity::{
    KitGeneration, RequestStamp, Sequence, SnapshotBasis, ViewInstance, WidgetId,
};
use operandi_kit_api::interaction::{Button, Input, Modifiers};
use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    time::{Duration, Instant},
};

/// The queue retains order for presses, releases and keys. Consecutive motion
/// is replaceable. The phase 2 brief gives final replies 250 ms.
const MAX_WAITING_EVENTS: usize = 16;
const PREVIEW_FRAMES: u64 = 2;
const REPLY_DEADLINE: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum Surface {
    Panel,
    View(u32),
}

/// Checked on the UI thread before sending any callback. Keys here are
/// unmodified logical keys. App shortcuts retain the other combinations.
#[derive(Default)]
pub(crate) struct Gestures {
    pub(crate) pointer: Vec<Button>,
    pub(crate) wheel: bool,
    pub(crate) keys: Vec<Key>,
    pub(crate) text: bool,
}

/// Each method must return without waiting for a worker. The adapter scopes
/// requests to the sender/callback registered at enable and owns sequence
/// allocation across all contributions in that generation.
pub(crate) trait Backend {
    fn snapshot(&mut self, editor: &Editor) -> Option<SnapshotBasis>;
    fn sequence(&mut self) -> Result<Sequence, String>;
    fn send(&mut self, request: Request) -> Result<(), String>;
    fn poll(&mut self, stamp: RequestStamp) -> Result<Option<Response>, String>;
    /// Revoke pending work for this instance and deliver the loss notification
    /// when the worker is still available. This never authorizes a reply.
    fn cancel(&mut self, target: Target, reason: Input);
    /// Lane C rechecks the current revision, rights and command arguments.
    fn commit(
        &mut self,
        editor: &mut Editor,
        target: &Target,
        edit: ChannelEdit,
    ) -> Result<(), String>;
}

struct Registration {
    generation: KitGeneration,
    gestures: Gestures,
    initial: content::Content,
    backend: Box<dyn Backend>,
}

#[derive(Default)]
pub(crate) struct Host {
    registrations: HashMap<bool, HashMap<String, Registration>>,
    instances: HashMap<(ViewportId, Surface, Id), Instance>,
    next_instance: u64,
}

struct Instance {
    registration: (bool, String),
    target: Target,
    seen: bool,
    content: content::Content,
    settled: content::Content,
    preview_until: Option<u64>,
    capture: Option<Button>,
    focus: Option<Id>,
    basis: Option<SnapshotBasis>,
    queued: VecDeque<(Input, Modifiers)>,
    pending: Option<(Request, Instant)>,
    release_at: Option<Instant>,
    field_drafts: BTreeMap<String, crate::form::Value>,
}

impl Host {
    /// Activation supplies one validated initial form per panel or view.
    /// API 1–3 registrations never call this path.
    #[allow(dead_code, reason = "Called by lane B's API 4 activation adapter")]
    pub(crate) fn register(
        &mut self,
        panel: bool,
        id: String,
        generation: KitGeneration,
        gestures: Gestures,
        initial: Reply,
        backend: Box<dyn Backend>,
    ) -> Result<(), String> {
        if !id
            .split_once('.')
            .is_some_and(|(kit, local)| !kit.is_empty() && !local.is_empty())
        {
            return Err("A kit widget needs a qualified panel or view ID".into());
        }
        let registrations = self.registrations.entry(panel).or_default();
        if registrations.contains_key(&id) {
            return Err(format!("Kit widget {id} is already registered"));
        }
        let (initial, edit) = content::Content::validate(initial)?;
        if edit.is_some() {
            return Err("An initial widget form cannot edit the document".into());
        }
        registrations.insert(
            id,
            Registration {
                generation,
                gestures,
                initial,
                backend,
            },
        );
        Ok(())
    }

    #[allow(dead_code, reason = "Called by lane B on generation revocation")]
    pub(crate) fn revoke(&mut self, kit: &str, generation: KitGeneration) {
        let owns = |id: &str| id.split_once('.').is_some_and(|(owner, _)| owner == kit);
        self.instances.retain(|_, instance| {
            let registration = self
                .registrations
                .get_mut(&instance.registration.0)
                .and_then(|entries| entries.get_mut(&instance.registration.1));
            if let Some(registration) = registration
                && owns(&instance.registration.1)
                && registration.generation == generation
            {
                instance.cancel(&mut *registration.backend, Input::CaptureLost);
                return false;
            }
            true
        });
        self.registrations.retain(|_, registrations| {
            registrations
                .retain(|id, registration| !owns(id) || registration.generation != generation);
            !registrations.is_empty()
        });
    }

    pub(crate) fn has_view(&self, id: &str) -> bool {
        self.registrations
            .get(&false)
            .is_some_and(|entries| entries.contains_key(id))
    }

    fn show(
        &mut self,
        ui: &mut Ui,
        surface: Surface,
        id: &str,
        unavailable: Option<&str>,
        editor: &mut Editor,
        text_editors: &mut std::collections::HashSet<Id>,
    ) -> Option<Result<(), String>> {
        let panel = surface == Surface::Panel;
        let registration = self.registrations.get_mut(&panel)?.get_mut(id)?;
        let registration_key = (panel, id.to_owned());
        let ui_id = ui.make_persistent_id(("kit-widget", id, surface));
        let key = (ui.ctx().viewport_id(), surface, ui_id);
        // Layout reparenting creates a fresh instance. Revoke the former
        // capture before the new viewport routes any events.
        self.instances.retain(|old, instance| {
            if *old != key && old.1 == surface && instance.registration == registration_key {
                instance.cancel(&mut *registration.backend, Input::CaptureLost);
                return false;
            }
            true
        });
        let instance = self.instances.entry(key).or_insert_with(|| {
            self.next_instance += 1;
            Instance {
                registration: registration_key,
                target: Target::Widget {
                    view: ViewInstance(self.next_instance),
                    widget: WidgetId(self.next_instance),
                },
                seen: false,
                content: registration.initial.clone(),
                settled: registration.initial.clone(),
                preview_until: None,
                capture: None,
                focus: None,
                basis: None,
                queued: VecDeque::new(),
                pending: None,
                release_at: None,
                field_drafts: BTreeMap::new(),
            }
        });
        instance.seen = true;
        Some(instance.show(ui, ui_id, registration, unavailable, editor, text_editors))
    }

    fn finish_frame(&mut self) {
        self.instances.retain(|_, instance| {
            if std::mem::take(&mut instance.seen) {
                return true;
            }
            if let Some(registration) = self
                .registrations
                .get_mut(&instance.registration.0)
                .and_then(|entries| entries.get_mut(&instance.registration.1))
            {
                instance.cancel(&mut *registration.backend, Input::CaptureLost);
            }
            false
        });
    }
}

impl Instance {
    fn show(
        &mut self,
        ui: &mut Ui,
        id: Id,
        registration: &mut Registration,
        unavailable: Option<&str>,
        editor: &mut Editor,
        text_editors: &mut std::collections::HashSet<Id>,
    ) -> Result<(), String> {
        let backend = &mut *registration.backend;
        let prior_focus = self.focus;
        let basis = backend.snapshot(editor);
        if let Some(previous) = self.basis {
            let document_changed =
                basis.is_none_or(|current| current.document != previous.document);
            let editing = self.capture.is_some()
                || self.pending.is_some()
                || !self.queued.is_empty()
                || !self.field_drafts.is_empty();
            if document_changed
                || editing && basis.is_some_and(|current| current.revision != previous.revision)
            {
                release_focus(ui, self.focus);
                self.cancel(backend, Input::Cancel);
            }
            if document_changed {
                self.content = registration.initial.clone();
                self.settled = registration.initial.clone();
            }
        }
        self.basis = basis;
        let frame = ui.ctx().cumulative_frame_nr();
        if self.preview_until.is_some_and(|expiry| frame > expiry) {
            self.preview_until = None;
            self.content = self.settled.clone();
        }
        // UIC-117: every unavailable widget shows why it is greyed.
        let why = unavailable.or(unavailable::unless(
            basis.is_some(),
            "Open a document to use this widget",
        ));
        let enabled = why.is_none()
            && ui.is_enabled()
            && ui.input(|i| i.focused && !i.viewport().close_requested());
        let result = ui
            .gated_ui(why, |ui| {
                let focus_lost = self.capture.is_none()
                    && self.focus.is_some_and(|id| !ui.memory(|m| m.has_focus(id)));
                if !enabled || focus_lost {
                    release_focus(ui, self.focus);
                    if self.capture.is_some() || self.focus.is_some() {
                        self.cancel(backend, Input::FocusLost);
                    }
                }
                if !enabled && (self.pending.is_some() || !self.queued.is_empty()) {
                    self.cancel(backend, Input::CaptureLost);
                }
                let canvas = self.content.draw(ui, id);
                if !enabled {
                    self.content
                        .controls(ui, id, text_editors, &mut self.field_drafts);
                    return Ok(());
                }
                self.route(ui, &canvas, &registration.gestures, backend)?;
                for event in self
                    .content
                    .controls(ui, id, text_editors, &mut self.field_drafts)
                {
                    self.queue(event, Modifiers::default())?;
                }
                let had_reply_pending = self.pending.is_some();
                if let Some(basis) = basis {
                    self.advance(backend, registration.generation, basis, editor, frame)?;
                }
                if had_reply_pending || self.pending.is_some() || self.preview_until.is_some() {
                    ui.ctx().request_repaint();
                }
                Ok(())
            })
            .inner;
        if result.is_err() {
            release_focus(ui, self.focus);
            self.cancel(backend, Input::CaptureLost);
            ui.ctx().request_repaint();
        }
        if self.focus.is_none() {
            release_focus(ui, prior_focus);
        }
        result
    }

    fn cancel(&mut self, backend: &mut dyn Backend, reason: Input) {
        self.capture = None;
        self.focus = None;
        self.content = self.settled.clone();
        self.preview_until = None;
        self.queued.clear();
        self.field_drafts.clear();
        self.pending = None;
        self.release_at = None;
        backend.cancel(self.target.clone(), reason);
    }

    fn finishing_drag(&self) -> bool {
        self.release_at.is_some()
    }

    fn queue(&mut self, input: Input, modifiers: Modifiers) -> Result<(), String> {
        if matches!(&input, Input::Motion { .. })
            && let Some((previous @ Input::Motion { .. }, previous_modifiers)) =
                self.queued.back_mut()
        {
            *previous = input;
            *previous_modifiers = modifiers;
            return Ok(());
        }
        if self.queued.len() == MAX_WAITING_EVENTS {
            return Err("Kit widget input queue is full".into());
        }
        if matches!(input, Input::Release { .. }) {
            self.release_at = Some(Instant::now());
        }
        self.queued.push_back((input, modifiers));
        Ok(())
    }

    fn advance(
        &mut self,
        backend: &mut dyn Backend,
        generation: KitGeneration,
        basis: SnapshotBasis,
        editor: &mut Editor,
        frame: u64,
    ) -> Result<(), String> {
        if self
            .release_at
            .is_some_and(|release| release.elapsed() >= REPLY_DEADLINE)
        {
            return Err("Kit widget did not finish the drag in time".into());
        }
        if let Some((request, sent)) = &self.pending {
            if sent.elapsed() >= REPLY_DEADLINE {
                return Err("Kit widget did not reply in time".into());
            }
            let Some(response) = backend.poll(request.stamp)? else {
                return Ok(());
            };
            let finished_drag = matches!(request.input, Input::Release { .. });
            let edited = self.accept(backend, response, editor, frame)?;
            if finished_drag {
                self.release_at = None;
            }
            self.pending = None;
            if edited {
                // Queued input described the previous document revision.
                self.queued.clear();
                self.release_at = None;
                self.basis = backend.snapshot(editor);
                return Ok(());
            }
        }
        if let Some((input, modifiers)) = self.queued.pop_front() {
            let stamp = RequestStamp {
                generation,
                document: basis.document,
                sequence: backend.sequence()?,
            };
            let request = Request {
                stamp,
                basis,
                target: self.target.clone(),
                modifiers,
                input,
            };
            backend.send(request.clone())?;
            self.pending = Some((request, Instant::now()));
        }
        Ok(())
    }

    fn accept(
        &mut self,
        backend: &mut dyn Backend,
        response: Response,
        editor: &mut Editor,
        frame: u64,
    ) -> Result<bool, String> {
        let Some((request, _)) = &self.pending else {
            return Ok(false);
        };
        if response.stamp != request.stamp {
            return Err("Kit widget reply has the wrong request stamp".into());
        }
        let (content, edit) = content::Content::validate(response.body)?;
        let edited = edit.is_some();
        if let Some(edit) = edit {
            // Drag previews stay in the widget. Only a completed gesture or
            // discrete activation may pass an edit to the command path (UIC-225).
            if edit.basis != request.basis
                || !matches!(
                    request.input,
                    Input::Release { .. }
                        | Input::Key { pressed: true, .. }
                        | Input::Property { .. }
                )
                || self.capture.is_some()
            {
                return Err("Kit widget edit does not match a completed gesture".into());
            }
            backend.commit(editor, &request.target, edit)?;
        }
        if matches!(request.input, Input::Press { .. } | Input::Motion { .. }) {
            self.preview_until = Some(frame.saturating_add(PREVIEW_FRAMES));
        } else {
            self.preview_until = None;
            self.settled = content.clone();
        }
        self.content = content;
        Ok(edited)
    }
}

fn release_focus(ui: &Ui, id: Option<Id>) {
    if let Some(id) = id {
        ui.memory_mut(|m| m.surrender_focus(id));
        if ui.ctx().dragged_id() == Some(id) {
            ui.ctx().stop_dragging();
        }
    }
}

impl crate::Operandi {
    pub(crate) fn kit_widget_ui(&mut self, ui: &mut Ui, surface: Surface, id: &str) -> bool {
        // UIC-71: layout management owns pointer and keyboard in build mode.
        let unavailable = unavailable::first([
            unavailable::unless(
                !self.dots.build_mode,
                "Exit UI Build Mode to use this widget",
            ),
            unavailable::unless(!self.menu_owned_input, "Close the menu to use this widget"),
            unavailable::unless(
                !self.modal_owned_input,
                "Close the dialog to use this widget",
            ),
        ]);
        match self.kit_ui.widgets.show(
            ui,
            surface,
            id,
            unavailable,
            &mut self.editor,
            &mut self.text_editors,
        ) {
            Some(Ok(())) => true,
            Some(Err(problem)) => {
                self.status = problem;
                true
            }
            None => false,
        }
    }

    pub(crate) fn finish_kit_widget_frame(&mut self) {
        self.kit_ui.widgets.finish_frame();
    }
}
