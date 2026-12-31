//! Selection modes on the space bar (UIC-66).
//!
//! **Toggle Item Mode** (Shift+Space by default) switches between Items and
//! the last Vertex, Edge or Polygon mode used, so with **Select Next Mode**
//! on Space the space bar does all mode switching.
//!
//! The first time Space opens Mini Properties, a small note at the bottom
//! of the view offers to put Space on Select Next Mode instead. Space then
//! drops the tool, so Mini Properties takes Q from Drop, or Select Next
//! Mode's old key when Q runs something else. Like the Trackball
//! Rotation offer (trackball_offer.rs) it doesn't block the view (UIC-186),
//! goes by itself after [`SHOWN_FOR`] seconds, and never comes back: the
//! Input preferences remember that it was shown.
use super::keymap::KeyMap;
use super::keymap_file::Keys;
use super::space_tap::SpaceTap;
use crate::*;

/// The Input Map action that switches between Items and the last
/// component mode.
pub(crate) const TOGGLE_ACTION: &str = "Toggle Item Mode";

/// The Input Map action that steps Vertices → Edges → Polygons.
pub(crate) const NEXT_MODE_ACTION: &str = "Select Next Mode";

/// Where Toggle Item Mode goes from Items before any component mode was
/// used: Polygons, the mode a new scene starts in.
const FIRST_COMPONENT_MODE: Mode = Mode::Polygon;

/// How long the Space note stays before it goes by itself, in seconds
/// (as long as the Trackball Rotation offer).
pub(crate) const SHOWN_FOR: f64 = crate::trackball_offer::SHOWN_FOR;

/// How far above the view's bottom edge the note sits, in points.
const NOTE_LIFT: f32 = 40.;

/// The Input Map action Space takes over from Q.
const DROP_ACTION: &str = "Drop";

/// The key Mini Properties moves to when Space becomes the mode key.
const MINI_KEY: &str = "Q";

/// The note about Space at the bottom of the view.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SpaceNote {
    /// When it started to show; its clock starts on the first frame it draws.
    since: Option<f64>,
    /// What changed when the old Space Bar menu became keys. None: the
    /// one-time offer.
    moved: Option<String>,
}

/// The Space note's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SpaceAnswer {
    /// Space runs Select Next Mode; Mini Properties moves (see [`MINI_KEY`]).
    SelectionModes,
    /// Leave the keys as they are.
    KeepMiniProperties,
}

impl Operandi {
    /// Each frame: remember the current mode when it is a component mode
    /// (Vertices, Edges, Polygons), however it was chosen.
    pub(crate) fn remember_component_mode(&mut self) {
        let mode = self.editor.scene.selection.mode;
        if !mode.is_item_selection() {
            self.until_quit.last_component_mode = Some(mode);
        }
    }

    /// Toggle Item Mode: from a component mode to Items; from Items (or
    /// Center or Pivot) back to the last component mode.
    pub(crate) fn toggle_item_mode(&mut self) {
        self.remember_component_mode();
        let next = if self.editor.scene.selection.mode.is_item_selection() {
            self.until_quit
                .last_component_mode
                .unwrap_or(FIRST_COMPONENT_MODE)
        } else {
            Mode::Item
        };
        self.run(Command::Mode(next));
    }

    /// Mini Properties just opened from its key: the first time that key
    /// is Space, offer Space for the selection modes.
    pub(crate) fn mini_properties_opened_by_key(&mut self) {
        let on_space = self
            .bindings
            .get(mini_properties::ACTION)
            .is_some_and(|chord| input::same_chord(chord, "Space"));
        if self.input_preferences.space_offered || !on_space {
            return;
        }
        self.input_preferences.space_offered = true;
        self.until_quit.space_offer = Some(SpaceNote::default());
        self.save_input_preferences();
    }

    /// The Space note is showing at `now` (seconds).
    pub(crate) fn space_offer_shown(&mut self, now: f64) -> bool {
        let Some(note) = self.until_quit.space_offer.as_mut() else {
            return false;
        };
        let since = *note.since.get_or_insert(now);
        // What changed stays until it is read; the offer goes by itself.
        if note.moved.is_none() && now - since >= SHOWN_FOR {
            self.until_quit.space_offer = None;
            return false;
        }
        true
    }

    /// Either answer closes the note; Selection Modes moves the keys.
    pub(crate) fn answer_space_offer(&mut self, answer: SpaceAnswer) {
        self.until_quit.space_offer = None;
        if answer == SpaceAnswer::SelectionModes {
            self.use_space_for_selection_modes();
        }
    }

    /// Puts Space on Select Next Mode in the global Input Map and saves it,
    /// like the Input Map editor would. False when it couldn't be saved.
    fn use_space_for_selection_modes(&mut self) -> bool {
        let keys = keys_with_space_for_modes(&self.global_keys).0;
        if let Err(error) = self.save_global_keys(keys) {
            self.status = format!("Could not change the keys: {error}");
            return false;
        }
        // The pop-over this Space press opened goes: Space is a mode key now.
        self.show_floating_props(Some(false));
        self.mini_properties = None;
        self.status = format!(
            "Space drops the tool or steps through Vertices, Edges and Polygons; \
             Mini Properties is on {} (System > Input Map…)",
            match self.global_keys.actions.get(mini_properties::ACTION) {
                Some(chord) if !chord.is_empty() => input::display_chord(chord),
                _ => "no key".into(),
            },
        );
        true
    }

    /// Launch: the input preferences, with the old Space Bar menu's choice
    /// made into keys. The keys are loaded already.
    pub(crate) fn load_input_preferences(&mut self, ctx: &Context) {
        self.input_preferences =
            preferences::InputPreferences::load(&self.environment.paths().input_preferences());
        self.input_preferences.options.apply_style(ctx);
        dialog_place::set_under_mouse(self.input_preferences.options.dialogs_under_mouse);
        self.retire_space_tap();
    }

    /// Someone who had chosen Drop Tool and Change Mode in the Space Bar
    /// menu gets the same from the Input Map, once, with a note saying
    /// what moved. Keys they set themselves stay.
    pub(crate) fn retire_space_tap(&mut self) {
        if self.input_preferences.space_tap.is_unset() {
            return;
        }
        let on_space: Vec<String> = commands_on(&self.global_keys, "Space");
        let has = |action: &str| on_space.iter().any(|c| c == action);
        let moved = if has(mini_properties::ACTION) {
            let words = self.mini_move_text();
            if !self.use_space_for_selection_modes() {
                // Not saved: the choice stays for the next launch.
                return;
            }
            Some(format!("Space works as before.{words}"))
        } else if has(NEXT_MODE_ACTION) {
            None
        } else if let Some(other) = on_space.first() {
            Some(format!(
                "Space runs {other}, so your keys are as they were. To step through \
                 the modes with a key, set Select Next Mode in System > Input Map…"
            ))
        } else {
            let mut keys = self.global_keys.clone();
            keys.actions.insert(NEXT_MODE_ACTION.into(), "Space".into());
            if let Err(error) = self.save_global_keys(keys) {
                self.status = format!("Could not change the keys: {error}");
                return;
            }
            Some("Select Next Mode is on Space now, and your Mini Properties key opens Mini Properties.".into())
        };
        self.input_preferences.space_tap = SpaceTap::default();
        self.input_preferences.space_offered = true;
        self.save_input_preferences();
        self.until_quit.space_offer = moved.map(|text| SpaceNote {
            since: None,
            moved: Some(text),
        });
    }

    /// Where Mini Properties goes if Space becomes the mode key: a sentence
    /// on its own line.
    fn mini_move_text(&self) -> String {
        let (keys, taken_by) = keys_with_space_for_modes(&self.global_keys);
        let mini = &keys.actions[mini_properties::ACTION];
        let to = if mini.is_empty() {
            "has no key".to_owned()
        } else {
            format!("moves to {}", input::display_chord(mini))
        };
        match taken_by {
            Some(other) => format!("\n{MINI_KEY} runs {other}, so Mini Properties {to}."),
            None => format!(
                "\nMini Properties {to}; Drop doesn't need a key, because Space drops tools."
            ),
        }
    }

    /// The words under the offer's title, with the keys as they are now.
    fn space_offer_text(&self) -> String {
        let mut text = "Space drops the tool. With no tool on, it steps through \
                        Vertices, Edges and Polygons."
            .to_owned();
        if let Some(toggle) = self.bindings.get(TOGGLE_ACTION).filter(|c| !c.is_empty()) {
            text += &format!(
                "\n{} switches to Items and back.",
                input::display_chord(toggle)
            );
        }
        text + &self.mini_move_text()
    }

    /// Draws the Space note at the bottom of the 3D view while it shows;
    /// returns where, so clicks on it don't reach the view.
    pub(crate) fn space_offer_ui(&mut self, ctx: &Context) -> Option<Rect> {
        let now = ctx.input(|i| i.time);
        if !self.space_offer_shown(now) {
            return None;
        }
        let note = self.until_quit.space_offer.clone().unwrap_or_default();
        if note.moved.is_none() {
            let since = note.since.unwrap_or(now);
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(
                (SHOWN_FOR - (now - since)).max(0.05),
            ));
        }
        let r = self.viewport_rect;
        let offer = note.moved.is_none();
        let (title, text) = match note.moved {
            Some(text) => ("The Space Bar setting is in the Input Map now", text),
            None => ("Use Space for Selection Modes?", self.space_offer_text()),
        };
        let mut answer = None;
        let shown = egui::Area::new(Id::new("space offer"))
            .order(egui::Order::Foreground)
            .fixed_pos(r.center_bottom() + vec2(0., -NOTE_LIFT))
            .pivot(Align2::CENTER_BOTTOM)
            .constrain_to(r)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.strong(title);
                            ui.label(text);
                        });
                        answer = if offer {
                            offer_buttons(ui)
                        } else {
                            ok_button(ui)
                        };
                    });
                });
            });
        if let Some(answer) = answer {
            self.answer_space_offer(answer);
        }
        Some(shown.response.rect)
    }
}

/// The offer's two buttons (UIC-04: every button has a tooltip).
fn offer_buttons(ui: &mut Ui) -> Option<SpaceAnswer> {
    let modes = ui.button("Use Space for Modes").on_hover_text(
        "Put Select Next Mode on Space and move Mini Properties (System > Input Map…)",
    );
    let keep = ui
        .button("Keep Mini Properties")
        .on_hover_text("Space keeps opening Mini Properties; this won't ask again");
    if modes.clicked() {
        Some(SpaceAnswer::SelectionModes)
    } else {
        keep.clicked().then_some(SpaceAnswer::KeepMiniProperties)
    }
}

/// The button under what changed: the keys stay as they are now.
fn ok_button(ui: &mut Ui) -> Option<SpaceAnswer> {
    ui.button("OK")
        .on_hover_text("Close this note. Change the keys in System > Input Map…")
        .clicked()
        .then_some(SpaceAnswer::KeepMiniProperties)
}

/// The commands with a key on `chord`, rows and extra keys, wherever they
/// work.
fn commands_on(keys: &Keys, chord: &str) -> Vec<String> {
    KeyMap::new(&keys.actions, &keys.extras)
        .bindings
        .into_iter()
        .filter(|b| input::same_chord(&b.chord, chord))
        .map(|b| b.command)
        .collect()
}

/// `keys` with Space on Select Next Mode. Space drops tools then, so Mini
/// Properties takes [`MINI_KEY`] from Drop. When something else runs on
/// that key it stays there, Drop too, and Mini Properties takes Select Next
/// Mode's old key; the second value names what is in the way.
fn keys_with_space_for_modes(keys: &Keys) -> (Keys, Option<String>) {
    let mut keys = keys.clone();
    let on_mini_key = commands_on(&keys, MINI_KEY);
    let taken_by = on_mini_key.iter().find(|c| *c != DROP_ACTION).cloned();
    let old_next = keys
        .actions
        .insert(NEXT_MODE_ACTION.into(), "Space".into())
        .unwrap_or_default();
    let mini = if taken_by.is_some() {
        old_next
    } else {
        if !on_mini_key.is_empty() {
            keys.actions.insert(DROP_ACTION.into(), String::new());
        }
        MINI_KEY.to_owned()
    };
    keys.actions.insert(mini_properties::ACTION.into(), mini);
    (keys, taken_by)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> Operandi {
        let mut a = Operandi::empty();
        a.input_preferences.space_offered = false;
        a
    }

    fn mode(a: &Operandi) -> Mode {
        a.editor.scene.selection.mode
    }

    #[test]
    fn shift_space_is_the_factory_key() {
        assert_eq!(input::default_bindings()[TOGGLE_ACTION], "Shift+Space");
        assert_eq!(app().bindings[TOGGLE_ACTION], "Shift+Space");
    }

    #[test]
    fn toggle_goes_to_items_and_back_to_the_last_component_mode() {
        let mut a = app();
        a.run(Command::Mode(Mode::Edge));
        a.execute(TOGGLE_ACTION);
        assert_eq!(mode(&a), Mode::Item);
        a.execute(TOGGLE_ACTION);
        assert_eq!(mode(&a), Mode::Edge);
    }

    #[test]
    fn a_mode_picked_another_way_is_remembered_by_the_frame() {
        let mut a = app();
        a.run(Command::Mode(Mode::Vertex));
        a.remember_component_mode();
        a.run(Command::Mode(Mode::Item));
        a.remember_component_mode();
        a.toggle_item_mode();
        assert_eq!(mode(&a), Mode::Vertex);
    }

    #[test]
    fn center_and_pivot_toggle_back_like_items() {
        let mut a = app();
        a.run(Command::Mode(Mode::Polygon));
        a.remember_component_mode();
        a.run(Command::Mode(Mode::Center));
        a.toggle_item_mode();
        assert_eq!(mode(&a), Mode::Polygon);
    }

    #[test]
    fn from_items_with_nothing_remembered_goes_to_polygons() {
        let mut a = app();
        a.run(Command::Mode(Mode::Item));
        a.until_quit.last_component_mode = None;
        a.toggle_item_mode();
        assert_eq!(mode(&a), FIRST_COMPONENT_MODE);
    }

    #[test]
    fn the_first_space_open_offers_once() {
        let mut a = app();
        a.mini_properties_opened_by_key();
        assert!(a.space_offer_shown(10.));
        assert!(a.input_preferences.space_offered);
        let saved = preferences::InputPreferences::load(&a.environment.paths().input_preferences());
        assert!(saved.space_offered, "remembered on disk");
        a.answer_space_offer(SpaceAnswer::KeepMiniProperties);
        assert!(!a.space_offer_shown(10.));
        assert_eq!(
            a.bindings[mini_properties::ACTION],
            "Space",
            "keys untouched"
        );
        // Never again.
        a.mini_properties_opened_by_key();
        assert!(!a.space_offer_shown(20.));
    }

    #[test]
    fn the_note_goes_by_itself() {
        let mut a = app();
        a.mini_properties_opened_by_key();
        assert!(
            a.space_offer_shown(5.),
            "its clock starts when it first shows"
        );
        assert!(a.space_offer_shown(5. + SHOWN_FOR - 0.1));
        assert!(!a.space_offer_shown(5. + SHOWN_FOR));
    }

    #[test]
    fn no_offer_when_mini_properties_is_not_on_space() {
        let mut a = app();
        let mut keys = a.global_keys.clone();
        keys.actions
            .insert(mini_properties::ACTION.into(), "Shift+M".into());
        a.save_global_keys(keys).unwrap();
        a.mini_properties_opened_by_key();
        assert!(!a.space_offer_shown(0.));
        assert!(
            !a.input_preferences.space_offered,
            "still asks if Space comes back"
        );
    }

    #[test]
    fn selection_modes_swaps_the_keys_and_saves_them() {
        let mut a = app();
        a.execute(mini_properties::SPACE_LINE);
        assert!(a.floating_props_shown());
        a.mini_properties_opened_by_key();
        a.answer_space_offer(SpaceAnswer::SelectionModes);
        assert_eq!(a.bindings[NEXT_MODE_ACTION], "Space");
        assert_eq!(a.bindings[mini_properties::ACTION], "Q");
        assert_eq!(a.bindings[DROP_ACTION], "", "Space drops tools now");
        assert_eq!(a.bindings[TOGGLE_ACTION], "Shift+Space");
        assert!(!a.floating_props_shown(), "the pop-over Space opened goes");
        let saved = input::load_bindings(&a.environment.paths().input_map());
        assert_eq!(
            saved[NEXT_MODE_ACTION], "Space",
            "saved to the input map file"
        );
        assert_eq!(saved[mini_properties::ACTION], "Q");
        assert_eq!(saved[DROP_ACTION], "");
        // Space now steps the mode.
        a.run(Command::Mode(Mode::Vertex));
        a.execute(NEXT_MODE_ACTION);
        assert_eq!(mode(&a), Mode::Edge);
    }

    /// An app whose keys differ from the factory ones as `keys` says.
    fn app_with(keys: &[(&str, &str)]) -> Operandi {
        let mut a = app();
        let mut map = a.global_keys.clone();
        for (action, chord) in keys {
            map.actions.insert((*action).into(), (*chord).into());
        }
        a.save_global_keys(map).unwrap();
        a
    }

    #[test]
    fn a_q_of_your_own_is_not_taken() {
        let mut a = app_with(&[("Drop", "Ctrl+Q"), ("Bevel", "Q")]);
        assert!(a.space_offer_text().contains("Q runs Bevel"));
        a.answer_space_offer(SpaceAnswer::SelectionModes);
        assert_eq!(a.bindings["Bevel"], "Q");
        assert_eq!(a.bindings[DROP_ACTION], "Ctrl+Q");
        assert_eq!(a.bindings[NEXT_MODE_ACTION], "Space");
        assert_eq!(a.bindings[mini_properties::ACTION], "Ctrl+Shift+Space");
    }

    #[test]
    fn a_drop_key_of_your_own_stays() {
        let mut a = app_with(&[("Drop", "Ctrl+Q")]);
        a.answer_space_offer(SpaceAnswer::SelectionModes);
        assert_eq!(a.bindings[DROP_ACTION], "Ctrl+Q");
        assert_eq!(a.bindings[mini_properties::ACTION], "Q");
    }

    /// Launches with the old Space Bar menu on Drop Tool and Change Mode.
    fn switch_over(a: &mut Operandi) {
        a.input_preferences.space_tap = SpaceTap::DropAndNextMode;
        a.save_input_preferences();
        a.load_input_preferences(&Context::default());
    }

    fn moved(a: &Operandi) -> Option<String> {
        a.until_quit.space_offer.clone().and_then(|n| n.moved)
    }

    #[test]
    fn the_old_space_bar_menu_becomes_keys_once() {
        let mut a = app();
        switch_over(&mut a);
        assert_eq!(a.bindings[NEXT_MODE_ACTION], "Space");
        assert_eq!(a.bindings[mini_properties::ACTION], "Q");
        assert_eq!(a.bindings[DROP_ACTION], "");
        assert!(moved(&a).unwrap().contains("Mini Properties moves to Q"));
        assert!(a.space_offer_shown(0.));
        assert!(a.space_offer_shown(10. * SHOWN_FOR), "until it is read");
        a.answer_space_offer(SpaceAnswer::KeepMiniProperties);
        assert_eq!(a.bindings[NEXT_MODE_ACTION], "Space");
        // The next launch finds nothing to do, also with keys changed since.
        let mut keys = a.global_keys.clone();
        keys.actions = input::default_bindings();
        a.save_global_keys(keys).unwrap();
        a.load_input_preferences(&Context::default());
        assert!(moved(&a).is_none());
        assert_eq!(a.bindings[mini_properties::ACTION], "Space");
        let file = std::fs::read_to_string(a.environment.paths().input_preferences()).unwrap();
        assert!(!file.contains("space_tap"), "{file}");
    }

    #[test]
    fn switching_over_keeps_keys_you_set() {
        // The old offer's swap: nothing to move.
        let mut a = app_with(&[
            (NEXT_MODE_ACTION, "Space"),
            (mini_properties::ACTION, "Alt+Shift+Space"),
        ]);
        let before = a.global_keys.clone();
        switch_over(&mut a);
        assert_eq!(a.global_keys, before);
        assert!(moved(&a).is_none());

        // Mini Properties moved, Space free.
        let mut a = app_with(&[(mini_properties::ACTION, "Ctrl+Shift+M")]);
        switch_over(&mut a);
        assert_eq!(a.bindings[NEXT_MODE_ACTION], "Space");
        assert_eq!(a.bindings[mini_properties::ACTION], "Ctrl+Shift+M");
        assert_eq!(a.bindings[DROP_ACTION], "Q");

        // Space runs something else.
        let mut a = app_with(&[
            (mini_properties::ACTION, "Ctrl+Shift+M"),
            ("Bevel", "Space"),
        ]);
        let before = a.global_keys.clone();
        switch_over(&mut a);
        assert_eq!(a.global_keys, before);
        assert!(moved(&a).unwrap().contains("Space runs Bevel"));
        assert!(a.input_preferences.space_tap.is_unset());

        // Q runs something else.
        let mut a = app_with(&[("Drop", ""), ("Bevel", "Q")]);
        switch_over(&mut a);
        assert_eq!(a.bindings["Bevel"], "Q");
        assert_eq!(a.bindings[mini_properties::ACTION], "Ctrl+Shift+Space");
        assert!(moved(&a).unwrap().contains("Q runs Bevel"));
    }
}
