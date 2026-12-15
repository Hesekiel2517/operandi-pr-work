//! LWO3 surface forms. Layout 2025 nests node data inside IFF FORMs.
//! Only descend through known paths. Plug-in state is opaque, never executable.
use super::{File, Rd, Surf, chunks};
use crate::materialx::import::{Surface, surface_preset};
use crate::{Result, Scene};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::collections::{BTreeMap, BTreeSet};

use crate::interchange::lwo_write::image::Still;
use std::path::Path;

mod channels;
mod edit;
mod preserve;

pub(in crate::interchange) use preserve::original_graph;

type Blocks<'a> = Vec<([u8; 4], &'a [u8])>;

fn blocks(data: &[u8]) -> Result<Blocks<'_>> {
    let mut entries = chunks(data, true)?;
    for (id, body) in &mut entries {
        if id == b"FORM" {
            let mut r = Rd::new(body);
            *id = r.id()?;
            *body = &body[4..];
        }
    }
    Ok(entries)
}

fn find<'a>(entries: &Blocks<'a>, key: &[u8; 4]) -> Option<&'a [u8]> {
    entries.iter().find(|(id, _)| id == key).map(|(_, d)| *d)
}

fn nested<'a>(mut data: &'a [u8], path: &[&[u8; 4]]) -> Result<Option<&'a [u8]>> {
    for key in path {
        let Some(child) = find(&blocks(data)?, key) else {
            return Ok(None);
        };
        data = child;
    }
    Ok(Some(data))
}

pub(super) fn read(data: &[u8], file: &mut File) -> Result<()> {
    let entries = blocks(data)?;
    let mut header = Rd::new(find(&entries, b"    ").ok_or("Missing LWO3 surface name")?);
    let name = header.s0()?;
    if name.is_empty() {
        return Err("Empty LWO3 surface name".into());
    }
    let smoothing = find(&entries, b"SMAN")
        .map(|d| Rd::new(d).f32())
        .transpose()?
        .unwrap_or_default();
    if !file.surfaces.contains_key(&name) {
        file.surface_order.push(name.clone());
    }
    file.surfaces.insert(
        name.clone(),
        Surf {
            smoothing,
            ..Default::default()
        },
    );
    file.modern.insert(name, data.to_vec());
    Ok(())
}

/// UIC-244: only the translated material drives shading. Keep the original
/// SURF body as inert, versioned provenance on its material group. A tag is
/// limited to 64 KiB. Three bytes become four base64 characters.
const PART_BYTES: usize = 64 * 1024 / 4 * 3;

pub(super) fn install(
    scene: &mut Scene,
    name: &str,
    data: &[u8],
    folder: &Path,
    notes: &mut BTreeSet<String>,
) -> Result<()> {
    let surface = match nested(data, &[b"NODS"])
        .and_then(|g| translate(g.ok_or("No LWO3 node graph")?, Some(folder)))
    {
        Ok(surface) => surface,
        Err(reason) => {
            notes.insert(format!(
                "{name}: {reason}. Used a default material and kept the LWO3 surface data"
            ));
            Surface::default()
        }
    };
    let (preset, more) = surface_preset(name, &surface, &|p| {
        Some(crate::node_graph::picture_size(p).unwrap_or((1, 1)))
    })?;
    let group = crate::preset::add_material_group(scene, &preset.scene, name)?;
    let node = scene
        .shader_tree
        .nodes
        .iter_mut()
        .find(|n| n.id == group)
        .ok_or("Missing imported LWO3 material group")?;
    node.extras.edit_tags(|tags| {
        for (part, bytes) in data.chunks(PART_BYTES).enumerate() {
            crate::item_extras::set_tag(
                tags,
                &format!("LWO3.SURF.v1.{part}"),
                &STANDARD.encode(bytes),
            )?;
        }
        Ok::<_, String>(())
    })?;
    for note in more {
        notes.insert(format!("{name}: {note}"));
    }
    Ok(())
}

struct Node<'a> {
    server: String,
    data: &'a [u8],
}

fn nodes(data: &[u8]) -> Result<BTreeMap<String, Node<'_>>> {
    let mut nodes = BTreeMap::new();
    let mut server = None;
    for (id, body) in blocks(data)? {
        match &id {
            b"NSRV" => server = Some(Rd::new(body).s0()?),
            b"NTAG" => {
                let fields = blocks(body)?;
                let name = Rd::new(find(&fields, b"NNME").ok_or("Missing node reference")?).s0()?;
                let node = Node {
                    server: server.take().ok_or("Missing node type")?,
                    data: find(&fields, b"NDTA").unwrap_or_default(),
                };
                if nodes.insert(name, node).is_some() {
                    return Err("Duplicate node reference".into());
                }
            }
            _ => {}
        }
    }
    Ok(nodes)
}

struct Wire {
    to: String,
    input: String,
    from: String,
    output: String,
}

fn wires(data: &[u8]) -> Result<Vec<Wire>> {
    let mut result = Vec::new();
    let mut to = None;
    let mut input = None;
    let mut from = None;
    for (id, body) in blocks(data)? {
        let text = || Rd::new(body).s0();
        match &id {
            b"INME" => to = Some(text()?),
            b"IINM" => input = Some(text()?),
            b"IINN" => from = Some(text()?),
            b"IONM" => result.push(Wire {
                to: to.take().ok_or("Missing destination node")?,
                input: input.take().ok_or("Missing input name")?,
                from: from.take().ok_or("Missing source node")?,
                output: text()?,
            }),
            _ => {}
        }
    }
    if to.is_some() || input.is_some() || from.is_some() {
        return Err("Incomplete LWO3 connection".into());
    }
    Ok(result)
}

fn still(data: &[u8]) -> Result<Still> {
    let get = |keys: &[&[u8; 4]]| {
        let bytes = nested(data, keys)?.ok_or("Missing LWO3 image field")?;
        Rd::new(bytes).s0()
    };
    let pic = Still {
        path: get(&[b"IIMG", b"CLIP", b"STIL", b"    "])?,
        uv: get(&[b"IUVI"])?,
    };
    if pic.path.is_empty() || pic.uv.is_empty() || pic.encode() != data {
        return Err("Expected a default UV still image".into());
    }
    Ok(pic)
}

fn attach(surface: &mut Surface, pic: Still, folder: Option<&Path>, name: &str) {
    use super::{BlendMode, Img, Src};
    let path = pic
        .path
        .strip_prefix(':')
        .map(|p| format!("/{p}"))
        .unwrap_or(pic.path);
    let file = if let Some(folder) = folder {
        let (found, exists) = super::picture(&path, folder);
        if !exists {
            surface.notes.push(format!("Missing LWO3 image '{path}'"));
        }
        if !exists && Path::new(&path).is_absolute() {
            Path::new(&path).to_owned()
        } else {
            found
        }
    } else {
        path.into()
    };
    let image = Img {
        file,
        colorspace: Some("srgb_texture".into()),
        channel: None,
        scale: 1.,
        invert: false,
        flip: [false; 3],
        negate: [false; 3],
        normal: None,
        repeat: [1., 1.],
        rotate: 0.,
        node: name.into(),
        uv_map: Some(pic.uv),
        offset: [0., 0.],
    };
    surface.images.push((
        crate::openpbr::Param::BaseColor,
        Src::Layers {
            under: None,
            layers: vec![(image, BlendMode::Normal, 1.)],
        },
    ));
}

fn translate(graph: &[u8], folder: Option<&Path>) -> Result<Surface> {
    let entries = blocks(graph)?;
    let nodes = nodes(find(&entries, b"NNDS").ok_or("No surface nodes")?)?;
    let links = wires(find(&entries, b"NCON").unwrap_or_default())?;
    // Reference names, not the user-facing labels or the order in NNDS,
    // distinguish a live material from older disconnected alternatives.
    let mut roots = links.iter().filter(|w| {
        w.input == "Material" && nodes.get(&w.to).is_some_and(|n| n.server == "Surface")
    });
    let root = roots.next().ok_or("No connected surface material")?;
    if roots.next().is_some() {
        return Err("Ambiguous surface material".into());
    }
    let material = nodes.get(&root.from).ok_or("Missing material node")?;
    let principled = match material.server.as_str() {
        "Standard" => false,
        "Principled BSDF" => true,
        other => return Err(format!("Unsupported material node '{other}'")),
    };
    let mut surface = Surface::default();
    let mut values = channels::read(material.data, principled, &mut surface.notes)?;
    // Layout 2025.0.5 saves NSTA 1 even on active surface editors.
    // Its renderer follows connected Scalars for both 0 and 1.
    for wire in links.iter().filter(|w| w.to == root.from) {
        let src = nodes.get(&wire.from);
        if let Some(node) = src
            && node.server == "Image"
            && wire.output == "Color"
            && wire.input == "Color"
            && let Ok(pic) = still(node.data)
        {
            attach(&mut surface, pic, folder, &wire.from);
        } else if let Some(node) = src
            && node.server == "Scalar"
            && wire.output == "Scalar"
            && let Some(v) = channels::scalar(node.data)?
            && values
                .get(&wire.input)
                .is_some_and(|v| matches!(v, crate::openpbr::Value::Float(_)))
        {
            values.insert(wire.input.clone(), crate::openpbr::Value::Float(v));
        } else {
            surface.notes.push(format!(
                "{}: connection from '{}' retained as source data only",
                wire.input, wire.from
            ));
        }
    }
    channels::apply(values, principled, &mut surface);
    Ok(surface)
}
