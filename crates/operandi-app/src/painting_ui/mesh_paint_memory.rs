//! What Mesh Paint remembers between uses: its settings (#46), and what each
//! of its three variants copies (MPS-31, MPS-32).
//!
//! The settings and each variant's Geometry Source stay for the session. The
//! picked item and group belong to their scene, because item ids repeat
//! between scenes (MPS-35, our own rule): they're parked with it when
//! another scene is edited, and wait for a saved scene to be opened again
//! (MPS-34).
use crate::Operandi;
use crate::create_utility::Utility;
use operandi_core::Scene;
use operandi_core::mesh_paint::{GeometrySource, MeshPaintSettings};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Geometry, instances and Instancer.
const VARIANTS: usize = 3;

/// The item and the group one variant copies.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Pick {
    pub item: Option<u64>,
    pub group: Option<u64>,
}

/// Each variant's pick in one scene.
pub(crate) type ScenePicks = [Pick; VARIANTS];

#[derive(Clone, Debug)]
pub(crate) struct Memory {
    /// The last settings used, whichever the variant.
    pub settings: Option<MeshPaintSettings>,
    /// Each variant's own Geometry Source.
    sources: [GeometrySource; VARIANTS],
    /// The picks in the scene being edited.
    pub picks: ScenePicks,
    /// The picks of saved scenes closed this session.
    closed: BTreeMap<PathBuf, ScenePicks>,
}

impl Default for Memory {
    fn default() -> Self {
        // Where each variant starts (MPS-02).
        use GeometrySource::{AllLayers, RandomLayer};
        Self {
            settings: None,
            sources: [RandomLayer, RandomLayer, AllLayers],
            picks: Default::default(),
            closed: Default::default(),
        }
    }
}

/// Which of the three `s` is: the Instancer switch wins, as in a stroke.
fn variant(s: &MeshPaintSettings) -> usize {
    match (s.replicas, s.instances) {
        (true, _) => 2,
        (_, true) => 1,
        _ => 0,
    }
}

impl Memory {
    fn remember(&mut self, s: &MeshPaintSettings) {
        let v = variant(s);
        self.sources[v] = s.source;
        self.picks[v] = Pick {
            item: s.source_mesh,
            group: s.source_group,
        };
    }

    /// `s` with what its variant copied last, in this scene.
    fn recall(&self, s: MeshPaintSettings) -> MeshPaintSettings {
        let v = variant(&s);
        MeshPaintSettings {
            source: self.sources[v],
            source_mesh: self.picks[v].item,
            source_group: self.picks[v].group,
            ..s
        }
    }
}

/// `picks` without what `saved` doesn't hold: once the scene is closed, the
/// id of an item that was never saved is free for another.
fn in_saved_scene(picks: ScenePicks, saved: &Scene) -> ScenePicks {
    picks.map(|pick| Pick {
        item: pick.item.filter(|&id| saved.item(id).is_some()),
        group: (pick.group).filter(|&id| saved.groups.iter().any(|g| g.id == id)),
    })
}

impl Operandi {
    /// Mesh Paint's settings for a start: the last ones used (or the
    /// defaults) with the variant's instance switches and its own source.
    pub(crate) fn mesh_paint_start(&self, instances: bool, replicas: bool) -> Utility {
        let memory = &self.mesh_paint_memory;
        Utility::MeshPaint(memory.recall(MeshPaintSettings {
            instances,
            replicas,
            ..memory.settings.unwrap_or_default()
        }))
    }

    /// Tool Properties changed the settings to `s`. Create Instances and
    /// Create Instancer change the variant, which brings its own source.
    pub(crate) fn mesh_paint_publish(&mut self, s: MeshPaintSettings) {
        let same = match &self.utility {
            Some(Utility::MeshPaint(old)) => variant(old) == variant(&s),
            _ => true,
        };
        let memory = &mut self.mesh_paint_memory;
        let s = if same {
            memory.remember(&s);
            s
        } else {
            memory.recall(s)
        };
        memory.settings = Some(s);
        self.utility = Some(Utility::MeshPaint(s));
    }

    /// Another scene became the edited one: the live tool shows its picks.
    pub(crate) fn mesh_paint_show_picks(&mut self) {
        if let Some(Utility::MeshPaint(s)) = &mut self.utility {
            *s = self.mesh_paint_memory.recall(*s);
        }
    }

    /// The scene being edited is about to close.
    pub(crate) fn mesh_paint_scene_closing(&mut self) {
        let picks = std::mem::take(&mut self.mesh_paint_memory.picks);
        if let Some(path) = &self.path {
            let kept = in_saved_scene(picks, &self.saved);
            self.mesh_paint_memory.closed.insert(path.clone(), kept);
        }
        self.mesh_paint_show_picks();
    }

    /// A file became the scene being edited (`None`: a new one).
    pub(crate) fn mesh_paint_scene_opened(&mut self, path: Option<PathBuf>) {
        let memory = &mut self.mesh_paint_memory;
        memory.picks = path
            .and_then(|path| memory.closed.remove(&path))
            .unwrap_or_default();
        self.mesh_paint_show_picks();
    }
}
