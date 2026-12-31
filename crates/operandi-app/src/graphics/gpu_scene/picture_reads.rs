//! How the viewport reads a picture's numbers: decoded from sRGB to linear
//! colour, or as they are. Renders do it by what the picture drives and by
//! the image's Colorspace (`render/image_colorspace.rs`, RP-02); this gives
//! the viewport the same rule.
//!
//! A read that takes the plain numbers names its picture by a second id
//! (`plain_id`), so the material programs and the averages tell the two
//! reads of one picture apart, each with a texture of its own.
use super::*;
use operandi_core::backdrop::ImageColorspace;
use operandi_core::shader_eval::{Ch, Surface};
use operandi_core::shader_tree::{Node, NodeKind, ShaderTree, TextureEffect};
use std::collections::BTreeMap;

/// Set on a scene image's id to read its pixels as plain numbers. Scene
/// ids count up from 1, so they never reach it.
const PLAIN: u64 = 1 << 62;
/// Set on the ids of graph pictures (`graph_view::image_id`), which say in
/// their own nodes how they are read.
const GRAPH: u64 = 1 << 63;

/// Per scene image, whether a colour effect and a number effect read its
/// pixels as plain numbers. Images neither does aren't listed.
pub(super) type PlainReads = BTreeMap<u64, [bool; 2]>;

/// The scene image a read's id names, and whether it takes the pixels as
/// plain numbers.
pub(super) fn read_of(id: u64) -> (u64, bool) {
    if id & GRAPH == 0 && id & PLAIN != 0 {
        (id & !PLAIN, true)
    } else {
        (id, false)
    }
}

/// Which reads of `scene`'s images take plain numbers. `images`: the
/// pictures as loaded.
pub(super) fn plain_reads(
    scene: &operandi_core::Scene,
    images: &BTreeMap<u64, Option<Arc<ImageData>>>,
) -> PlainReads {
    let mut out = PlainReads::new();
    for i in &scene.images {
        let Some(Some(data)) = images.get(&i.id) else {
            continue;
        };
        if data.encoded_linear {
            continue;
        }
        let reads = [false, true].map(|number| match i.colorspace {
            ImageColorspace::Linear => true,
            // A float file's numbers are linear already.
            ImageColorspace::Default if holds_floats(&i.path) => true,
            space => space.reads_as_data(number),
        });
        if reads != [false; 2] {
            out.insert(i.id, reads);
        }
    }
    out
}

/// Whether a picture file holds linear floats, by its name, as renders
/// tell (`picture_colorspace` in operandi_cycles.cpp).
fn holds_floats(path: &str) -> bool {
    let ext = std::path::Path::new(path).extension();
    ext.and_then(|e| e.to_str())
        .is_some_and(|e| ["exr", "hdr", "pfm"].contains(&e.to_ascii_lowercase().as_str()))
}

impl MaterialLooks {
    /// `surface` with its pictures named by how they are read.
    pub(super) fn with_picture_reads(&self, surface: Surface) -> Surface {
        if self.plain_reads.is_empty() {
            return surface;
        }
        surface.with_image_ids(&|id, number| self.read_id(id, number))
    }
    /// The id naming scene image `id` as a `number` or a colour effect
    /// reads it.
    fn read_id(&self, id: u64, number: bool) -> u64 {
        match self.plain_reads.get(&id) {
            Some(plain) if plain[usize::from(number)] => id | PLAIN,
            _ => id,
        }
    }
    /// The read an image layer makes for its own effect, so its picture is
    /// given a place on the card (`plan_pictures`).
    pub(super) fn layer_read(&self, tree: &ShaderTree, node: &Node) -> Option<u64> {
        let image = tree.layer_image(node.id)?;
        let NodeKind::Texture(t) = &node.kind else {
            return None;
        };
        let number = match t.effect {
            TextureEffect::LayerMask | TextureEffect::GroupMask => true,
            effect => Ch::of_effect(effect).is_some_and(|ch| !ch.is_color() || ch == Ch::NormalMap),
        };
        Some(self.read_id(image, number))
    }
}

impl ImageData {
    /// The average of the pixels: linear colour, or the `plain` numbers.
    pub(super) fn average_as(&self, plain: bool) -> Option<[f64; 4]> {
        let average = self.average?;
        let [r, g, b] = self.plain_average;
        Some(if plain {
            [r, g, b, average[3]]
        } else {
            average
        })
    }
}

#[cfg(test)]
#[path = "picture_reads_tests.rs"]
mod tests;
