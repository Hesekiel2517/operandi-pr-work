//! Synchronous routing using the declaration, ahead of any worker reply.
use super::content::{Canvas, MAX_TEXT_BYTES};
use super::{Backend, Gestures, Instance, release_focus};
use eframe::egui::{self, Event, Pos2, Ui};
use operandi_kit_api::interaction::{Button, Input, Modifiers, WheelUnit};

impl Instance {
    pub(super) fn route(
        &mut self,
        ui: &Ui,
        canvas: &Canvas,
        gestures: &Gestures,
        backend: &mut dyn Backend,
    ) -> Result<(), String> {
        let focused = canvas.regions.iter().find(|region| region.has_focus());
        if let Some(region) = focused {
            self.focus = Some(region.id);
        }
        let filter = egui::EventFilter {
            horizontal_arrows: gestures
                .keys
                .iter()
                .any(|key| matches!(key, egui::Key::ArrowLeft | egui::Key::ArrowRight)),
            vertical_arrows: gestures
                .keys
                .iter()
                .any(|key| matches!(key, egui::Key::ArrowUp | egui::Key::ArrowDown)),
            ..Default::default()
        };
        let (events, mut pointer, mut mods) =
            ui.input(|i| (i.events.clone(), i.pointer.latest_pos(), i.modifiers));
        let mut consumed = Vec::new();
        let mut wheel = false;
        for (index, event) in events.iter().enumerate() {
            match event {
                Event::PointerMoved(pos) | Event::PointerButton { pos, .. } => pointer = Some(*pos),
                _ => {}
            }
            match event {
                Event::PointerButton { modifiers, .. }
                | Event::Key { modifiers, .. }
                | Event::MouseWheel { modifiers, .. } => mods = *modifiers,
                _ => {}
            }
            if matches!(
                event,
                Event::Key {
                    key: egui::Key::Escape,
                    pressed: true,
                    ..
                }
            ) && (self.capture.is_some() || self.finishing_drag())
            {
                release_focus(ui, self.focus);
                self.cancel(backend, Input::Cancel);
                ui.ctx().request_repaint();
                consumed.push(index);
                continue;
            }
            if matches!(event, Event::PointerGone) && self.capture.is_some() {
                release_focus(ui, self.focus);
                self.cancel(backend, Input::CaptureLost);
                ui.ctx().request_repaint();
                continue;
            }
            if let Some(input) = self.translate(event, canvas, gestures, pointer) {
                wheel |= matches!(input, Input::Wheel { .. });
                consumed.push(index);
                self.queue(input, modifiers(mods))?;
            }
        }
        if let Some(id) = self.focus {
            ui.memory_mut(|memory| memory.set_focus_lock_filter(id, filter));
        }
        if !consumed.is_empty() {
            ui.input_mut(|input| {
                for index in consumed.into_iter().rev() {
                    input.events.remove(index);
                }
                if wheel {
                    input.smooth_scroll_delta = egui::Vec2::ZERO;
                    input.raw_scroll_delta = egui::Vec2::ZERO;
                }
            });
        }
        Ok(())
    }

    fn translate(
        &mut self,
        event: &Event,
        canvas: &Canvas,
        gestures: &Gestures,
        pointer: Option<Pos2>,
    ) -> Option<Input> {
        let local = |p: Pos2| {
            [
                (p.x - canvas.area.left()) as f64,
                (p.y - canvas.area.top()) as f64,
            ]
        };
        match event {
            Event::PointerButton {
                pos,
                button: raw,
                pressed,
                ..
            } => {
                let button = button(*raw)?;
                if *pressed
                    && self.capture.is_none()
                    && !self.finishing_drag()
                    && gestures.pointer.contains(&button)
                {
                    let region = canvas.regions.iter().rev().find(|region| {
                        region.interact_rect.contains(*pos) && region.contains_pointer()
                    })?;
                    region.request_focus();
                    region.ctx.set_dragged_id(region.id);
                    self.focus = Some(region.id);
                    self.capture = Some(button);
                    Some(Input::Press {
                        point: local(*pos),
                        button,
                    })
                } else if !pressed && self.capture == Some(button) {
                    self.capture = None;
                    if let Some(id) = self.focus {
                        let ctx = &canvas.response.ctx;
                        if ctx.dragged_id() == Some(id) {
                            ctx.stop_dragging();
                        }
                        // The completed drag still owns keyboard focus when
                        // the release is outside its original hit rectangle.
                        ctx.memory_mut(|memory| memory.request_focus(id));
                    }
                    Some(Input::Release {
                        point: local(*pos),
                        button,
                    })
                } else {
                    None
                }
            }
            Event::PointerMoved(pos) if self.capture.is_some() => {
                Some(Input::Motion { point: local(*pos) })
            }
            Event::MouseWheel { delta, unit, .. }
                if gestures.wheel
                    && self.capture.is_none()
                    && !self.finishing_drag()
                    && canvas.response.hovered()
                    && delta.is_finite() =>
            {
                let unit = match unit {
                    egui::MouseWheelUnit::Point => WheelUnit::Point,
                    egui::MouseWheelUnit::Line => WheelUnit::Line,
                    egui::MouseWheelUnit::Page => WheelUnit::Page,
                };
                Some(Input::Wheel {
                    point: local(pointer?),
                    delta: [delta.x.into(), delta.y.into()],
                    unit,
                })
            }
            Event::Key {
                key,
                pressed,
                modifiers,
                ..
            } if self.focus.is_some()
                && self.capture.is_none()
                && !self.finishing_drag()
                && modifiers.is_none()
                && gestures.keys.contains(key) =>
            {
                Some(Input::Key {
                    key: key.name().into(),
                    pressed: *pressed,
                })
            }
            Event::Text(text)
                if self.focus.is_some()
                    && self.capture.is_none()
                    && !self.finishing_drag()
                    && gestures.text
                    && text.len() <= MAX_TEXT_BYTES =>
            {
                Some(Input::Text { text: text.clone() })
            }
            _ => None,
        }
    }
}

fn button(button: egui::PointerButton) -> Option<Button> {
    match button {
        egui::PointerButton::Primary => Some(Button::Primary),
        egui::PointerButton::Secondary => Some(Button::Secondary),
        egui::PointerButton::Middle => Some(Button::Middle),
        _ => None,
    }
}

fn modifiers(modifiers: egui::Modifiers) -> Modifiers {
    Modifiers {
        shift: modifiers.shift,
        control: modifiers.ctrl,
        alt: modifiers.alt,
        command: modifiers.mac_cmd,
    }
}
