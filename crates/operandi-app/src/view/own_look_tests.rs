//! New views' wireframe defaults, and the look Quality and Performance
//! leave to the user (Jason 2026-12-29).
use crate::tests::box_app;
use crate::view::view_display::{Group, Include, Style, WIRE_OPACITY};
use crate::*;

fn preset(a: &mut Operandi, name: &str) {
    a.execute(&format!("Viewport Preset {name}"));
}

/// The inactive meshes' look and the active meshes' Wireframe Opacity.
fn own(a: &Operandi) -> (Group, u8) {
    let s = &a.display.settings;
    (s.inactive, s.active.opacity)
}

/// A view whose inactive look and wire opacity are the user's.
fn styled_app() -> Operandi {
    let mut a = box_app();
    a.display = a.new_view_display();
    a.display.set_style(Style::Gooch, true);
    a.display.settings.inactive.opacity = 35;
    a.display.settings.active.opacity = 45;
    a
}

#[test]
fn new_views_start_with_faint_wires_and_inactive_wireframe() {
    let s = Operandi::empty().new_view_display().settings;
    assert_eq!(WIRE_OPACITY, 20);
    assert_eq!(s.active.opacity, WIRE_OPACITY);
    assert_eq!(s.active.style, Style::Advanced);
    assert_eq!(s.inactive.style, Style::Wireframe);
    assert_eq!(s.inactive.opacity, WIRE_OPACITY);
}

/// A saved "Default for 3D Viewport" still wins over both.
#[test]
fn a_saved_default_wins() {
    let mut a = box_app();
    let mut saved = a.new_view_display().settings;
    saved.active.opacity = 70;
    saved.inactive.style = Style::Cel;
    a.corner.properties.presets.default = Some(saved);
    assert_eq!(a.new_view_display().settings, saved);
}

#[test]
fn quality_and_performance_keep_the_inactive_look_and_wire_opacity() {
    let mut a = styled_app();
    let before = own(&a);
    for name in ["Quality", "Performance", "Quality"] {
        preset(&mut a, name);
        assert_eq!(own(&a), before, "{name}");
        assert_eq!(a.shading_button_label(), name);
    }
}

/// Matcap and Hidden Line cover the user's look; Performance uncovers it.
#[test]
fn performance_after_another_preset_brings_the_own_look_back() {
    let mut a = styled_app();
    let before = own(&a);
    preset(&mut a, "Matcap");
    preset(&mut a, "Hidden Line");
    assert_eq!(a.display.settings.inactive.style, Style::HiddenLine);
    preset(&mut a, "Performance");
    assert_eq!(own(&a), before);
}

/// A change made while another preset is on is the user's and stays.
#[test]
fn a_change_made_under_another_preset_stays() {
    let mut a = styled_app();
    preset(&mut a, "Matcap");
    a.display.set_style(Style::Cel, true);
    a.display.settings.active.opacity = 60;
    preset(&mut a, "Quality");
    assert_eq!(a.display.settings.inactive.style, Style::Cel);
    assert_eq!(a.display.settings.active.opacity, 60);
}

/// A preset the user saved is their own look too.
#[test]
fn a_saved_presets_look_stays() {
    let mut a = styled_app();
    let mut mine = a.display.settings;
    mine.inactive.style = Style::Cel;
    let all = Include {
        drawing: true,
        active: true,
        inactive: true,
    };
    a.view_presets.save("Mine", &mine, all).unwrap();
    preset(&mut a, "Mine");
    preset(&mut a, "Performance");
    assert_eq!(a.display.settings.inactive.style, Style::Cel);
}

/// Hidden Line is only its wire, so it doesn't take the fainter default.
#[test]
fn hidden_line_keeps_its_stronger_wire() {
    let mut a = styled_app();
    preset(&mut a, "Hidden Line");
    assert_eq!(a.display.settings.active.opacity, 70);
}
