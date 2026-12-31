//! Search over the rows of a panel (UIC-335): shows only the rows whose
//! name holds every word typed, from all of a panel's tabs (or all the
//! Preferences pages) at once.
//!
//! The pages draw as they always do, into a `Ui` nobody can see or click.
//! A row that matches moves itself out of it: `place` hands the row a
//! visible `Ui` at the next free line of the results, after the headings
//! it belongs under. So a panel needs no list of what it holds, a found row
//! is the real row (greyed, keyed, mixed and all), and whatever isn't a row
//! (notes, pictures, lists) stays out of the results.
//!
//! What counts as a row is what `rows` and `panel` draw. A row's words are
//! its page, its section and its own label, so "camera" on the Camera page
//! lists all of it.
use super::layout::panel::{ROW_GAP, ROW_HEIGHT};
use super::rows;
use crate::window_layout::property_pages::found_page_heading;
use eframe::egui::{Align, Layout, Pos2, Rect, Sense, Ui, UiBuilder, pos2, vec2};
use std::cell::RefCell;

/// How far above the window the unseen pages are laid out, points: nothing
/// that tests the pointer against a rect without asking for the clip finds
/// it there, and coordinates this small stay exact enough.
const AWAY: f32 = 20_000.;
/// Room a found row is laid out in; it takes only what it needs.
const ROOM: f32 = 2_000.;
/// The clip of the unseen pages: no point is in it, nor in any part of it.
const NOWHERE: Rect = Rect {
    min: pos2(0., 0.),
    max: pos2(-1., -1.),
};

/// One heading over found rows: drawn before the first of them.
struct Heading {
    name: String,
    /// A page's (its tab or Preferences page), not a section's.
    page: bool,
    drawn: bool,
}

struct Find {
    /// The typed words, in lower case.
    words: Vec<String>,
    /// Where results show, and the next free line in it.
    clip: Rect,
    left: f32,
    width: f32,
    next: f32,
    headings: Vec<Heading>,
    /// The name the last row gave the ones after it ("Position" for "Y").
    vector: Option<String>,
    found: usize,
    /// The page headings drawn, for their clicks.
    pages: Vec<(String, Rect)>,
    /// Greyed rows drawn and why, for their hover text.
    greyed: Vec<(Rect, String)>,
}

thread_local! {
    static FIND: RefCell<Option<Find>> = const { RefCell::new(None) };
}

/// What `show` drew.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Results {
    pub(crate) found: usize,
    /// The page whose heading was clicked: the caller shows it.
    pub(crate) opened: Option<String>,
}

/// True when something is typed (anything but spaces).
pub(crate) fn active(text: &str) -> bool {
    !text.trim().is_empty()
}

/// Draws `pages` unseen and the rows in them that match `text` in `ui`.
/// `pages` wraps each page in [`page`].
pub(crate) fn show(ui: &mut Ui, text: &str, pages: impl FnOnce(&mut Ui)) -> Results {
    let area = ui.available_rect_before_wrap();
    let mut unseen = ui.new_child(
        UiBuilder::new()
            .id_salt("find-rows")
            .max_rect(area.translate(vec2(0., -AWAY))),
    );
    unseen.set_clip_rect(NOWHERE);
    let find = Find {
        words: text.split_whitespace().map(str::to_lowercase).collect(),
        clip: ui.clip_rect(),
        left: area.left(),
        width: area.width(),
        next: area.top(),
        headings: Vec::new(),
        vector: None,
        found: 0,
        pages: Vec::new(),
        greyed: Vec::new(),
    };
    let outer = FIND.replace(Some(find));
    pages(&mut unseen);
    let find = FIND.replace(outer).expect("no page ends the search");
    let height = (find.next - area.top()).max(0.);
    ui.allocate_exact_size(vec2(area.width(), height), Sense::hover());
    if find.found == 0 {
        ui.weak(format!("Nothing matches \"{}\".", text.trim()));
    }
    // As `Gate::gated_ui` does over the rows where they usually are.
    for (index, (rect, why)) in find.greyed.iter().enumerate() {
        ui.interact(*rect, ui.id().with(("find-why", index)), Sense::hover())
            .on_hover_text(why);
    }
    // Here and not where it is drawn: a greyed row's heading isn't greyed.
    let mut opened = None;
    for (name, rect) in find.pages {
        #[cfg(test)]
        crate::ui_inventory::row_rect(&format!("find-page/{name}"), rect);
        let heading = ui
            .interact(rect, ui.id().with(("find-page", &name)), Sense::click())
            .on_hover_text(format!("Clear the search and show {name}"));
        if heading.clicked() {
            opened = Some(name);
        }
    }
    Results {
        found: find.found,
        opened,
    }
}

/// Whether `ui` is part of the unseen pages of a search.
pub(crate) fn unseen(ui: &Ui) -> bool {
    !ui.clip_rect().is_positive() && FIND.with_borrow(Option::is_some)
}

/// Whether the pointer at `at` is over the results.
pub(super) fn over(at: Pos2) -> bool {
    FIND.with_borrow(|f| f.as_ref().is_some_and(|f| f.clip.contains(at)))
}

/// Draws one page (a tab) of the search, called `name`.
pub(crate) fn page<R>(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    under(name, true, || {
        // Pages may use the same widget ids: they never meet otherwise.
        ui.push_id(("find-page", name), |ui| {
            // Typing a page's name finds it even when it holds no rows.
            let named = FIND.with_borrow_mut(|f| {
                f.as_mut().is_some_and(|f| {
                    let name = name.to_lowercase();
                    let named = f.words.iter().all(|w| name.contains(w.as_str()));
                    f.found += usize::from(named);
                    named
                })
            });
            if named {
                draw_headings(ui);
            }
            add(ui)
        })
        .inner
    })
}

/// Draws one section's rows. Folded or not, they are searched; its saved
/// fold is left alone (UIC-107).
pub(super) fn section<R>(name: &str, add: impl FnOnce() -> R) -> R {
    under(name, false, add)
}

fn under<R>(name: &str, page: bool, add: impl FnOnce() -> R) -> R {
    let heading = Heading {
        name: name.to_owned(),
        page,
        drawn: false,
    };
    let with = |f: &mut dyn FnMut(&mut Find)| {
        FIND.with_borrow_mut(|find| {
            if let Some(find) = find {
                find.vector = None;
                f(find);
            }
        });
    };
    let mut heading = Some(heading);
    with(&mut |f| f.headings.extend(heading.take()));
    let r = add();
    with(&mut |f| {
        f.headings.pop();
    });
    r
}

/// The words a row called `label` is found by, besides its headings', and
/// the name it gives the rows after it. A vector's rows ("Position X", "Y",
/// "Z"; UIC-114) all go by the whole vector, so they are found together.
fn own_words(label: &str, vector: Option<&str>) -> (String, Option<String>) {
    // "Y", or Shear's "XZ".
    let axis =
        |s: &str| matches!(s.chars().count(), 1 | 2) && s.chars().all(|c| "XYZWRGBAUV".contains(c));
    let all = |name: &str, letter: &str| {
        let letters = match letter {
            "X" | "Y" | "Z" => "x y z",
            "XY" | "XZ" | "YZ" => "xy xz yz",
            "R" | "G" | "B" | "A" => "r g b a",
            "U" | "V" | "W" => "u v w",
            other => other,
        };
        format!("{name} {letters}")
    };
    if axis(label) {
        let name = vector.unwrap_or_default();
        return (all(name, label), vector.map(str::to_owned));
    }
    match label.rsplit_once(' ') {
        Some((name, letter)) if axis(letter) => (all(name, letter), Some(name.to_owned())),
        _ => (label.to_owned(), None),
    }
}

impl Find {
    fn matches(&mut self, label: &str) -> bool {
        let (own, vector) = own_words(label, self.vector.as_deref());
        self.vector = vector;
        let mut words = own.to_lowercase();
        for heading in &self.headings {
            words.push(' ');
            words.push_str(&heading.name.to_lowercase());
        }
        self.words.iter().all(|w| words.contains(w.as_str()))
    }

    /// Room for what comes next, `ROOM` high.
    fn line(&self) -> Rect {
        Rect::from_min_size(pos2(self.left, self.next), vec2(self.width, ROOM))
    }
}

/// A visible column at `rect` with `ui`'s style, ids and enabled state.
fn visible(ui: &mut Ui, rect: Rect, clip: Rect) -> Ui {
    let mut shown = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::Min)),
    );
    shown.set_clip_rect(clip);
    shown
}

/// Draws the headings over the next row that haven't been drawn yet.
fn draw_headings(ui: &mut Ui) {
    // Not borrowed while drawing.
    let (mut headings, clip) = FIND.with_borrow_mut(|f| {
        let f = f.as_mut().expect("searching");
        (std::mem::take(&mut f.headings), f.clip)
    });
    for heading in headings.iter_mut().filter(|h| !h.drawn) {
        heading.drawn = true;
        let line = FIND.with_borrow(|f| f.as_ref().expect("searching").line());
        let mut at = visible(ui, line, clip);
        // A greyed row doesn't grey the headings over it.
        at.set_opacity(1.);
        if heading.page {
            found_page_heading(&mut at, &heading.name);
        } else {
            rows::found_section_bar(&mut at, &heading.name);
        }
        let rect = at.min_rect();
        FIND.with_borrow_mut(|f| {
            let f = f.as_mut().expect("searching");
            f.next = rect.bottom() + ROW_GAP;
            if heading.page {
                f.pages.push((heading.name.clone(), rect));
            }
        });
    }
    FIND.with_borrow_mut(|f| f.as_mut().expect("searching").headings = headings);
}

/// Where a row called `label` draws in place of `ui`, when `ui` is unseen
/// and the row matches.
fn place(ui: &mut Ui, label: &str) -> Option<Ui> {
    if !unseen(ui) {
        return None;
    }
    let found = FIND.with_borrow_mut(|f| {
        let f = f.as_mut()?;
        f.matches(label).then(|| f.found += 1)
    });
    found?;
    draw_headings(ui);
    let (line, clip) = FIND.with_borrow(|f| {
        let f = f.as_ref().expect("searching");
        (f.line(), f.clip)
    });
    Some(visible(ui, line, clip))
}

/// The next line starts at `y`.
fn end_at(y: f32) {
    FIND.with_borrow_mut(|f| {
        if let Some(f) = f {
            f.next = y + ROW_GAP;
        }
    });
}

/// Draws a row called `label`: as it is outside a search and when it
/// doesn't match (then unseen), else among the results.
pub(crate) fn row<R>(ui: &mut Ui, label: &str, draw: impl FnOnce(&mut Ui) -> R) -> R {
    let Some(mut shown) = place(ui, label) else {
        return draw(ui);
    };
    let r = draw(&mut shown);
    end_at(shown.min_rect().bottom());
    r
}

/// For a row the caller lays out itself in a horizontal `ui` (`label_cell`):
/// when it matches, `ui` itself becomes a visible line of the results, so
/// everything the caller adds to it shows there.
pub(super) fn take_line(ui: &mut Ui, label: &str) {
    // A label straight in a page's own column would take the whole rest of
    // the page with it.
    if !ui.layout().is_horizontal() {
        return;
    }
    let layout = *ui.layout();
    let Some(at) = place(ui, label) else { return };
    let line = Rect::from_min_size(at.max_rect().min, vec2(at.max_rect().width(), ROW_HEIGHT));
    let clip = at.clip_rect();
    let mut shown = ui.new_child(UiBuilder::new().max_rect(line).layout(layout));
    shown.set_clip_rect(clip);
    *ui = shown;
    end_at(line.bottom());
}

/// What the row being drawn holds reaches down to `y` (a field's min/max
/// labels).
pub(crate) fn reaches(ui: &Ui, y: f32) {
    if ui.clip_rect().is_positive() {
        FIND.with_borrow_mut(|f| {
            if let Some(f) = f {
                f.next = f.next.max(y + ROW_GAP);
            }
        });
    }
}

/// Where the results end now, for `greyed_since`; `None` when `ui` isn't
/// searched.
pub(crate) fn mark(ui: &Ui) -> Option<f32> {
    unseen(ui).then(|| FIND.with_borrow(|f| f.as_ref().map_or(0., |f| f.next)))
}

/// The rows found since `mark` are greyed because of `why` (UIC-117).
pub(crate) fn greyed_since(mark: f32, why: &str) {
    FIND.with_borrow_mut(|f| {
        if let Some(f) = f.as_mut().filter(|f| f.next > mark) {
            let rect =
                Rect::from_min_max(pos2(f.left, mark), pos2(f.left + f.width, f.next - ROW_GAP));
            f.greyed.push((rect, why.to_owned()));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::own_words;

    #[test]
    fn a_vectors_rows_are_found_together() {
        let (x, name) = own_words("Position X", None);
        assert_eq!(x, "Position x y z");
        let (y, name) = own_words("Y", name.as_deref());
        assert_eq!(y, x);
        assert_eq!(own_words("Z", name.as_deref()).0, x);
        // The next row starts afresh.
        assert_eq!(own_words("Size", name.as_deref()), ("Size".into(), None));
        let (_, name) = own_words("Shear XY", None);
        assert_eq!(own_words("YZ", name.as_deref()).0, "Shear xy xz yz");
    }
}
