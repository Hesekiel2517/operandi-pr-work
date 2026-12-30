//! `image.list`: the scene's images as JSON, for scripts and kits. A kit
//! that loads pictures finds the id and name each one got.
use crate::backdrop::SceneImage;
use serde_json::{Map, Value, json};

/// The handler behind the registry entry: a query changes nothing.
pub fn run(
    _: &mut crate::Editor,
    _: &str,
    _: &Map<String, Value>,
) -> Result<Option<crate::Command>, String> {
    Ok(None)
}

pub fn answer(
    e: &crate::Editor,
    name: &str,
    _: &Map<String, Value>,
) -> Option<Result<String, String>> {
    (name == "image.list").then(|| {
        let images: Vec<Value> = e.scene.images.iter().map(row).collect();
        Ok(json!({ "images": images }).to_string())
    })
}

fn row(image: &SceneImage) -> Value {
    json!({
        "id": image.id,
        "name": image.name,
        "path": image.path,
        "width": image.width,
        "height": image.height,
        "sequence": image.sequence.is_some(),
    })
}
