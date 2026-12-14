//! The Viewport Toggles pie (`pie.toggles`, Ctrl+1): its slots and the
//! Background Shading toggle (PF-08).
use crate::pie_menu::{self, Mark, Pie};
use crate::tests::box_app;
use crate::*;

fn pie() -> Pie {
    Operandi::empty()
        .pie_named(pie_menu::TOGGLES)
        .expect("the Viewport Toggles pie ships")
}

/// The pie's slot whose label is `label`.
fn slot(label: &str) -> String {
    let pie = pie();
    (0..pie_menu::SLOTS)
        .find_map(|i| pie.slot(i).filter(|e| e.label == label))
        .unwrap_or_else(|| panic!("no slot {label}"))
        .command
        .clone()
}

/// PF-08: clockwise from the top, Lights, Cameras, Wireframe, Vertices,
/// Grid, Background Shading, Texture Locators, Locators; every slot runs a
/// command Operandi knows.
#[test]
fn toggles_pie_slots() {
    let pie = pie();
    let labels: Vec<Option<&str>> = (0..pie_menu::SLOTS)
        .map(|i| pie.slot(i).map(|e| e.label.as_str()))
        .collect();
    assert_eq!(
        labels,
        [
            Some("Lights"),
            Some("Cameras"),
            Some("Wireframe"),
            Some("Vertices"),
            Some("Grid"),
            Some("Toggle Background Shading"),
            Some("Texture Locators"),
            Some("Locators"),
        ]
    );
    let a = box_app();
    for i in 0..pie_menu::SLOTS {
        if let Some(e) = pie.slot(i) {
            let status = a.pie_status(&e.command);
            assert!(!status.unknown && status.enabled, "{}", e.label);
        }
    }
}

/// PF-08: Background Shading flips the inactive (background) meshes
/// between drawing like the active ones and wireframe; the viewport's
/// gradient backdrop is left alone, and nothing goes on the undo stack.
#[test]
fn background_shading_flips_the_inactive_meshes_not_the_backdrop() {
    let mut a = box_app();
    let undo = a.editor.history.undo.len();
    let backdrop = a.display.settings.drawing.background;
    let line = slot("Toggle Background Shading");
    let same = |a: &Operandi| a.display.settings.drawing.inactive_same_as_active;
    // From wireframe: on to "same as active", lit.
    a.set_inactive_style(view_display::Style::Wireframe);
    assert_eq!(a.pie_status(&line).mark, Mark::Toggle(false));
    a.execute(&line);
    assert!(same(&a), "{}", a.status);
    assert_eq!(a.pie_status(&line).mark, Mark::Toggle(true));
    // And back to wireframe.
    a.execute(&line);
    assert!(!same(&a), "{}", a.status);
    assert!(a.inactive_style_is(view_display::Style::Wireframe));
    assert!(!a.display.settings.drawing.inactive_invisible);
    assert_eq!(a.display.settings.drawing.background, backdrop);
    assert_eq!(a.editor.history.undo.len(), undo);
}

/// The two locator toggles flip their Viewport Properties settings.
#[test]
fn locator_toggles_flip_the_view_settings() {
    let mut a = box_app();
    let d = |a: &Operandi| {
        let d = a.display.settings.drawing;
        (d.texture_locators, d.locators)
    };
    let (tex, loc) = d(&a);
    a.execute(&slot("Texture Locators"));
    assert_eq!(d(&a), (!tex, loc));
    a.execute(&slot("Locators"));
    assert_eq!(d(&a), (!tex, !loc));
}
