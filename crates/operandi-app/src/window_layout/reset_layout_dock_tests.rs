//! RESET-DOCK (Jason, 2026-11-27): Reset Layout docks floated Toolbox,
//! Items and Properties windows back into their columns. Switching layouts
//! still carries floating windows along (LAY-52).
use crate::floating::Panel;
use crate::tests::draw;
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);

fn frames(a: &mut Operandi, ctx: &Context, n: usize) {
    for _ in 0..n {
        draw(a, ctx, SIZE, vec![]);
    }
}

fn docked_in_main(a: &Operandi, panel: Panel) -> bool {
    a.views.main.tiles.find_pane(&panel.pane()).is_some() && !a.is_floating(panel)
}

#[test]
fn reset_layout_docks_floated_side_panels_back() {
    let root = crate::layouts_tests::data_root();
    let ctx = Context::default();
    let mut a = crate::layouts_tests::launch(&root, &ctx);
    a.execute("layout.restore Model");
    frames(&mut a, &ctx, 2);
    for panel in Panel::ALL {
        assert!(docked_in_main(&a, panel), "{panel:?} starts docked");
        a.set_floating(panel, true);
        frames(&mut a, &ctx, 1);
        assert!(a.is_floating(panel), "{panel:?} floats: {}", a.status);
    }
    a.reset_layout("Model");
    frames(&mut a, &ctx, 2);
    for panel in Panel::ALL {
        assert!(docked_in_main(&a, panel), "{panel:?} is back in its column");
    }
}

#[test]
fn switching_layouts_still_carries_a_floated_panel() {
    let root = crate::layouts_tests::data_root();
    let ctx = Context::default();
    let mut a = crate::layouts_tests::launch(&root, &ctx);
    a.execute("layout.restore Model");
    frames(&mut a, &ctx, 2);
    a.set_floating(Panel::Items, true);
    frames(&mut a, &ctx, 1);
    a.execute("layout.restore UV");
    frames(&mut a, &ctx, 2);
    assert!(a.is_floating(Panel::Items), "LAY-52: it goes with the app");
}
