//! Explicit 2025 RGB and alpha overrides are present both in the object
//! clip table and in each image node referencing the file.
use super::*;
use crate::interchange::lwo_write::image::{
    Still,
    color::{Color, Space},
};

fn gamma(scene: &Scene) -> f64 {
    scene
        .shader_tree
        .nodes
        .iter()
        .find_map(|node| {
            if let NodeKind::Texture(layer) = &node.kind
                && let TextureSource::ImageMap { settings, .. } = &layer.source
            {
                return Some(settings.gamma);
            }
            None
        })
        .expect("image layer")
}

#[test]
fn explicit_linear_and_srgb_survive_native_reopen() {
    for (rgb, alpha, value) in [
        (Space::Linear, Space::Srgb, 2.2),
        (Space::Srgb, Space::Linear, 1.),
    ] {
        let pic = Still {
            normal: false,
            settings: Default::default(),
            path: "swatch.png".into(),
            uv: "UVMap".into(),
            color: Color {
                rgb: Some(rgb),
                alpha: Some(alpha),
            },
        };
        let scene = import_bytes(
            &object(&network("paint", true, Some(B(pic.encode())))),
            "explicit",
        )
        .scene;
        let native =
            crate::persistence::decode(&crate::persistence::encode(&scene).unwrap()).unwrap();
        assert_eq!(gamma(&native), value);
        let bytes = exported_maps(&native, true);
        for id in [b"CLRS", b"CLRA"] {
            assert_eq!(bytes.windows(4).filter(|w| *w == id).count(), 2);
        }
        assert_eq!(gamma(&import_bytes(&bytes, "again").scene), value);
    }
}

#[test]
fn numbered_clip_can_override_the_inline_rgb() {
    let scene = import_bytes(
        &object(&network("paint", true, Some(B(image_data())))),
        "defaults",
    )
    .scene;
    let mut bytes = exported_maps(&scene, true);
    let settings = B::default().chunk(b"CLRS", B::default().u32(0)).0;
    let start = bytes.windows(4).position(|w| w == b"CLIP").unwrap();
    let count = u32::from_be_bytes(bytes[start - 4..start].try_into().unwrap());
    let end = start + count as usize;
    for pos in [4, start - 4] {
        let n = u32::from_be_bytes(bytes[pos..pos + 4].try_into().unwrap());
        bytes[pos..pos + 4].copy_from_slice(&(n + settings.len() as u32).to_be_bytes());
    }
    bytes.splice(end..end, settings);
    let scene = import_bytes(&bytes, "override").scene;
    assert_eq!(gamma(&scene), 2.2);
    let native = crate::persistence::decode(&crate::persistence::encode(&scene).unwrap()).unwrap();
    let synced = exported_maps(&native, true);
    assert_eq!(synced.windows(4).filter(|w| *w == b"CLRS").count(), 2);
    assert_eq!(gamma(&import_bytes(&synced, "synced").scene), 2.2);
}
