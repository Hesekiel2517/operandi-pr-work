//! A failed Save or Open is loud: a dialog with the reason, the scene stays
//! dirty, and its name and path don't change. A scene whose materials may
//! look different than when it was saved says so when it opens.
use crate::tests::{box_app, draw, key};
use crate::*;

#[test]
fn a_failed_save_shows_a_dialog_and_keeps_the_scene_dirty() {
    let mut a = box_app();
    assert!(a.dirty());
    let label = a.scene_label();
    let bad = std::env::temp_dir().join("operandi-no-such-directory-big-save/Guitar.opscene");
    assert!(!a.save(bad.clone()));
    assert!(a.dirty(), "title keeps its *");
    assert_eq!(a.path, None);
    assert_eq!(a.scene_label(), label);
    assert!(!a.status.contains("saved"), "{}", a.status);
    let (title, message) = *a.file_error.clone().expect("a dialog");
    assert_eq!(title, "Save");
    assert!(message.contains("not saved"), "{message}");
    assert!(
        message.contains("Cannot create a temporary file"),
        "{message}"
    );
    assert!(!bad.exists());
    // The dialog is modal and OK closes it.
    let ctx = Context::default();
    theme::install(&ctx);
    draw(&mut a, &ctx, vec2(1200., 800.), vec![]);
    assert!(a.has_modal());
    draw(&mut a, &ctx, vec2(1200., 800.), vec![]);
    draw(&mut a, &ctx, vec2(1200., 800.), vec![key(Key::Enter)]);
    assert!(a.file_error.is_none());
    assert!(a.dirty());
}

#[test]
fn a_failed_open_shows_a_dialog_and_keeps_the_current_scene() {
    let mut a = box_app();
    let before = a.editor.scene.clone();
    let dir = std::env::temp_dir().join(format!("operandi-open-error-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("Broken.opscene");
    std::fs::write(
        &path,
        b"{\"format\": \"Operandi\", \"version\": 34, \"scene\": 1}",
    )
    .unwrap();
    a.open(path.clone());
    assert_eq!(a.editor.scene, before);
    assert_eq!(a.path, None);
    let (title, message) = *a.file_error.clone().expect("a dialog");
    assert_eq!(title, "Open");
    assert!(message.contains("Broken.opscene"), "{message}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Where test `name` keeps its scene.
fn old_scene_path(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("operandi-old-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("Old.opscene")
}

/// A saved box scene at `path` whose stored material copy has another
/// roughness than its layers, as an older build could have left it.
pub(crate) fn write_scene_with_another_copy(path: &std::path::Path) {
    use operandi_core::shader_tree::{NewLayer, ShaderTreeEdit};
    let mut a = box_app();
    a.editor
        .dispatch(Command::ShaderTree(ShaderTreeEdit::Add {
            layer: NewLayer::Constant,
            selected: None,
        }))
        .unwrap();
    let bytes = persistence::encode(&a.editor.scene).unwrap();
    let mut doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    for graph in doc["material_graphs"]["graphs"].as_array_mut().unwrap() {
        graph["materialx"] = "<materialx version=\"1.39\"></materialx>".into();
    }
    std::fs::write(path, doc.to_string()).unwrap();
}

#[test]
fn opening_a_scene_whose_materials_may_look_different_says_so() {
    let path = old_scene_path("open");
    write_scene_with_another_copy(&path);
    let mut a = box_app();
    a.saved = a.editor.scene.clone();
    a.open(path.clone());
    assert_eq!(a.path.as_deref(), Some(path.as_path()), "it opened");
    assert!(!a.dirty(), "opening changes nothing");
    let (title, message) = *a.file_error.take().expect("a dialog");
    assert_eq!(title, "Open");
    assert!(message.contains("may render differently"), "{message}");
    assert!(message.contains("Default"), "{message}");
    // Saving writes the copy again, so the next open has nothing to say.
    assert!(a.save(path.clone()));
    let (_, changed) = persistence::load_with_changed_materials(&path).unwrap();
    assert!(changed.is_empty(), "{changed:?}");
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn an_agent_opening_such_a_scene_reads_it_in_the_answer() {
    let path = old_scene_path("agent");
    write_scene_with_another_copy(&path);
    let mut bridge = operandi_mcp::Bridge::new();
    let args = serde_json::json!({ "path": path });
    let answer = bridge.call("scene_load", &args).unwrap();
    let names = &answer["materials_that_may_look_different"];
    assert_eq!(*names, serde_json::json!(["Default"]), "{answer}");
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}
