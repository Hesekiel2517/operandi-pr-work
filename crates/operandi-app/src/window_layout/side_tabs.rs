//! Vertical tabs on a panel's right edge (UIC-100): full names rotated,
//! accent on the active tab's name and right edge. The same look as the
//! form's own tab strip.
use crate::*;
use theme::chrome;

/// Width of the strip.
pub(crate) const WIDTH: f32 = 22.;

/// One tab's height for `label`.
fn tab_height(ui: &Ui, label: &str) -> f32 {
    let galley = ui.painter().layout_no_wrap(
        label.into(),
        FontId::proportional(crate::typography::STANDARD_SIZE),
        chrome::text(),
    );
    let scale = ui.ctx().pixels_per_point();
    ((galley.size().x + 10.).max(46.) * scale).ceil() / scale
}

/// Draws `labels` (name, active) down `strip` and the content edge beside it. Returns the
/// clicked tab's index. Each tab's rect is recorded in `rects` (tests).
pub(crate) fn show(
    ui: &mut Ui,
    id: &str,
    strip: Rect,
    labels: &[(&str, bool)],
    rects: &mut Vec<Rect>,
) -> Option<usize> {
    rects.clear();
    let mut clicked = None;
    // UIC-102: tabs that don't fit scroll with the wheel, apart from the rows.
    let total: f32 = labels.iter().map(|(l, _)| tab_height(ui, l) + 2.).sum();
    let most = (total - strip.height()).max(0.);
    let scroll_id = Id::new((id, "tab-scroll"));
    let mut scrolled = ui.data(|d| d.get_temp::<f32>(scroll_id)).unwrap_or(0.);
    if most > 0. && ui.rect_contains_pointer(strip) {
        scrolled -= ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta).y);
    }
    scrolled = scrolled.clamp(0., most);
    ui.data_mut(|d| d.insert_temp(scroll_id, scrolled));
    let mut inside = ui.new_child(UiBuilder::new().max_rect(strip));
    inside.set_clip_rect(ui.clip_rect().intersect(strip));
    let outer = ui;
    let ui = &mut inside;
    let mut y = strip.top() - scrolled;
    for (index, &(label, is_active)) in labels.iter().enumerate() {
        let height = tab_height(ui, label);
        let hit = Rect::from_min_size(pos2(strip.left(), y), vec2(WIDTH, height));
        y += height + 2.;
        let response = ui.interact(hit, Id::new((id, index)), Sense::click());
        response.widget_info(|| {
            WidgetInfo::selected(WidgetType::SelectableLabel, true, is_active, label)
        });
        chrome::own_activation(ui, &response);
        // UIC-100: the same background across tabs, with a hover colour.
        let rect = hit;
        let fill = if response.hovered() && !is_active {
            chrome::hover()
        } else {
            chrome::header()
        };
        ui.painter().rect_filled(
            rect,
            crate::toolbox::category_corners(index, labels.len()),
            fill,
        );
        let stroke = Stroke::new(1.0f32, chrome::border());
        let (l, t, b, r) = (
            rect.left(),
            rect.top() + 0.5,
            rect.bottom() - 0.5,
            rect.right() - 0.5,
        );
        ui.painter().line_segment([pos2(l, t), pos2(r, t)], stroke);
        ui.painter().line_segment([pos2(r, t), pos2(r, b)], stroke);
        ui.painter().line_segment([pos2(r, b), pos2(l, b)], stroke);
        if is_active {
            chrome::vertical_tab_accent(ui, rect);
        }
        let color = if is_active {
            crate::theme::orange()
        } else {
            chrome::disabled_text()
        };
        ui.painter()
            .add(crate::toolbox::category_text(ui, label, rect, color));
        rects.push(hit);
        if response.clicked() {
            clicked = Some(index);
        }
    }
    // The content edge, unbroken (no tab opens into the content).
    let edge = strip.left() + 0.5;
    outer.painter().line_segment(
        [pos2(edge, strip.top()), pos2(edge, strip.bottom())],
        Stroke::new(1.0f32, chrome::border()),
    );
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_active_tabs_name_is_in_the_accent_and_the_rest_grey() {
        let ctx = Context::default();
        let out = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let strip = Rect::from_min_size(pos2(200., 10.), vec2(WIDTH, 300.));
                let labels = [("Mesh", false), ("Display", true)];
                show(ui, "t", strip, &labels, &mut Vec::new());
            });
        });
        let colour = |name: &str| {
            out.shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.job.text == name => {
                        Some(t.galley.job.sections[0].format.color)
                    }
                    _ => None,
                })
                .unwrap()
        };
        assert_eq!(colour("Display"), crate::theme::orange());
        assert_eq!(colour("Mesh"), chrome::disabled_text());
    }

    #[test]
    fn tabs_that_do_not_fit_scroll_with_the_wheel() {
        let ctx = Context::default();
        let strip = Rect::from_min_size(pos2(200., 10.), vec2(WIDTH, 100.));
        let labels = ["Frame", "Settings", "Kernel", "Imager", "Passes"].map(|l| (l, l == "Frame"));
        let frame = |events: Vec<Event>| {
            let mut rects = Vec::new();
            let input = RawInput {
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    show(ui, "t", strip, &labels, &mut rects);
                });
            });
            rects
        };
        let wheel = || Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0., -1000.),
            modifiers: Modifiers::NONE,
        };
        let at_rest = frame(vec![Event::PointerMoved(pos2(20., 50.))]);
        assert_eq!(at_rest[0].top(), strip.top());
        assert!(at_rest[4].bottom() > strip.bottom());
        // Over the rows the strip stays.
        for _ in 0..30 {
            assert_eq!(frame(vec![wheel()]), at_rest);
        }
        frame(vec![Event::PointerMoved(strip.center())]);
        let mut scrolled = Vec::new();
        for _ in 0..30 {
            scrolled = frame(vec![wheel()]);
        }
        // To the last tab and no further.
        assert_eq!(scrolled[4].bottom() + 2., strip.bottom());
    }
}
