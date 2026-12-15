//! Layout 2025 stores the still twice. IIMG owns an unnumbered clip,
//! independent of the object's numbered image list.
use super::{Flat, Input, Principled, Scene, Tiling, W, flat};

#[derive(Clone, Debug, PartialEq)]
pub(in crate::interchange) struct Still {
    pub path: String,
    pub uv: String,
}

pub(super) fn base_color(scene: &Scene, item: u64, p: &Principled) -> Option<Still> {
    let (_, expr) = p.inputs.iter().find(|(k, _)| *k == Input::BaseColor)?;
    let Flat::Picture(r) = flat(expr)? else {
        return None;
    };
    if r.repeat != [1.; 2]
        || r.rotation != 0.
        || r.wrap != Tiling::Repeat
        || r.alpha
        || r.component.is_some()
        || r.scale != [1.; 3]
        || r.bias != [0.; 3]
    {
        return None;
    }
    // A default UV lookup is unambiguous with a single named map.
    let uv =
        r.uv.or_else(|| {
            let maps = &scene.item(item)?.mesh.uv_maps;
            if maps.len() != 1 {
                return None;
            }
            maps.keys().next().cloned()
        })
        .filter(|s| !s.is_empty())?;
    let image = scene.images.iter().find(|i| i.id == r.image)?;
    let path = image.path.replace('\\', "/");
    if path.is_empty() || path.contains('\0') || uv.contains('\0') {
        return None;
    }
    // Layout on macOS spells the root volume with a colon.
    let path = path
        .strip_prefix('/')
        .map_or_else(|| path.clone(), |rest| format!(":{rest}"));
    Some(Still { path, uv })
}

pub(super) fn clip(path: &str, index: Option<u32>) -> W {
    let mut clip = W::default();
    if let Some(n) = index {
        clip.integer(b"    ", n);
    }
    let mut still = W::default();
    still.string(b"    ", path);
    clip.form(b"STIL", still);
    // Default still flags observed in 2025.0.5.
    const STILL_FLAGS: u32 = 0x80;
    clip.integer(b"FLAG", STILL_FLAGS);
    clip
}

fn constant(data: &mut W, key: &[u8; 4], values: &[f64]) {
    let mut numbers = W::default();
    for &value in values {
        numbers.f32(value);
    }
    numbers.u16(0); // No envelope.
    let mut value = W::default();
    value.chunk(b"    ", numbers);
    let mut header = W::default();
    header.u32(3).u32(0); // VPRM version and flags.
    let mut param = W::default();
    param.chunk(b"    ", header);
    param.form(b"VPVL", value);
    let mut field = W::default();
    field.form(b"VPRM", param);
    data.form(key, field);
}

impl Still {
    // Also the allowlist for archived Image data. Unknown fields, animation,
    // other projections and plug-in clips cannot pass a byte comparison.
    pub(in crate::interchange) fn encode(&self) -> Vec<u8> {
        let mut data = W::default();
        constant(&mut data, b"IBGC", &[0.; 3]);
        constant(&mut data, b"IOPC", &[1.]);
        data.integer(b"IPIX", 1);
        data.integer(b"IMIP", 1);
        let mut strength = W::default();
        strength.integer(b"    ", 1f32.to_bits());
        data.form(b"IMST", strength);
        for key in [b"IMOD", b"IINV", b"INCR"] {
            data.integer(key, 0);
        }
        let mut image = W::default();
        image.form(b"CLIP", clip(&self.path, None));
        data.form(b"IIMG", image);
        constant(&mut data, b"IBMP", &[1.]);
        const UV_MAP: u32 = 5;
        data.integer(b"IMAP", UV_MAP);
        data.integer(b"IAXS", 2);
        for key in [b"IUTD", b"IVTD"] {
            constant(&mut data, key, &[1.]);
        }
        constant(&mut data, b"ISCL", &[1.; 3]);
        for key in [b"IPOS", b"IROT", b"IFAL"] {
            constant(&mut data, key, &[0.; 3]);
        }
        data.integer(b"IFOT", 0);
        data.integer(b"IWRL", 0);
        data.string(b"IREF", "");
        data.string(b"IUVI", &self.uv);
        data.integer(b"IUTI", 0);
        data.integer(b"ITIM", 0);
        data.integer(b"IUTL", 1);
        data.integer(b"IVTL", 1);
        data.0
    }
}
