//! The value strip (OH-12, OH-13, MH-01..43; UIC-332): the values a drag in a 3D or UV
//! view is changing, in a small row at the bottom of that view, for every
//! tool with number fields. After the drag it stays a moment, then fades.
//! While it shows, Tab or Enter opens its first value for typing.
//!
//! Nothing here knows a tool. While a view drag lasts, the numbers of the
//! active tool's own Tool Properties form are compared from frame to frame;
//! the ones that change are what the drag drives, whether by a handle, a
//! haul or the tool's own drag. The boxes are the form's own fields
//! (`Operandi::tool_strip_fields`), so typing, limits, links, undo and
//! refusals are exactly the panel's.
//!
//! Channel Haul has its own panel and shows none (OH-32).
use crate::form::Kind;
use crate::haul_view::Panel;
use crate::numeric_tab;
use crate::panels::ToolPanel;
use crate::tool_form::{Bind, ToolFields};
use crate::*;
use std::collections::HashMap;

/// The most values shown (OH-12).
const MAX_VALUES: usize = 3;
/// How long the strip stays after the last change, the release or the last
/// edit, seconds (MH-02).
pub(crate) const HOLD_SECONDS: f64 = 1.;
/// How long it then takes to fade out, seconds (MH-02).
pub(crate) const FADE_SECONDS: f64 = 0.7;
/// One value's width: a field with its arrows, points.
const CELL_WIDTH: f32 = 130.;
/// The narrowest a field gets in a narrow view, points.
const MIN_CELL_WIDTH: f32 = 60.;
/// Between two values, points.
const CELL_GAP: f32 = 10.;
/// From the view's bottom edge to the strip, points.
const BOTTOM_GAP: f32 = 14.;
/// How far the pointer goes before a press is a drag, points.
const DRAG_START: f32 = 3.;
/// The keys that open the first value from the view while the strip shows,
/// fading included (MH-10).
const OPEN_KEYS: [Key; 2] = [Key::Tab, Key::Enter];

/// One number field of the active tool.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StripNumber {
    pub(crate) key: String,
    pub(crate) label: String,
    pub(crate) value: f64,
    /// Its axis in an X/Y/Z group keyed `{base}0`..`{base}2`.
    axis: Option<usize>,
}

impl StripNumber {
    /// The key its X, Y and Z rows share, less the axis.
    fn group(&self) -> Option<&str> {
        let axis = self.axis?;
        self.key.strip_suffix(["0", "1", "2"].get(axis)?)
    }
}

/// A value the drag changed: the form it is on and how many frames of the
/// drag changed it.
#[derive(Clone, Debug, PartialEq)]
struct Dragged {
    panel: Panel,
    key: String,
    label: String,
    frames: u32,
}

/// The view drag being watched.
#[derive(Debug, Default)]
struct Watch {
    view: u32,
    /// Where the pointer was at the press, and whether it has gone far
    /// enough from there for a drag: a click that changes a number (a new
    /// point's) shows nothing.
    pressed: Option<Pos2>,
    moved: bool,
    /// Each number as the last frame left it.
    last: Vec<(Panel, StripNumber)>,
    dragged: Vec<Dragged>,
}

/// The values shown, left to right.
#[derive(Debug)]
struct Shown {
    view: u32,
    values: Vec<(Panel, String)>,
    /// When it was last in use (egui time); it fades from then on.
    used: f64,
}

#[derive(Debug, Default)]
pub(crate) struct ValueStrip {
    watch: Option<Watch>,
    shown: Option<Shown>,
    /// The first field as last drawn, while Tab and Enter may open it.
    first: Option<Id>,
    /// The view it is in and where it was last drawn.
    drawn: Option<(u32, Rect)>,
}

/// How opaque the strip is `idle` seconds after its last use.
fn opacity(idle: f64) -> f32 {
    (1. - (idle - HOLD_SECONDS) / FADE_SECONDS).clamp(0., 1.) as f32
}

/// Which of the drag's values to show: at most [`MAX_VALUES`], by name
/// (OH-12). A value that changed in one frame only, beside others that
/// went on changing, was reset as the drag began, not dragged. When more
/// than fit are left, only `main` values (the short view's) stay, if any.
fn pick(dragged: &[Dragged], main: impl Fn(&Dragged) -> bool) -> Vec<(Panel, String)> {
    let steady = dragged.iter().any(|d| d.frames > 1);
    let mut picked: Vec<&Dragged> = dragged.iter().filter(|d| !steady || d.frames > 1).collect();
    if picked.len() > MAX_VALUES {
        if picked.iter().any(|d| main(d)) {
            picked.retain(|d| main(d));
        }
        picked.truncate(MAX_VALUES);
    }
    picked.sort_by(|a, b| (&a.label, &a.key).cmp(&(&b.label, &b.key)));
    picked.iter().map(|d| (d.panel, d.key.clone())).collect()
}

/// The numbers on `T`'s form now.
pub(crate) fn numbers<T: ToolFields>(app: &Operandi) -> Vec<StripNumber> {
    let Some(p) = T::params(app) else {
        return Vec::new();
    };
    let mut form = T::form(app, &p);
    form.name_rows_alone();
    form.fields()
        .into_iter()
        .filter_map(|f| match (&f.bind, &f.row.kind) {
            (Bind::Number { get, .. }, Kind::Number { .. }) => Some(StripNumber {
                key: f.row.key.clone(),
                label: f.row.label.clone(),
                value: get(&p),
                axis: f.link_axis,
            }),
            _ => None,
        })
        .collect()
}

impl Operandi {
    /// The forms whose numbers a view drag may change: the active tool's,
    /// then the falloff's and Constrain to Background's sections.
    fn strip_panels(&self) -> Vec<Panel> {
        let own = match self.tool_panel_kind() {
            ToolPanel::Utility => Some(Panel::Utility),
            ToolPanel::Sculpt => Some(Panel::Sculpt),
            ToolPanel::Draw => Some(Panel::Draw),
            ToolPanel::Pen => Some(Panel::Pen),
            ToolPanel::SolidSketch => Some(Panel::SolidSketch),
            ToolPanel::Reduction => Some(Panel::Reduction),
            ToolPanel::Bridge => Some(Panel::Bridge),
            ToolPanel::Spike => Some(Panel::Spike),
            ToolPanel::Ellipsoid => Some(Panel::Ellipsoid),
            ToolPanel::Shape => Some(Panel::Shape),
            ToolPanel::Cone => Some(Panel::Cone),
            ToolPanel::Surface => Some(Panel::Surface),
            ToolPanel::Primitive => Some(Panel::Primitive),
            ToolPanel::Live => Some(Panel::Live),
            ToolPanel::EdgeInsert => Some(Panel::EdgeInsert),
            ToolPanel::ChannelHaul | ToolPanel::None => None,
        };
        let falloff = self.editor.spatial_falloff.is_some();
        let background = self.editor.background_constraint.is_some();
        own.into_iter()
            .chain(falloff.then_some(Panel::Falloff))
            .chain(background.then_some(Panel::Background))
            .collect()
    }

    fn strip_numbers(&self) -> Vec<(Panel, StripNumber)> {
        self.strip_panels()
            .into_iter()
            .flat_map(|panel| {
                self.panel_numbers(panel)
                    .into_iter()
                    .map(move |n| (panel, n))
            })
            .collect()
    }

    /// Move, Rotate, Scale and Transform show X, Y and Z together,
    /// whichever the drag changes (MH-30).
    fn strip_shows_whole_groups(&self) -> bool {
        (self.editor.session.live.as_ref()).is_some_and(|live| {
            matches!(
                live.tool,
                Tool::Move | Tool::Rotate | Tool::Scale | Tool::Transform
            )
        })
    }

    /// Follow the view drag: note the numbers this frame changed. The
    /// frame of the press only sets the start, so what a click places or
    /// resets isn't taken for a dragged value.
    fn watch_drag(&mut self, now: f64, pointer: Option<Pos2>) {
        let dragging = self.pointer_held
            && (self.navigation.as_ref())
                .is_some_and(|g| !matches!(g.kind, input::GestureKind::Navigate(_)));
        if !dragging && self.value_strip.watch.is_none() {
            return;
        }
        let numbers = self.strip_numbers();
        let Some(mut watch) = self.value_strip.watch.take() else {
            self.value_strip.shown = None;
            self.value_strip.watch = Some(Watch {
                view: self.active_view,
                pressed: pointer,
                moved: false,
                last: numbers,
                dragged: Vec::new(),
            });
            return;
        };
        if let (Some(from), Some(at)) = (watch.pressed, pointer) {
            watch.moved |= from.distance(at) >= DRAG_START;
        }
        let changed = note_changes(&mut watch, numbers, self.strip_shows_whole_groups());
        if changed {
            let main = |d: &Dragged| self.mini_lists(&d.key);
            let values = pick(&watch.dragged, main);
            self.value_strip.shown = Some(Shown {
                view: watch.view,
                values,
                used: now,
            });
        } else if !dragging && let Some(shown) = &mut self.value_strip.shown {
            // The release starts the time again while the strip still
            // shows; holding the button still doesn't keep it up, and a
            // faded strip doesn't come back (MH-03, MH-28).
            shown.used = now;
        }
        if dragging {
            self.value_strip.watch = Some(watch);
        }
    }

    /// Once a frame, over the views: follow the drag and draw the strip.
    /// Returns where it was drawn, so presses on it stay off the view.
    pub(crate) fn value_strip_frame(&mut self, ctx: &Context) -> Option<Rect> {
        self.value_strip.first = None;
        self.value_strip.drawn = None;
        let now = ctx.input(|i| i.time);
        self.watch_drag(now, ctx.input(|i| i.pointer.latest_pos()));
        let panels = self.strip_panels();
        let shown = self.value_strip.shown.as_ref()?;
        let alpha = opacity(now - shown.used);
        // Its tool was dropped or changed, its view closed, or it faded.
        let gone = alpha <= 0. || shown.values.iter().any(|(p, _)| !panels.contains(p));
        let shown_view = shown.view;
        let view = self.view_rects.get(&shown_view).copied();
        let (false, Some(view)) = (gone || self.playblasting(), view) else {
            self.value_strip.shown = None;
            return None;
        };
        let values = shown.values.clone();
        let dragging = self.value_strip.watch.is_some();
        let area = self.draw_value_strip(ctx, view, &values, alpha, !dragging);
        let fields = numeric_tab::fields_in_layer(ctx, area.layer_id);
        let typing = ctx
            .memory(|m| m.focused())
            .is_some_and(|id| fields.contains(&id));
        let scrubbing =
            (self.scrub.as_ref()).is_some_and(|s| values.iter().any(|(_, key)| *key == s.key));
        let pointed = !dragging
            && ctx
                .pointer_hover_pos()
                .is_some_and(|p| area.rect.contains(p));
        if (typing || scrubbing || pointed)
            && let Some(shown) = &mut self.value_strip.shown
        {
            shown.used = now;
        }
        if !dragging {
            self.value_strip.first = fields.first().copied();
        }
        self.value_strip.drawn = Some((shown_view, area.rect));
        ctx.request_repaint();
        Some(area.rect)
    }

    /// The pointer when it rests on the strip of the view being drawn: the
    /// wheel there still zooms that view (MH-26).
    pub(crate) fn pointer_on_value_strip(&self, ctx: &Context) -> Option<Pos2> {
        let (view, rect) = self.value_strip.drawn?;
        ctx.pointer_hover_pos()
            .filter(|p| view == self.drawing_view && rect.contains(*p))
    }

    fn draw_value_strip(
        &mut self,
        ctx: &Context,
        view: Rect,
        values: &[(Panel, String)],
        alpha: f32,
        interactable: bool,
    ) -> Response {
        // Each form draws its own values; a strip of two forms (a tool and
        // its falloff) keeps each form's together.
        let mut by_panel: Vec<(Panel, Vec<String>)> = Vec::new();
        for (panel, key) in values {
            match by_panel.iter_mut().find(|(p, _)| p == panel) {
                Some((_, keys)) => keys.push(key.clone()),
                None => by_panel.push((*panel, vec![key.clone()])),
            }
        }
        // A narrow view gets narrower fields.
        let count = values.len() as f32;
        let room = (view.width() - 40. - CELL_GAP * (count - 1.)) / count;
        let cell = CELL_WIDTH.min(room.max(MIN_CELL_WIDTH));
        egui::Area::new(Id::new("value-strip"))
            .order(egui::Order::Foreground)
            .interactable(interactable)
            .constrain_to(view)
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(view.center_bottom() - vec2(0., BOTTOM_GAP))
            .show(ctx, |ui| {
                ui.multiply_opacity(alpha);
                egui::Frame::popup(&ctx.style())
                    .fill(theme::popup_fill())
                    .show(ui, |ui| {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = CELL_GAP;
                            for (panel, keys) in by_panel {
                                self.panel_strip_fields(panel, ui, &keys, cell);
                            }
                        });
                    });
            })
            .response
    }

    /// Raw input: while the strip shows and nothing is being typed, a plain
    /// Tab or Enter opens its first value instead of its usual job (OH-13).
    pub(crate) fn value_strip_take_keys(&mut self, ctx: &Context, input: &mut RawInput) {
        let Some(first) = self.value_strip.first else {
            return;
        };
        if self.text_editor_focused(ctx)
            || self.has_modal()
            || egui::Popup::is_any_open(ctx)
            || native_menu::tracking()
        {
            return;
        }
        let mut open = false;
        input.events.retain(|event| match event {
            Event::Key {
                key,
                modifiers,
                pressed: true,
                ..
            } if modifiers.is_none() && OPEN_KEYS.contains(key) => {
                open = true;
                false
            }
            _ => true,
        });
        if open {
            numeric_tab::open_next_pass(ctx, first);
        }
    }

    /// The keys of the values shown, left to right.
    #[cfg(test)]
    pub(crate) fn value_strip_keys(&self) -> Vec<String> {
        self.value_strip.shown.as_ref().map_or_else(Vec::new, |s| {
            s.values.iter().map(|(_, key)| key.clone()).collect()
        })
    }
}

/// Counts the numbers that differ from the last frame's in `watch` and
/// keeps this frame's. True when any did, in a drag. With `whole_groups`, a change on
/// one axis counts for its X, Y and Z.
fn note_changes(watch: &mut Watch, numbers: Vec<(Panel, StripNumber)>, whole_groups: bool) -> bool {
    let before: HashMap<(Panel, &str), f64> = watch
        .last
        .iter()
        .map(|(p, n)| ((*p, n.key.as_str()), n.value))
        .collect();
    let moved: Vec<&(Panel, StripNumber)> = numbers
        .iter()
        .filter(|(panel, n)| {
            before
                .get(&(*panel, n.key.as_str()))
                .is_some_and(|old| *old != n.value)
        })
        .collect();
    if moved.is_empty() || !watch.moved {
        watch.last = numbers;
        return false;
    }
    let in_moved_group = |panel: Panel, n: &StripNumber| {
        n.group().is_some_and(|group| {
            moved
                .iter()
                .any(|(p, m)| *p == panel && m.group() == Some(group))
        })
    };
    let dragged: Vec<&(Panel, StripNumber)> = numbers
        .iter()
        .filter(|number| {
            moved.contains(number) || (whole_groups && in_moved_group(number.0, &number.1))
        })
        .collect();
    for (panel, n) in dragged {
        match (watch.dragged.iter_mut()).find(|d| d.panel == *panel && d.key == n.key) {
            Some(d) => d.frames += 1,
            None => watch.dragged.push(Dragged {
                panel: *panel,
                key: n.key.clone(),
                label: n.label.clone(),
                frames: 1,
            }),
        }
    }
    watch.last = numbers;
    true
}

#[cfg(test)]
impl Operandi {
    /// As if the strip had last been used `seconds` earlier.
    pub(crate) fn age_value_strip(&mut self, seconds: f64) {
        if let Some(shown) = &mut self.value_strip.shown {
            shown.used -= seconds;
        }
    }

    /// The names of the values shown, left to right.
    pub(crate) fn value_strip_labels(&self) -> Vec<String> {
        let numbers = self.strip_numbers();
        let label = |key: &String| {
            numbers
                .iter()
                .find(|(_, n)| n.key == *key)
                .map_or_else(String::new, |(_, n)| n.label.clone())
        };
        self.value_strip_keys().iter().map(label).collect()
    }

    /// Every number of the forms the strip watches, by form and key.
    pub(crate) fn value_strip_numbers(&self) -> Vec<(String, f64)> {
        self.strip_numbers()
            .into_iter()
            .map(|(p, n)| (format!("{p:?}.{}", n.key), n.value))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dragged(label: &str, frames: u32) -> Dragged {
        Dragged {
            panel: Panel::Live,
            key: label.to_lowercase(),
            label: label.into(),
            frames,
        }
    }

    fn keys(dragged: &[Dragged], main: &[&str]) -> Vec<String> {
        pick(dragged, |d| main.contains(&d.key.as_str()))
            .into_iter()
            .map(|(_, key)| key)
            .collect()
    }

    /// OH-12: at most three, by name.
    #[test]
    fn at_most_three_values_by_name() {
        let all = [dragged("Shift", 4), dragged("Inset", 4)];
        assert_eq!(keys(&all, &[]), ["inset", "shift"]);
        let all = ["Size", "Radius", "Angle", "Count"].map(|l| dragged(l, 4));
        assert_eq!(keys(&all, &["count", "size"]), ["count", "size"]);
        assert_eq!(keys(&all, &[]), ["angle", "radius", "size"]);
    }

    /// Values the press reset are left out beside the ones being dragged;
    /// a drag of one single move still shows its value.
    #[test]
    fn a_value_reset_at_the_press_is_not_dragged() {
        let all = [dragged("X", 1), dragged("Y", 5)];
        assert_eq!(keys(&all, &[]), ["y"]);
        assert_eq!(keys(&all[..1], &[]), ["x"]);
    }

    #[test]
    fn it_holds_then_fades() {
        assert_eq!(opacity(HOLD_SECONDS), 1.);
        assert!((opacity(HOLD_SECONDS + FADE_SECONDS / 2.) - 0.5).abs() < 1e-6);
        assert_eq!(opacity(HOLD_SECONDS + FADE_SECONDS), 0.);
    }
}
