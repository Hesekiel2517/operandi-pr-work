//! Static 2025 Standard and Principled node attributes. The graph remains
//! attached to the group even when only part of its shading translates.
use super::{Rd, blocks, find, nested};
use crate::Result;
use crate::materialx::import::Surface;
use crate::openpbr::{Param, Value};
use std::collections::BTreeMap;

type Channels = BTreeMap<String, Value>;

fn number(r: &mut Rd<'_>) -> Result<f64> {
    let bytes = r
        .bytes(8)?
        .try_into()
        .map_err(|_| "Missing surface value")?;
    let v = f64::from_be_bytes(bytes);
    if !v.is_finite() {
        return Err("Non-finite LWO3 channel".into());
    }
    Ok(v)
}

pub(super) fn parameter(data: &[u8]) -> Result<Option<Value>> {
    let fields = blocks(data)?;
    let Some(kind) = find(&fields, b"    ") else {
        return Ok(None);
    };
    let kind = Rd::new(kind).s0()?;
    if !matches!(kind.as_str(), "vparam" | "vparam3") {
        return Ok(None);
    }
    let Some(bytes) = nested(data, &[b"VALU", b"    "])? else {
        return Ok(None);
    };
    let mut r = Rd::new(bytes);
    match (kind.as_str(), r.u32()?) {
        ("vparam", 1) => Ok(Some(Value::Float(number(&mut r)?))),
        ("vparam3", 3) => Ok(Some(Value::Color([
            number(&mut r)?,
            number(&mut r)?,
            number(&mut r)?,
        ]))),
        _ => Ok(None),
    }
}

pub(super) fn read(data: &[u8], principled: bool, notes: &mut Vec<String>) -> Result<Channels> {
    let table = if principled { b"ATTR" } else { b"SATR" };
    let attrs =
        nested(data, &[table, b"META", b"ADAT"])?.ok_or("Missing LWO3 material attributes")?;
    let mut channels = Channels::new();
    for (id, entry) in blocks(attrs)? {
        if &id != b"ENTR" {
            continue;
        }
        let fields = blocks(entry)?;
        let Some(name) = find(&fields, b"NAME") else {
            continue;
        };
        let name = Rd::new(name).s0()?;
        let Some(value) = find(&fields, b"VALU") else {
            continue;
        };
        match parameter(value) {
            Ok(Some(v)) => {
                channels.insert(name, v);
            }
            Ok(None) => {}
            Err(e) => notes.push(format!("{name}: {e}")),
        }
    }
    if channels.is_empty() {
        return Err("No readable LWO3 material values".into());
    }
    Ok(channels)
}

pub(super) fn scalar(data: &[u8]) -> Result<Option<f64>> {
    let Some(bytes) = nested(data, &[b"SCLR", b"VPRM", b"VPVL", b"    "])? else {
        return Ok(None);
    };
    let mut r = Rd::new(bytes);
    let v = r.f32()?;
    // A nonzero envelope index means this is not a constant.
    Ok((v.is_finite() && r.vx()? == 0).then_some(v))
}

pub(super) fn apply(channels: Channels, principled: bool, surface: &mut Surface) {
    use Param::*;
    let values = &mut surface.values;
    for (name, p) in [
        ("Color", BaseColor),
        ("Diffuse", BaseWeight),
        ("Roughness", SpecularRoughness),
        ("Specular", SpecularWeight),
        ("Metallic", BaseMetalness),
        ("Reflection", BaseMetalness),
        ("Transparency", TransmissionWeight),
        ("Refraction Index", SpecularIor),
        ("Transmittance", TransmissionColor),
        ("Transmittance Distance", TransmissionDepth),
        ("Clearcoat", CoatWeight),
        ("Anisotropic", SpecularRoughnessAnisotropy),
        ("Sheen", FuzzWeight),
        ("Subsurface", SubsurfaceWeight),
        ("Subsurface Scattering", SubsurfaceColor),
        ("Distance", SubsurfaceRadius),
        ("Asymmetry", SubsurfaceScatterAnisotropy),
        ("Luminous", EmissionLuminance),
        ("Luminosity", EmissionLuminance),
        ("Luminous Color", EmissionColor),
    ] {
        if let Some(&v) = channels.get(name) {
            values.set(p, v);
        }
    }
    for (name, p) in [
        ("Glossiness", SpecularRoughness),
        ("Clearcoat Gloss", CoatRoughness),
    ] {
        if let Some(Value::Float(gloss)) = channels.get(name) {
            values.set(p, Value::Float(1. - gloss.clamp(0., 1.)));
        }
    }
    if !principled {
        values.set(EmissionColor, values.get(BaseColor));
    }
    surface.notes.push("LWO3 shading approximated from supported inputs. Original nodes and plug-in settings kept on the material group".into());
}
