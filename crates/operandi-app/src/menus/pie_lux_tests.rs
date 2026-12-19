//! The viewport-modes trial's shading pie (pie_lux.rs): Lux and Simple,
//! Materials on/off, Random and the short Display menu.
use crate::pie_menu::{self, Mark};
use crate::tests::box_app;
use crate::view::advanced_view::{Detail, SIMPLE_DEFAULT_LOOK};
use crate::view::view_display::Style;

/// Simple switches to Lux at the Simple level with the old Default
/// style's light levels, smoothed; Lux turns the richer level back on.
#[test]
fn simple_and_lux_slots_switch_the_engine_and_mark_themselves() {
    let mut a = box_app();
    a.execute("Lux Preset Simple");
    let s = &a.display.settings;
    assert_eq!(s.active.style, Style::Advanced);
    assert_eq!(s.drawing.advanced.detail, Detail::Simple);
    let simple = s.drawing.advanced.simple;
    assert_eq!((simple.ambient, simple.key), SIMPLE_DEFAULT_LOOK);
    assert!(simple.smooth);
    assert_eq!(a.pie_status("Lux Preset Simple").mark, Mark::Choice(true));
    assert_eq!(a.pie_status("Lux Preset Quality").mark, Mark::Choice(false));
    a.execute("Lux Preset Quality");
    assert_ne!(a.display.settings.drawing.advanced.detail, Detail::Simple);
    assert_eq!(a.pie_status("Lux Preset Quality").mark, Mark::Choice(true));
    a.execute("Shading Wireframe");
    assert_eq!(a.pie_status("Lux Preset Quality").mark, Mark::Choice(false));
}

/// Materials on/off flips image maps, normal maps and bump maps together.
#[test]
fn materials_toggle_flips_all_three() {
    let mut a = box_app();
    let flags = |a: &crate::Operandi| {
        let o = a.display.settings.drawing.advanced;
        (o.textures, o.normal_maps, o.bump_maps)
    };
    assert_eq!(flags(&a), (true, true, true));
    a.execute("Toggle Materials");
    assert_eq!(flags(&a), (false, false, false));
    assert_eq!(a.pie_status("Toggle Materials").mark, Mark::Toggle(false));
    a.execute("Toggle Materials");
    assert_eq!(flags(&a), (true, true, true));
}

/// Random and Matcap are pickable by name; Advanced still names Lux.
#[test]
fn new_and_old_names_reach_the_styles() {
    let mut a = box_app();
    for (line, style) in [
        ("Shading Random", Style::Random),
        ("Shading Matcap", Style::Reflection),
        ("Shading Advanced", Style::Advanced),
        ("Shading Lux", Style::Advanced),
    ] {
        a.execute(line);
        assert_eq!(a.display.settings.active.style, style, "{line}");
    }
    assert_eq!(Style::Advanced.label(), "Lux");
    assert_eq!(Style::Advanced.old_label(), Some("Advanced"));
}

/// The shading pie holds the trial's slots, Hidden Line's place left
/// empty until its behaviour is specified.
#[test]
fn shading_pie_has_the_trial_slots() {
    let pie = crate::Operandi::empty()
        .pie_named(pie_menu::SHADING)
        .expect("the shading pie ships");
    let labels: Vec<_> = (0..pie_menu::SLOTS)
        .map(|i| pie.slot(i).map(|e| e.label.clone()))
        .collect();
    let want = [
        Some("Wire"),
        None,
        Some("Lux"),
        Some("Materials"),
        Some("Simple"),
        Some("Random"),
        Some("VMap"),
        Some("Matcap"),
    ];
    assert_eq!(
        labels.iter().map(|l| l.as_deref()).collect::<Vec<_>>(),
        want
    );
    let a = box_app();
    for i in 0..pie_menu::SLOTS {
        if let Some(e) = pie.slot(i) {
            assert!(!a.pie_status(&e.command).unknown, "{}", e.label);
        }
    }
}
