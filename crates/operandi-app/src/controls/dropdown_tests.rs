//! Drop-down press-drag pick (UIC-25, Jason 2026-12-19): press opens the
//! list, slide and let go picks; a plain click still opens it for a second
//! click; letting go off the list picks nothing; a scrolling panel under
//! the drop-down holds still meanwhile.
use crate::controls::dropdown::ComboBox;
use crate::*;

const SIZE: Vec2 = vec2(400., 300.);
const ENTRIES: [&str; 3] = ["Alpha", "Bravo", "Charlie"];

/// A tiny window: a tall scrolling panel with a drop-down near its top.
struct Harness {
    ctx: Context,
    picked: usize,
    button: Rect,
    rows: Vec<Rect>,
    time: f64,
    viewport: ViewportId,
    cleanup_at: Option<Pos2>,
}

impl Harness {
    fn new() -> Self {
        Self::in_viewport(ViewportId::ROOT)
    }

    fn in_viewport(viewport: ViewportId) -> Self {
        let mut h = Self {
            ctx: Context::default(),
            picked: 0,
            button: Rect::NOTHING,
            rows: Vec::new(),
            time: 0.,
            viewport,
            cleanup_at: None,
        };
        if viewport != ViewportId::ROOT {
            h.ctx.set_embed_viewports(false);
            h.ctx
                .options_mut(|o| o.max_passes = std::num::NonZeroUsize::MIN);
            Context::set_immediate_viewport_renderer(|ctx, mut viewport| {
                let raw = CHILD_INPUT.take().expect("child viewport input");
                assert_eq!(raw.viewport_id, viewport.ids.this);
                let _ = ctx.run(raw, |ctx| (viewport.viewport_ui_cb)(ctx));
            });
        }
        h.frame(vec![]);
        h.frame(vec![]);
        h
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 1. / 60.;
        let mut raw = RawInput {
            viewport_id: self.viewport,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            events,
            time: Some(self.time),
            focused: true,
            ..Default::default()
        };
        raw.viewports.entry(self.viewport).or_default();
        let (mut picked, mut button, mut rows) = (self.picked, Rect::NOTHING, Vec::new());
        let mut draw = |ctx: &Context| {
            egui::CentralPanel::default().show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let shown = ComboBox::from_id_salt("test-dropdown")
                        .selected_text(ENTRIES[picked])
                        .show_ui(ui, |ui| {
                            for (i, name) in ENTRIES.iter().enumerate() {
                                let row = ui.selectable_value(&mut picked, i, *name);
                                rows.push(row.rect);
                            }
                        });
                    button = shown.response.rect;
                    // Tall enough to scroll.
                    ui.add_space(2000.);
                });
            });
        };
        if self.viewport == ViewportId::ROOT {
            let _ = self.ctx.run(raw, draw);
        } else {
            // Native immediate viewports run inside a main-window pass;
            // only the child receives the physical pointer events.
            let root = RawInput {
                viewport_id: ViewportId::ROOT,
                events: Vec::new(),
                ..raw.clone()
            };
            CHILD_INPUT.set(Some(raw));
            let _ = self.ctx.run(root, |ctx| {
                assert!(
                    !ctx.input(|i| i.pointer.any_pressed() || i.pointer.any_released()),
                    "a render-window pick generated a main-window click"
                );
                egui::CentralPanel::default().show(ctx, |ui| {
                    if let Some(at) = self.cleanup_at {
                        assert!(
                            !ui.put(
                                Rect::from_center_size(at, vec2(100., 20.)),
                                egui::Button::new("Mesh Cleanup"),
                            )
                            .clicked()
                        );
                    }
                });
                ctx.show_viewport_immediate(
                    self.viewport,
                    egui::ViewportBuilder::default(),
                    |ctx, _| draw(ctx),
                );
            });
        }
        (self.picked, self.button, self.rows) = (picked, button, rows);
    }

    fn open(&self) -> bool {
        !self.rows.is_empty()
    }

    /// Presses at `at` and waits a few frames (the list lays itself out
    /// on its first frame).
    fn press(&mut self, at: Pos2) {
        self.frame(vec![Event::PointerMoved(at), button(at, true)]);
        for _ in 0..3 {
            self.frame(vec![]);
        }
    }

    fn slide(&mut self, from: Pos2, to: Pos2) {
        for step in 1..=8 {
            self.frame(vec![Event::PointerMoved(from.lerp(to, step as f32 / 8.))]);
        }
    }

    fn release(&mut self, at: Pos2) {
        self.frame(vec![button(at, false)]);
        self.frame(vec![]);
        self.frame(vec![]);
    }
}

thread_local! {
    static CHILD_INPUT: std::cell::Cell<Option<RawInput>> = const { std::cell::Cell::new(None) };
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn a_press_opens_the_list_and_letting_go_on_an_entry_picks_it() {
    let mut h = Harness::new();
    let at = h.button.center();
    h.press(at);
    assert!(h.open(), "the press opens the list before any release");
    let bravo = h.rows[1].center();
    let button = h.button;
    h.slide(at, bravo);
    assert_eq!(h.button, button, "the panel under it doesn't scroll");
    h.release(bravo);
    assert_eq!(h.picked, 1, "letting go on Bravo picks it");
    assert!(!h.open(), "and closes the list");
}

#[test]
fn a_plain_click_still_opens_the_list_for_a_second_click() {
    let mut h = Harness::new();
    let at = h.button.center();
    h.press(at);
    h.release(at);
    assert!(h.open(), "the list stays open after a click");
    let charlie = h.rows[2].center();
    h.frame(vec![Event::PointerMoved(charlie)]);
    h.frame(vec![button(charlie, true), button(charlie, false)]);
    h.frame(vec![]);
    assert_eq!(h.picked, 2);
    assert!(!h.open());
}

#[test]
fn letting_go_off_the_list_picks_nothing_and_closes_it() {
    let mut h = Harness::new();
    let at = h.button.center();
    h.press(at);
    let away = pos2(SIZE.x - 10., SIZE.y - 10.);
    h.slide(at, away);
    h.release(away);
    assert_eq!(h.picked, 0, "nothing picked");
    assert!(!h.open(), "the list closes");
}

#[test]
fn a_one_frame_click_works_as_before() {
    // Tests and accessibility clicks press and release in one frame.
    let mut h = Harness::new();
    let at = h.button.center();
    h.frame(vec![Event::PointerMoved(at)]);
    h.frame(vec![button(at, true), button(at, false)]);
    h.frame(vec![]);
    assert!(h.open());
}

/// #2252: a map picked in the floating Render window must never click a
/// main-window button at the same window-local position.
#[test]
fn floating_dropdown_pick_stays_in_its_window() {
    let mut h = Harness::in_viewport(ViewportId::from_hash_of("operandi-render-window"));
    h.press(h.button.center());
    assert!(h.open());
    let at = h.rows[1].center();
    h.slide(h.button.center(), at);
    h.cleanup_at = Some(at);
    h.frame(vec![]);
    h.frame(vec![]);
    h.release(at);
    assert_eq!(h.picked, 1, "the render-window map was picked");
    assert!(!h.open());
}

/// Every drop-down gets press-drag pick only if it is ours: the toolkit's
/// own combo box is used nowhere else in the app.
#[test]
fn no_drop_down_uses_the_toolkits_combo_box_directly() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut stack = vec![src];
    let mut found = Vec::new();
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs")
                && !path.ends_with("controls/dropdown.rs")
                && !path.ends_with("controls/dropdown_tests.rs")
                && std::fs::read_to_string(&path)
                    .unwrap()
                    .contains(concat!("egui::", "ComboBox"))
            {
                found.push(path);
            }
        }
    }
    assert!(
        found.is_empty(),
        "use controls::dropdown::ComboBox in {found:?}"
    );
}
