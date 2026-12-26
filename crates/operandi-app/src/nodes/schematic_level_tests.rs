//! The shared Schematic level shell (plan 3.6, #2548).

use crate::node_canvas::model::{BoxId, CanvasBox, CanvasModel};
use crate::nodes::schematic_level::{LevelShell, fit_bounds};
use eframe::egui::{Pos2, Rect};
use std::collections::BTreeSet;

fn model() -> CanvasModel {
    let b = |key: &str, x: f32| CanvasBox {
        id: BoxId::new(key),
        rect: [x, 0., 100., 50.],
        ..CanvasBox::default()
    };
    CanvasModel {
        boxes: vec![b("a", 0.), b("b", 300.)],
        ..CanvasModel::default()
    }
}

#[test]
fn fit_frames_every_node_or_only_the_selected_ones() {
    let m = model();
    let all = fit_bounds(&m, None);
    assert_eq!(
        all,
        Rect::from_min_max(Pos2::new(0., 0.), Pos2::new(400., 50.))
    );
    let only: BTreeSet<String> = ["b".to_owned()].into();
    let sel = fit_bounds(&m, Some(&only));
    assert_eq!(
        sel,
        Rect::from_min_max(Pos2::new(300., 0.), Pos2::new(400., 50.))
    );
    let empty = fit_bounds(&CanvasModel::default(), None);
    assert_eq!(empty, Rect::from_min_max(Pos2::ZERO, Pos2::ZERO));
}

#[test]
fn single_is_the_one_selected_node_only() {
    let mut s = LevelShell::default();
    assert_eq!(s.single(), None);
    s.select_only(Some("a".into()), None);
    assert_eq!(s.single(), Some("a"));
    assert!(s.selected_wires.is_empty());
    s.selected.insert("b".into());
    assert_eq!(s.single(), None, "two nodes: no single one");
    s.select_only(None, Some("chain:1".into()));
    assert!(s.selected.is_empty());
    assert_eq!(
        s.selected_wires.iter().next().map(String::as_str),
        Some("chain:1")
    );
}

#[test]
fn a_fit_is_due_after_asking_and_zoom_reset_keeps_the_pan() {
    let mut s = LevelShell::default();
    s.view.fitted = true;
    s.view.zoom = 2.5;
    s.view.pan = eframe::egui::vec2(10., 20.);
    s.fit(true);
    assert!(!s.view.fitted, "Fit asks for a new frame");
    s.zoom_reset();
    assert_eq!(s.zoom(), 1.);
    assert_eq!(s.view.pan, eframe::egui::vec2(10., 20.));
}
