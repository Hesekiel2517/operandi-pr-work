//! Where a panel's search puts the rows it finds (UIC-335): the next free
//! line of the results, and the found rows that are greyed.
//!
//! Which rows are found is `form::find_rows`'s job. This part is here, under
//! it, because `unavailable` and `range_labels` report to it and controls
//! don't reach up (docs/AREA_DEPENDENCIES.md).
use eframe::egui::{Rect, Ui, pos2, vec2};
use std::cell::RefCell;

pub(crate) struct Found {
    left: f32,
    width: f32,
    /// Space between two rows.
    gap: f32,
    /// The top of the next free line.
    next: f32,
    /// Greyed rows drawn and why, for their hover text.
    greyed: Vec<(Rect, String)>,
}

impl Found {
    /// Results filling `area` from its top.
    pub(crate) fn new(area: Rect, gap: f32) -> Self {
        Self {
            left: area.left(),
            width: area.width(),
            gap,
            next: area.top(),
            greyed: Vec::new(),
        }
    }

    pub(crate) fn next(&self) -> f32 {
        self.next
    }

    pub(crate) fn greyed(&self) -> &[(Rect, String)] {
        &self.greyed
    }
}

thread_local! {
    static FOUND: RefCell<Option<Found>> = const { RefCell::new(None) };
}

/// Starts (`Some`) or ends a search; returns the one before it.
pub(crate) fn replace(found: Option<Found>) -> Option<Found> {
    FOUND.replace(found)
}

/// Whether `ui` is part of the unseen pages of a search.
pub(crate) fn unseen(ui: &Ui) -> bool {
    !ui.clip_rect().is_positive() && FOUND.with_borrow(Option::is_some)
}

/// Room for what comes next, `height` high. Only during a search.
pub(crate) fn line(height: f32) -> Rect {
    FOUND.with_borrow(|f| {
        let f = f.as_ref().expect("searching");
        Rect::from_min_size(pos2(f.left, f.next), vec2(f.width, height))
    })
}

/// What was drawn last ends at `y`.
pub(crate) fn end_at(y: f32) {
    FOUND.with_borrow_mut(|f| {
        if let Some(f) = f {
            f.next = y + f.gap;
        }
    });
}

/// What the row being drawn holds reaches down to `y` (a field's min/max
/// labels).
pub(super) fn reaches(ui: &Ui, y: f32) {
    if ui.clip_rect().is_positive() {
        FOUND.with_borrow_mut(|f| {
            if let Some(f) = f {
                f.next = f.next.max(y + f.gap);
            }
        });
    }
}

/// Where the results end now, for `greyed_since`; `None` when `ui` isn't
/// searched.
pub(super) fn mark(ui: &Ui) -> Option<f32> {
    unseen(ui).then(|| line(0.).top())
}

/// The rows found since `mark` are greyed because of `why` (UIC-117).
pub(super) fn greyed_since(mark: f32, why: &str) {
    FOUND.with_borrow_mut(|f| {
        if let Some(f) = f.as_mut().filter(|f| f.next > mark) {
            let rect =
                Rect::from_min_max(pos2(f.left, mark), pos2(f.left + f.width, f.next - f.gap));
            f.greyed.push((rect, why.to_owned()));
        }
    });
}
