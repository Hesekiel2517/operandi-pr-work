//! Item mode's silhouette outline (UIC-316) and picking what Item mode
//! draws (a MeshBlend Item has no mesh of its own).
use crate::selection_preferences::{ItemHighlight, SelectionPreferences};
use crate::tests::{box_app, draw};
use crate::*;

fn view_rect() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))
}

/// The preference: Outline by default, files from before it load Outline,
/// and it leaves the component modes' fill alone.
#[test]
fn item_highlight_defaults_to_outline_and_old_files_load_it() {
    let d = SelectionPreferences::default();
    assert_eq!(d.item_highlight, ItemHighlight::Outline);
    assert!(d.item_highlight.outline() && !d.item_highlight.style());
    assert!(ItemHighlight::OutlineAndStyle.outline() && ItemHighlight::OutlineAndStyle.style());
    assert!(!ItemHighlight::Style.outline() && ItemHighlight::Style.style());
    let old: SelectionPreferences =
        serde_json::from_str(r#"{"version":1,"selection_fill_opacity":40}"#).unwrap();
    assert_eq!(old.item_highlight, ItemHighlight::Outline);
    assert_eq!(old.fill_percent(), 40, "component modes keep their fill");
    let mut style = old;
    style.item_highlight = ItemHighlight::Style;
    let text = serde_json::to_string(&style).unwrap();
    assert!(text.contains(r#""item_highlight":"Style""#), "{text}");
    assert_eq!(
        serde_json::from_str::<SelectionPreferences>(&text).unwrap(),
        style
    );
    assert_eq!(style.fill_percent(), 40);
}

/// Item mode: a click on a MeshBlend's shown surface picks the MeshBlend
/// Item, though the saved scene gives it no mesh (its source here is
/// hidden, so before the fix the click found nothing).
#[test]
fn item_mode_picks_a_meshblend_on_its_shown_surface() {
    let mut a = box_app();
    let source = a.editor.scene.items[0].id;
    a.execute_line("meshblend.new");
    let blend = a
        .editor
        .scene
        .selection
        .item
        .expect("the new MeshBlend is selected");
    assert_ne!(blend, source);
    assert!(a.editor.scene.item(blend).unwrap().mesh.faces.is_empty());
    a.editor.scene.item_mut(source).unwrap().visible = false;
    a.run(Command::Mode(Mode::Item));
    let r = view_rect();
    let at = a.camera.project(DVec3::ZERO, r).unwrap().0;
    // The first look starts the blend's evaluation; wait for its result.
    let _ = a.pick_component(at, r);
    a.editor.mesh_stack.wait();
    assert_eq!(a.pick_component(at, r), Some((blend, Component::Item)));
    assert_eq!(a.whole_item_rollover(blend), Some(blend));
    // Component modes pick the active mesh with a stack on its result
    // (MSS-30/31): a polygon of the blend's shown surface.
    a.run(Command::Mode(Mode::Polygon));
    assert!(matches!(
        a.pick_component(at, r),
        Some((id, Component::Polygon(_))) if id == blend
    ));
}

/// Read back from the graphics card: with Item Highlight Outline a
/// selected cube changes only a thin ring at its silhouette, in the
/// selection colour, and its inside (faces and interior edges) draws as
/// unselected; Style tints the whole cube; Outline + Style does both. A
/// selected MeshBlend gets the outline too.
#[test]
fn outline_draws_only_the_silhouette_in_the_selection_colour() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        println!("no graphics device");
        return;
    };
    let size = vec2(900., 600.);
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut a = Operandi::empty();
    a.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::cube_geometry(DVec3::ZERO, DVec3::ONE)
            .unwrap()
            .into();
    a.camera.view = crate::camera::View::Perspective;
    a.frame(false);
    let picture = |a: &mut Operandi| {
        for _ in 0..3 {
            let _ = draw(a, &ctx, size, vec![]);
        }
        let (_, [w, h], pixels) = a.viewport_gpu.as_ref().unwrap().read_views().remove(0);
        (w as usize, h as usize, pixels)
    };
    let differing = |p: &[u8], q: &[u8]| -> Vec<usize> {
        p.chunks(4)
            .zip(q.chunks(4))
            .enumerate()
            .filter(|(_, (p, q))| p.iter().zip(*q).any(|(a, b)| a.abs_diff(*b) > 12))
            .map(|(i, _)| i)
            .collect()
    };
    a.run(Command::Mode(Mode::Item));
    let mesh = a.editor.scene.items[0].id;
    a.editor.scene.selection.item = None;
    a.editor.scene.selection.others.clear();
    assert!(a.editor.scene.selected_items().is_empty());
    let (w, h, plain) = picture(&mut a);
    let centre = (h / 2) * w + w / 2;
    a.editor.scene.selection.item = Some(mesh);
    assert_eq!(a.editor.scene.selected_items(), vec![mesh]);

    // Style: the old look, the whole cube tinted.
    a.selection_preferences.item_highlight = ItemHighlight::Style;
    let styled = differing(&plain, &picture(&mut a).2);
    assert!(
        styled.len() > 1000,
        "Style tints the cube ({})",
        styled.len()
    );
    assert!(styled.contains(&centre), "the tint covers the middle");

    // Outline: a ring only; the middle draws as unselected.
    a.selection_preferences.item_highlight = ItemHighlight::Outline;
    let (_, _, outlined) = picture(&mut a);
    let ring = differing(&plain, &outlined);
    assert!(!ring.is_empty(), "the outline draws");
    assert!(!ring.contains(&centre), "no tint inside the item");
    assert!(
        ring.len() * 3 < styled.len(),
        "a thin ring ({} vs {})",
        ring.len(),
        styled.len()
    );
    let accent = crate::theme::viewport::selection().to_srgba_unmultiplied();
    // Every changed pixel moves toward the selection colour (edge
    // pixels only partly: the outline is anti-aliased).
    let distance = |px: &[u8]| -> u32 {
        px[..3]
            .iter()
            .zip(&accent[..3])
            .map(|(a, b)| u32::from(a.abs_diff(*b)))
            .sum()
    };
    let toward = ring
        .iter()
        .filter(|&&i| distance(&outlined[i * 4..i * 4 + 4]) < distance(&plain[i * 4..i * 4 + 4]))
        .count();
    assert!(
        toward * 10 >= ring.len() * 9,
        "the ring is the selection colour ({toward} of {})",
        ring.len()
    );

    // Outline + Style: the tint and the ring around it.
    a.selection_preferences.item_highlight = ItemHighlight::OutlineAndStyle;
    let both = differing(&plain, &picture(&mut a).2);
    assert!(both.len() >= styled.len());
    let both: std::collections::HashSet<_> = both.into_iter().collect();
    assert!(ring.iter().all(|i| both.contains(i)), "the ring stays");

    // A selected MeshBlend (its source hidden) shows the outline too.
    a.selection_preferences.item_highlight = ItemHighlight::Outline;
    a.execute_line("meshblend.new");
    let blend = a.editor.scene.selection.item.unwrap();
    a.editor.scene.item_mut(mesh).unwrap().visible = false;
    a.editor.mesh_stack.wait();
    a.editor.scene.selection.item = None;
    a.editor.scene.selection.others.clear();
    let _ = picture(&mut a);
    a.editor.mesh_stack.wait();
    let (_, _, unselected) = picture(&mut a);
    a.editor.scene.selection.item = Some(blend);
    let ring = differing(&unselected, &picture(&mut a).2);
    assert!(!ring.is_empty(), "the MeshBlend's outline draws");
    assert!(!ring.contains(&centre), "no tint inside the MeshBlend");
}
