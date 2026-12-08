//! Material names per cable element (Cable Geometry).
//!
//! Ported from qkCableKit `libs/qkcable/geo/materials.py` (MIT, Copyright
//! (c) 2026 Leonard Billeke; notice in `docs/licenses/qkcablekit/LICENSE`).
//!
//! What the user gave a curve always wins; generated elements get
//! predictable names, so each can get its own material:
//! - a tube keeps its own curve's material and part;
//! - a wire with the same material as its jacket gets
//!   `<jacket material> Core <k>` (k = its number in that jacket);
//! - bundle cables: a connected lead with its own material colours its
//!   whole cable; otherwise the next name from Cable Materials, else
//!   `<guide material> Cable <k>`;
//! - bare conductors and strands: Conductor Material (empty: `Copper`);
//! - ties: Tie Material if set, else the template's own.
use crate::cable_build::ELEM_CONDUCTOR;
use std::collections::BTreeMap;

pub const DEFAULT_MATERIAL: &str = "Default";
pub const CONDUCTOR: &str = "Copper";

/// The tags a generated polygon takes from its path.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PathTags {
    pub material: String,
    pub part: Option<String>,
}

/// `"Red, Black,,Blue "` → `["Red", "Black", "Blue"]`.
pub fn names(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
        .collect()
}

fn mat(t: &PathTags) -> &str {
    if t.material.is_empty() {
        DEFAULT_MATERIAL
    } else {
        &t.material
    }
}

/// What [`assign`] needs besides the tags.
#[derive(Default)]
pub struct Assign<'a> {
    /// Wire path → (jacket path, k).
    pub cores: Option<&'a BTreeMap<usize, (usize, usize)>>,
    /// Bundle cable path → (slot k, material of the connected lead at the
    /// start and the end).
    pub cables: BTreeMap<usize, (usize, [Option<String>; 2])>,
    pub cable_names: Vec<String>,
    pub conductor: String,
    pub tie_index: Option<usize>,
    pub tie_material: String,
}

/// New (tags per path, path per polygon); the inputs stay as they are.
/// `poly_elem` may be shorter than `poly_path` (stamped ties count as
/// bodies).
pub fn assign(
    path_tags: &[PathTags],
    poly_path: &[usize],
    poly_elem: &[u8],
    a: &Assign,
) -> (Vec<PathTags>, Vec<usize>) {
    let mut tags = path_tags.to_vec();
    let mut out_path = poly_path.to_vec();
    if let Some(cores) = a.cores {
        for (&p, &(j, k)) in cores {
            if p < tags.len() && j < tags.len() {
                let jm = mat(&path_tags[j]).to_owned();
                if mat(&path_tags[p]) == jm {
                    tags[p].material = format!("{jm} Core {k}");
                }
            }
        }
    }
    for (&p, (k, leads)) in &a.cables {
        if p >= tags.len() {
            continue;
        }
        let guide = mat(&path_tags[p]).to_owned();
        let own = leads
            .iter()
            .flatten()
            .find(|m| !m.is_empty() && **m != guide);
        tags[p].material = if let Some(own) = own {
            own.clone()
        } else if !a.cable_names.is_empty() {
            a.cable_names[((*k).max(1) - 1) % a.cable_names.len()].clone()
        } else {
            format!("{guide} Cable {k}")
        };
    }
    if let Some(t) = a.tie_index
        && t < tags.len()
        && !a.tie_material.trim().is_empty()
    {
        tags[t].material = a.tie_material.trim().to_owned();
    }
    let cond = if a.conductor.trim().is_empty() {
        CONDUCTOR.to_owned()
    } else {
        a.conductor.trim().to_owned()
    };
    let mut copies: BTreeMap<usize, usize> = BTreeMap::new();
    for (i, &elem) in poly_elem.iter().enumerate() {
        if elem != ELEM_CONDUCTOR || i >= out_path.len() {
            continue;
        }
        let p = out_path[i];
        let q = *copies.entry(p).or_insert_with(|| {
            let mut base = tags.get(p).cloned().unwrap_or_default();
            base.material = cond.clone();
            tags.push(base);
            tags.len() - 1
        });
        out_path[i] = q;
    }
    (tags, out_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(m: &str) -> PathTags {
        PathTags {
            material: m.into(),
            part: None,
        }
    }

    #[test]
    fn wires_like_their_jacket_get_core_names() {
        let cores = BTreeMap::from([(1, (0, 1)), (2, (0, 2))]);
        let (tags, _) = assign(
            &[t("Black"), t("Black"), t("Red")],
            &[],
            &[],
            &Assign {
                cores: Some(&cores),
                ..Default::default()
            },
        );
        assert_eq!(tags[1].material, "Black Core 1");
        assert_eq!(tags[2].material, "Red");
    }

    #[test]
    fn conductors_get_copper_on_a_copy() {
        let (tags, path) = assign(
            &[t("Blue")],
            &[0, 0],
            &[0, ELEM_CONDUCTOR],
            &Assign::default(),
        );
        assert_eq!(path, vec![0, 1]);
        assert_eq!(tags[1].material, "Copper");
        assert_eq!(tags[0].material, "Blue");
    }
}
