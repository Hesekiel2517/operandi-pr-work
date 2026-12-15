//! Edit only the active branch of a validated surface. Keep coordinates,
//! labels, disconnected alternatives and the original wire list intact.
use super::{Rd, blocks, find, nested, nodes, preserve::evaluate, wires};
use crate::interchange::lwo_write::image::equivalent;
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

pub(super) fn patch(
    graph: &[u8],
    scene: &Scene,
    name: &str,
    current: &Principled,
    maps: &[crate::interchange::lwo_write::image::Route],
) -> Result<(Vec<u8>, bool)> {
    let source = super::routing::rewire(graph, maps)?;
    let graph = source.as_slice();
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
    let expected = evaluate(&out, scene, name)?;
    if equivalent(&expected, current) {
        return Ok((out, false));
    }
    let mut detach = Vec::new();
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
        if let Some(driver) = active(label)
            && map[&driver.from].server == "Scalar"
            && links.iter().filter(|w| w.from == driver.from).count() == 1
        {
            let node = &map[&driver.from];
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
            map[&root.from].data,
            if principled { b"ATTR" } else { b"SATR" },
            label,
        ) {
            // A constant edit supersedes just this input. Keep a shared
            // Scalar or procedural branch for its other consumers.
            if active(label).is_some() {
                detach.push(label);
            }
            let pos = offset(&source, field);
            let (slots, _) = out[pos..pos + field.len()].as_chunks_mut::<8>();
            for (slot, v) in slots.iter_mut().zip(numbers) {
                slot.copy_from_slice(&v.to_be_bytes());
            }
        }
    }
    if !detach.is_empty() {
        let remaining = links
            .iter()
            .filter(|w| w.to != root.from || !detach.contains(&w.input.as_str()))
            .cloned()
            .collect::<Vec<_>>();
        out = super::routing::with_links(&out, &remaining)?;
    }
    let mut imported = evaluate(&out, scene, name)?;
    let alpha = direct_rgb(&mut imported, &target);
    if !equivalent(&imported, &target) {
        return Err(DIFFERENT.into());
    }
    Ok((out, alpha))
}

// A 2025 Image Color output also uses the picture's alpha. Moving an
// RGB-only data layer to Color has no exact equivalent for transparent
// pictures. Report that difference and still check the entire shader,
// including the exact image identity, coordinates and other connections.
fn direct_rgb(imported: &mut Principled, target: &Principled) -> bool {
    use crate::shader_eval::Mix;
    let Some((_, Expr::ImageColor(rgb))) =
        target.inputs.iter().find(|(k, _)| *k == Input::BaseColor)
    else {
        return false;
    };
    let Some((_, color)) = imported
        .inputs
        .iter_mut()
        .find(|(k, _)| *k == Input::BaseColor)
    else {
        return false;
    };
    if let Expr::Mix {
        mode: Mix::Blend,
        fac,
        a,
        b,
    } = color
        && matches!(fac.as_ref(), Expr::ImageAlpha(image) if image == rgb)
        && matches!(b.as_ref(), Expr::ImageColor(image) if image == rgb)
        && a.constant().is_some()
    {
        *color = Expr::ImageColor(rgb.clone());
        return true;
    }
    false
}
