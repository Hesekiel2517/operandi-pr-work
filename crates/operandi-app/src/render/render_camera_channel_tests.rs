//! The render camera's channel in the app: the Frame tab's row, the pass
//! table's camera menu, the channel rows and a playblast that cuts.
use crate::anim::channel_value_editors::{Edit, ValueKind, edit_line, shown_text, value_kind};
use crate::form::status::ChannelStatus;
use crate::tests::{box_app, draw};
use crate::*;
use operandi_core::render_camera_channel;

const CHANNEL: &str = "layer:0:renderCamera";

/// The box app with two cameras, the first rendering, keyed to cut to the
/// second at frame 10.
fn cutting() -> (Operandi, [u64; 2]) {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Item));
    let ids = [(); 2].map(|()| {
        a.run(Command::NewCamera);
        a.editor.scene.selection.item.unwrap()
    });
    a.run(Command::SetRenderCamera(ids[0]));
    for (frame, id) in [(0, ids[0]), (10, ids[1])] {
        line(
            &mut a,
            &format!("operandi.key.add channel:{CHANNEL} frame:{frame} value:{id}"),
        );
    }
    line(&mut a, "operandi.time.set frame:0");
    (a, ids)
}

fn line(a: &mut Operandi, text: &str) {
    a.execute(text);
    assert_eq!(a.last_failure, None, "{text}: {}", a.status);
}

fn light(a: &Operandi) -> Option<ChannelStatus> {
    a.row_light(&[render_camera_channel::key()])
        .unwrap()
        .status()
}

#[test]
fn its_row_shows_the_key_light() {
    let (mut a, _) = cutting();
    assert_eq!(light(&a), Some(ChannelStatus::Key));
    line(&mut a, "operandi.time.set frame:5");
    assert_eq!(light(&a), Some(ChannelStatus::Animated));
    line(&mut a, "operandi.key.autoKey mode:off");
    let other = a.editor.scene.render_camera();
    let ids: Vec<u64> = a.camera_items().iter().map(|c| c.0).collect();
    let pick = *ids.iter().find(|id| Some(**id) != other).unwrap();
    a.run(Command::SetRenderCamera(pick));
    assert_eq!(light(&a), Some(ChannelStatus::Edited));
}

#[test]
fn a_channel_row_names_the_camera_and_sets_it() {
    let (mut a, [first, second]) = cutting();
    let key = render_camera_channel::key();
    assert!(value_kind(&a.editor.scene, &key) == ValueKind::ItemRef);
    let name = |a: &Operandi, id| a.editor.scene.item(id).unwrap().name.clone();
    assert_eq!(shown_text(&a.editor.scene, &key), Some(name(&a, first)));
    let set = edit_line(&a.editor.scene, &key, &Edit::Item(Some(second))).unwrap();
    line(&mut a, &set);
    assert_eq!(shown_text(&a.editor.scene, &key), Some(name(&a, second)));
}

#[test]
fn the_view_through_the_render_camera_follows_a_playblasts_cuts() {
    let ctx = Context::default();
    let (mut a, [first, second]) = cutting();
    let size = egui::vec2(1000., 700.);
    let _ = draw(&mut a, &ctx, size, vec![]);
    let dir = std::env::temp_dir().join(format!("operandi-pb-cut-{}", std::process::id()));
    line(
        &mut a,
        &format!(
            "operandi.view.playblast start:0 end:12 camera:render format:images open:false folder:{{{}}}",
            dir.display()
        ),
    );
    let _ = draw(&mut a, &ctx, size, vec![]);
    for (frame, want) in [(9, first), (10, second)] {
        line(&mut a, &format!("operandi.time.set frame:{frame}"));
        assert_eq!(a.through_camera(), Some(want), "frame {frame}");
    }
    line(&mut a, "operandi.render.cancelRange");
    let _ = draw(&mut a, &ctx, size, vec![]);
    let _ = std::fs::remove_dir_all(dir);
}
