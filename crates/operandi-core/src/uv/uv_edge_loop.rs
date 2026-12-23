//! UV edge double-click (#2129): walk the clicked UV copy's topology.
use crate::selections::selection::LoopIncidence;
use crate::topology::edge_key;
use crate::uv_pipe::UvProxy;
use crate::{Editor, Mode, Result, Scene};
use std::collections::BTreeSet;

type Edge = (u32, u32);
type EdgeHit = (Edge, u32);

fn uv_loop(scene: &Scene, map: &str, edge: Edge, face: u32) -> Result<Vec<EdgeHit>> {
    // The UV proxy splits points at seams and omits hidden and unmapped
    // polygons. The ordinary loop walk therefore stops at UV boundaries.
    let proxy = UvProxy::build(scene, map, false)?;
    let corners = proxy
        .corners()
        .get(face as usize)
        .ok_or("Invalid UV face")?;
    let seed = (0..corners.len())
        .map(|i| edge_key(corners[i], corners[(i + 1) % corners.len()]))
        .find(|&(a, b)| edge_key(proxy.points[a as usize], proxy.points[b as usize]) == edge)
        .ok_or("Invalid UV edge")?;
    let mesh = proxy.mesh();
    let edges = mesh.edges();
    let index = edges.binary_search(&seed).map_err(|_| "Invalid UV edge")?;
    let incidence = LoopIncidence::new(mesh, &edges);
    let Some(walked) = incidence.walk_edge(&edges, index) else {
        return Ok(Vec::new());
    };
    let faces = mesh.edge_faces();
    Ok(walked
        .into_iter()
        .filter(|&i| i != index)
        .map(|i| {
            let (a, b) = edges[i];
            let edge = edge_key(proxy.points[a as usize], proxy.points[b as usize]);
            (edge, proxy.faces[faces[&(a, b)][0]])
        })
        .collect())
}

impl Editor {
    /// Extend the preceding click's selection by its UV loop. Keep the
    /// source faces of new edges so UV tools still use the selected side.
    pub(crate) fn select_uv_edge_loop(&mut self, map: String, edge: Edge, face: u32) -> Result<()> {
        self.require_idle()?;
        let edge = edge_key(edge.0, edge.1);
        let sel = &self.scene.selection;
        if sel.mode != Mode::Edge || !sel.edges.contains(&edge) {
            return Err("Select a UV edge first".into());
        }
        let mut selected: BTreeSet<_> = sel.edges.iter().copied().collect();
        let hits: Vec<_> = uv_loop(&self.scene, &map, edge, face)?
            .into_iter()
            .filter(|&(edge, _)| selected.insert(edge))
            .collect();
        if hits.is_empty() {
            return Ok(());
        }
        let previous = sel.uv_edge_picks(&map).cloned();
        let before = self.scene.clone();
        self.scene
            .selection
            .edges
            .extend(hits.iter().map(|&(edge, _)| edge));
        self.remember_uv_edge_picks(map, previous, false, hits)?;
        self.record_selection("Select Loop".into(), before);
        Ok(())
    }
}
