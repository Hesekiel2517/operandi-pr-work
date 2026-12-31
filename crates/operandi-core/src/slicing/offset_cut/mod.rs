//! Offset Cut (GitHub #928): a strip of even polygons along a seam, such as
//! the edges a Boolean leaves, so that seam can be bevelled cleanly. Our own
//! design; docs/notes has the measurements behind it.
//!
//! The strip is cut into the surface: its outer edge is a line that runs
//! beside the seam at the strip's width ([`rungs`]), the polygons it crosses
//! are cut along it, what lies between it and the seam goes, and clean
//! four-sided polygons take that place ([`cut`]). Everything a polygon or
//! point carries comes from the place on the old surface it now covers
//! ([`carry`]). Only polygons near the seam change.
mod carry;
mod cut;
mod rungs;
mod seam;
mod surface;

use crate::topology::edge_key;
use crate::{Mesh, Result};
use cut::Trouble;
pub use seam::OffsetCutSides;
use seam::{Seam, SeamOptions};
use std::collections::HashSet;
use surface::Surface;

pub(crate) const NAME: &str = "Offset Cut";
/// The narrowest strip, in metres.
pub const MIN_WIDTH: f64 = 1e-6;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct OffsetCutSettings {
    /// How far the strip reaches from the seam on each side, along the
    /// surface.
    pub width: f64,
    pub sides: OffsetCutSides,
    /// One Side only: the strip goes on the other side.
    pub flip: bool,
    /// Space the seam's points evenly where it curves. Both Sides only.
    pub even_points: bool,
}

impl Default for OffsetCutSettings {
    fn default() -> Self {
        Self {
            width: 0.,
            sides: OffsetCutSides::Both,
            flip: false,
            even_points: true,
        }
    }
}

/// A mesh with a strip cut along its seam.
pub struct OffsetCut {
    pub mesh: Mesh,
    /// The seam's edges, ready to bevel.
    pub seam: Vec<(u32, u32)>,
    /// The strip's polygons.
    pub strip: Vec<u32>,
}

const TOO_WIDE: &str = "The strip is too wide for this seam: parts of it would run into each other. Use a smaller Width";

/// Cut a strip along `edges`. A width of 0 changes nothing.
pub fn offset_cut(
    mesh: &Mesh,
    edges: &[(u32, u32)],
    settings: &OffsetCutSettings,
) -> Result<OffsetCut> {
    let edges = seam_edges(mesh, edges)?;
    let width = settings.width;
    if !width.is_finite() || width < 0. {
        return Err("Width must be zero or more".into());
    }
    if width < MIN_WIDTH {
        return Ok(OffsetCut {
            mesh: mesh.clone(),
            seam: edges,
            strip: Vec::new(),
        });
    }
    let surface = Surface::new(mesh, edges.iter().copied().collect());
    let options = SeamOptions {
        width,
        sides: settings.sides,
        flip: settings.flip,
        even: settings.even_points,
    };
    let seam = Seam::new(&surface, &edges, &options)?;
    // Moving the ends of old edges onto the strip's corners gives the
    // cleanest polygons; where it doesn't work out, the strip gets corners
    // where they are.
    let attempt = |join| {
        let mut loops = Vec::with_capacity(seam.loops.len());
        for way in &seam.loops {
            let rungs = rungs::rungs(&surface, &seam, way, width)?;
            loops.push((rungs?, way.closed));
        }
        let cut = cut::cut(&surface, &seam, &loops, width, join)?;
        carry::build(&surface, &seam, cut).map_err(Trouble::Other)
    };
    attempt(true)
        .or_else(|_| attempt(false))
        .map_err(|trouble| match trouble {
            Trouble::TooClose => TOO_WIDE.into(),
            Trouble::Other(why) => format!("{why}. Try a smaller Width"),
        })
}

/// The seam Offset Cut works on: the edges `selected`, or with none the
/// mesh's Boolean seam.
pub fn seam_of(mesh: &Mesh, selected: &[(u32, u32)]) -> Result<Vec<(u32, u32)>> {
    if !selected.is_empty() {
        return Ok(selected.to_vec());
    }
    crate::slicing::boolean_seam::boolean_seam(mesh)
        .map(|seam| seam.iter().copied().collect())
        .ok_or_else(|| "Select the seam's edges for Offset Cut, or run a Boolean first".into())
}

/// Whether a strip can go along `edges` at all, before it has a width.
pub fn check(mesh: &Mesh, edges: &[(u32, u32)]) -> Result<()> {
    let edges = seam_edges(mesh, edges)?;
    seam::half_edges(&Surface::new(mesh, HashSet::new()), &edges).map(drop)
}

/// The seam's edges, low point first, each once and all in the mesh.
fn seam_edges(mesh: &Mesh, edges: &[(u32, u32)]) -> Result<Vec<(u32, u32)>> {
    let mut seen = HashSet::new();
    let mut out: Vec<(u32, u32)> = (edges.iter())
        .map(|&(a, b)| edge_key(a, b))
        .filter(|&e| seen.insert(e))
        .collect();
    if out.is_empty() {
        return Err("Select the seam's edges for Offset Cut".into());
    }
    let points = mesh.vertices.len() as u32;
    if out.iter().any(|&(_, b)| b >= points) {
        return Err("Offset Cut: missing edge".into());
    }
    out.sort_unstable();
    Ok(out)
}
