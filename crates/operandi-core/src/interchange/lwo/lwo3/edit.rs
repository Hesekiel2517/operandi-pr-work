//! Edit only the active branch of a validated surface. Keep coordinates,
//! labels, disconnected alternatives and the original wire list intact.
use super::{Rd, Still, blocks, find, nested, nodes, preserve::evaluate, wires};
use crate::{
    Result, Scene,
    shader_eval::{Expr, Input, Principled},
};

const DIFFERENT: &str = "Shading differs from the imported material";

fn offset(graph: &[u8], field: &[u8]) -> usize {
    // The parser returns slices borrowed from graph, even for nested FORMs.
    field.as_ptr() as usize - graph.as_ptr() as usize
}

fn attribute<'a>(data: &'a [u8], table: &[u8; 4], label: &str) -> Result<&'a [u8]> {
    for (_, entry) in blocks(nested(data, &[table, b"META", b"ADAT"])?.ok_or(DIFFERENT)?)? {
        if Rd::new(find(&blocks(entry)?, b"NAME").ok_or(DIFFERENT)?).s0()? == label {
            return nested(entry, &[b"VALU", b"VALU", b"    "])?
                .and_then(|v| v.get(4..))
                .ok_or_else(|| DIFFERENT.into());
        }
    }
    Err(DIFFERENT.into())
}

fn replace_image(
    graph: &[u8],
    out: &mut Vec<u8>,
    list: &[u8],
    data: &[u8],
    pic: &Still,
) -> Result<()> {
    if super::still(data)? == *pic {
        return Ok(());
    }
    let bytes = pic.encode();
    let start = offset(graph, data);
    // Only the NDTA, its owning NTAG and NNDS need new lengths. The
    // surrounding NODS is framed by the exporter after this function.
    let tag = blocks(list)?
        .into_iter()
        .find(|(id, t)| id == b"NTAG" && t.as_ptr_range().contains(&data.as_ptr()))
        .ok_or(DIFFERENT)?
        .1;
    for body in [data, tag, list] {
        let size =
            u32::try_from(body.len() - data.len() + bytes.len() + 4).map_err(|_| DIFFERENT)?;
        let pos = offset(graph, body) - 8;
        out[pos..pos + 4].copy_from_slice(&size.to_be_bytes());
    }
    out.splice(start..start + data.len(), bytes);
    Ok(())
}

pub(super) fn patch(
    graph: &[u8],
    scene: &Scene,
    name: &str,
    current: &Principled,
    pic: Option<&Still>,
) -> Result<Vec<u8>> {
    let list = nested(graph, &[b"NNDS"])?.ok_or(DIFFERENT)?;
    let map = nodes(list)?;
    let links = wires(nested(graph, &[b"NCON"])?.ok_or(DIFFERENT)?)?;
    let root = links
        .iter()
        .find(|w| map[&w.to].server == "Surface")
        .ok_or(DIFFERENT)?;
    let material = &map[&root.from];
    let active = |label: &str| links.iter().find(|w| w.to == root.from && w.input == label);
    let mut out = graph.to_vec();
    let images: Vec<_> = map.iter().filter(|(_, n)| n.server == "Image").collect();
    match (images.as_slice(), pic) {
        ([], None) => {}
        ([(id, node)], Some(pic)) if active("Color").is_some_and(|w| &w.from == *id) => {
            replace_image(graph, &mut out, list, node.data, pic)?;
        }
        _ => return Err("Image connection changed or ambiguous".into()),
    }
    let expected = evaluate(&out, scene, name)?;
    if &expected == current {
        return Ok(out);
    }
    // Image replacement can shift later records. Resolve offsets on the
    // updated bytes before changing fixed-width numeric fields.
    let source = out.clone();
    let updated = nodes(nested(&source, &[b"NNDS"])?.ok_or(DIFFERENT)?)?;
    let principled = material.server == "Principled BSDF";
    let mut target = current.clone();
    for (key, label) in [
        (Input::BaseColor, "Color"),
        (
            Input::Roughness,
            if principled {
                "Roughness"
            } else {
                "Glossiness"
            },
        ),
        (
            Input::Metallic,
            if principled { "Metallic" } else { "Reflection" },
        ),
        (Input::SpecularIorLevel, "Specular"),
        (Input::Ior, "Refraction Index"),
        (Input::TransmissionWeight, "Transparency"),
        (
            Input::EmissionStrength,
            if principled { "Luminous" } else { "Luminosity" },
        ),
        (Input::EmissionColor, "Luminous Color"),
    ] {
        let Some((_, value)) = target.inputs.iter_mut().find(|(k, _)| *k == key) else {
            continue;
        };
        if expected.inputs.iter().any(|(k, v)| *k == key && v == value) {
            continue;
        }
        let Some(mut numbers) = value.constant() else {
            continue;
        };
        if !numbers.iter().all(|v| v.is_finite()) {
            return Err(DIFFERENT.into());
        }
        let gloss = label == "Glossiness";
        if gloss {
            numbers[0] = 1. - numbers[0];
        }
        if let Some(driver) = active(label) {
            let node = &updated[&driver.from];
            if node.server != "Scalar"
                || links.iter().filter(|w| w.from == driver.from).count() != 1
            {
                return Err("Cannot change a shared or non-scalar driver".into());
            }
            let field =
                nested(node.data, &[b"SCLR", b"VPRM", b"VPVL", b"    "])?.ok_or(DIFFERENT)?;
            let pos = offset(&source, field);
            let number = numbers[0] as f32;
            if !number.is_finite() {
                return Err(DIFFERENT.into());
            }
            out[pos..pos + 4].copy_from_slice(&number.to_be_bytes());
            // Scalar nodes store f32, unlike the material's f64 inputs.
            *value = Expr::Const(
                [if gloss {
                    1. - number as f64
                } else {
                    number as f64
                }; 3],
            );
        } else if let Ok(field) = attribute(
            updated[&root.from].data,
            if principled { b"ATTR" } else { b"SATR" },
            label,
        ) {
            let pos = offset(&source, field);
            let (slots, _) = out[pos..pos + field.len()].as_chunks_mut::<8>();
            for (slot, v) in slots.iter_mut().zip(numbers) {
                slot.copy_from_slice(&v.to_be_bytes());
            }
        }
    }
    if evaluate(&out, scene, name)? != target {
        return Err(DIFFERENT.into());
    }
    Ok(out)
}
