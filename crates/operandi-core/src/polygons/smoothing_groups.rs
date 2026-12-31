//! Smoothing group labels (missing-tools-2026-12-30 SMOOTHING-GROUPS.md,
//! SMG-01..51): giving polygons a label, adding and taking single letters,
//! and selecting polygons by label.
//!
//! A label is a set of single characters, kept sorted and without repeats
//! ("BA" is "AB"); no label is stored as none, never as an empty one.
//! Labels live in `MeshAttributes::smoothing_labels`, which is empty when no
//! polygon of the mesh has one. How they shade is `shading.rs`.
use crate::{Editor, Mesh, Mode, Result, Scene};
use std::collections::BTreeSet;

/// The manager's letters in its order: a-z, A-Z, 0-9 (SMG-20).
pub const LETTERS: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

/// SMG-12 (ours): the refusal for a Vertex or Edge selection.
pub const NEEDS_POLYGONS: &str = "Smoothing groups go on polygons. Switch to Polygons mode.";

/// One change of the target polygons' labels, one undo step.
#[derive(Clone, Debug, PartialEq)]
pub enum SmoothingLabelEdit {
    /// SMG-10: the text replaces the label; an empty one removes it.
    Replace(String),
    /// SMG-21: these characters join the label.
    Add(String),
    /// SMG-21: these characters leave it; a label with none left is gone.
    Remove(String),
}

/// What a `select.smgp` does with the polygons it finds (SMG-33, SMG-34).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GroupSelectMode {
    #[default]
    Set,
    Add,
    Remove,
    /// Grow over neighbours that share a character; needs no label.
    Expand,
}

/// Select polygons by smoothing group (SMG-30..34).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GroupSelect {
    /// The label to look for; empty finds the polygons without one.
    pub label: String,
    /// Exact Match Only: the same label, not just a shared character.
    pub exact: bool,
    pub mode: GroupSelectMode,
}

/// Whether the target polygons carry a letter (SMG-21).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LetterState {
    Off,
    Mixed,
    On,
}

/// Which of `LETTERS` the target polygons carry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LetterStates {
    /// Bit per letter, in `LETTERS` order: every target has it.
    all: u64,
    /// At least one target has it.
    any: u64,
}
impl LetterStates {
    pub fn of(self, letter: char) -> LetterState {
        let bit = LETTERS.find(letter).map_or(0, |i| 1u64 << i);
        match (self.all & bit != 0, self.any & bit != 0) {
            (true, _) => LetterState::On,
            (false, true) => LetterState::Mixed,
            _ => LetterState::Off,
        }
    }
}

/// `text` as a stored label: sorted, each character once (SMG-01), `None`
/// when nothing is left (SMG-02).
pub fn label_of(text: &str) -> Option<String> {
    let set: BTreeSet<char> = text.chars().collect();
    (!set.is_empty()).then(|| set.into_iter().collect())
}

/// `text` as somebody typed it: spaces go, since nobody can see them in a
/// label (SMG-03, ours). A file's own labels keep theirs.
pub fn typed(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

fn stored(mesh: &Mesh, face: usize) -> Option<&str> {
    mesh.attributes
        .smoothing_labels
        .get(face)
        .and_then(Option::as_deref)
        .filter(|l| !l.is_empty())
}

fn share(a: &str, b: &str) -> bool {
    a.chars().any(|c| b.contains(c))
}

/// The polygons of `mesh` that `label` picks (SMG-30..32), in index order.
pub fn faces_in_group(mesh: &Mesh, label: &str, exact: bool) -> Vec<u32> {
    let wanted = label_of(label);
    (0..mesh.faces.len())
        .filter(|&f| match (&wanted, stored(mesh, f)) {
            (None, None) => !mesh.is_polyline(f),
            (Some(w), Some(l)) if exact => label_of(l).as_ref() == Some(w),
            (Some(w), Some(l)) => share(w, l),
            _ => false,
        })
        .map(|f| f as u32)
        .collect()
}

/// `faces` grown over neighbouring polygons (sharing a point) that share a
/// character, step by step (SMG-34). The start polygons stay first.
pub fn expand_by_group(mesh: &Mesh, faces: &[u32]) -> Vec<u32> {
    let mut out = faces.to_vec();
    if faces.is_empty() || mesh.attributes.smoothing_labels.is_empty() {
        return out;
    }
    let around = mesh.point_faces();
    let mut have: BTreeSet<u32> = faces.iter().copied().collect();
    let mut at = 0;
    while at < out.len() {
        let f = out[at] as usize;
        at += 1;
        let (Some(label), Some(face)) = (stored(mesh, f), mesh.faces.get(f)) else {
            continue;
        };
        for &point in &face.vertices {
            for &g in around.of(point) {
                if stored(mesh, g as usize).is_some_and(|l| share(label, l)) && have.insert(g) {
                    out.push(g);
                }
            }
        }
    }
    out
}

/// `mesh` with `edit` made on `faces`, or `None` when it changes nothing.
fn relabelled(mesh: &Mesh, faces: &[u32], edit: &SmoothingLabelEdit) -> Option<Mesh> {
    let next = |old: Option<&str>| match edit {
        SmoothingLabelEdit::Replace(text) => label_of(text),
        SmoothingLabelEdit::Add(text) => label_of(&format!("{}{text}", old.unwrap_or_default())),
        SmoothingLabelEdit::Remove(text) => {
            let kept: String = old
                .unwrap_or_default()
                .chars()
                .filter(|c| !text.contains(*c))
                .collect();
            label_of(&kept)
        }
    };
    let mut labels = mesh.attributes.smoothing_labels.clone();
    labels.resize(mesh.faces.len(), None);
    let mut changed = false;
    for &f in faces {
        let slot = &mut labels[f as usize];
        let new = next(slot.as_deref());
        if *slot != new {
            *slot = new;
            changed = true;
        }
    }
    if !changed {
        return None;
    }
    if labels.iter().all(Option::is_none) {
        labels.clear();
    }
    let mut out = mesh.clone();
    out.attributes.smoothing_labels = labels;
    Some(out)
}

impl Scene {
    /// Whether every polygon a label command would change has all of
    /// `label`'s characters: a letter button takes it off then (SMG-21).
    pub(crate) fn smoothing_targets_have(&self, label: &str) -> bool {
        let meshes = self
            .mesh_edit_targets()
            .unwrap_or_else(|| self.selection.item.into_iter().collect());
        meshes.into_iter().filter_map(|id| self.item(id)).all(|i| {
            crate::tag_target_faces_in(&i.mesh, &self.selection.sole(i.id))
                .into_iter()
                .all(|f| {
                    let has = stored(&i.mesh, f as usize).unwrap_or_default();
                    label.chars().all(|c| has.contains(c))
                })
        })
    }

    /// Which letters the polygons a label command would change carry, over
    /// every mesh it runs on (SMG-11, SMG-21). Reads each target polygon
    /// once, so a panel should keep the answer while nothing changes.
    pub fn smoothing_letters(&self) -> LetterStates {
        let meshes = self
            .mesh_edit_targets()
            .unwrap_or_else(|| self.selection.item.into_iter().collect());
        let (mut all, mut any, mut some) = (u64::MAX, 0, false);
        for id in meshes {
            let Some(item) = self.item(id).filter(|i| i.is_mesh()) else {
                continue;
            };
            let mesh = &item.mesh;
            if mesh.attributes.smoothing_labels.is_empty() {
                // Nothing on this mesh has a letter; no need to read it.
                some |= !mesh.faces.is_empty();
                all = 0;
                continue;
            }
            for f in crate::tag_target_faces_in(mesh, &self.selection.sole(id)) {
                let bits = stored(mesh, f as usize)
                    .unwrap_or_default()
                    .chars()
                    .filter_map(|c| LETTERS.find(c))
                    .fold(0, |bits, i| bits | 1u64 << i);
                all &= bits;
                any |= bits;
                some = true;
            }
        }
        LetterStates {
            all: if some { all } else { 0 },
            any,
        }
    }
}

impl Editor {
    /// `edit` on the active mesh's target polygons (SMG-11), as one undo
    /// step; several meshes run it once each (multi_tools.rs).
    pub(crate) fn edit_smoothing_labels(&mut self, edit: &SmoothingLabelEdit) -> Result<()> {
        self.require_idle()?;
        if self.selection_start.is_some() {
            return Err("Finish the selection gesture before setting a smoothing group".into());
        }
        let item = self
            .scene
            .active()
            .filter(|i| i.is_mesh())
            .ok_or("Select a mesh first")?;
        let faces = crate::tag_target_faces_in(&item.mesh, &self.scene.selection);
        if faces.is_empty() {
            return Err(match self.scene.selection.mode {
                Mode::Vertex | Mode::Edge if !item.mesh.faces.is_empty() => NEEDS_POLYGONS.into(),
                _ => "The mesh has no polygons for a smoothing group".into(),
            });
        }
        for &f in &faces {
            if f as usize >= item.mesh.faces.len() {
                return Err("Selected polygon no longer exists".into());
            }
            if item.mesh.is_polyline(f as usize) {
                return Err("Smoothing groups go on surface polygons, not curves".into());
            }
        }
        let Some(mesh) = relabelled(&item.mesh, &faces, edit) else {
            return Ok(());
        };
        let before = self.scene.clone();
        self.scene.active_mut().ok_or("Select a mesh first")?.mesh = mesh.into();
        if let Err(e) = self
            .scene
            .validate()
            .and_then(|()| self.identities.observe(&self.scene))
        {
            self.scene = before;
            return Err(e);
        }
        self.record("Set Smoothing Group".into(), before);
        Ok(())
    }

    /// SMG-30..34 on every selected mesh, one undo step that changes only
    /// the selection. All but Expand switch to Polygons mode.
    pub(crate) fn select_smoothing_group(&mut self, request: &GroupSelect) -> Result<()> {
        self.require_idle()?;
        let meshes = self.scene.active_meshes();
        if meshes.is_empty() {
            return Err("Select a mesh first".into());
        }
        let expand = request.mode == GroupSelectMode::Expand;
        if expand && self.scene.selection.mode != Mode::Polygon {
            return Err("Select polygons to expand from, in Polygons mode".into());
        }
        let before = self.scene.clone();
        for id in meshes {
            let Some(item) = self.scene.item(id) else {
                continue;
            };
            let old = self.scene.selection.sole(id).faces.to_vec();
            let faces = if expand {
                expand_by_group(&item.mesh, &old)
            } else {
                let found = faces_in_group(&item.mesh, &request.label, request.exact);
                let set: BTreeSet<u32> = found.iter().copied().collect();
                match request.mode {
                    GroupSelectMode::Remove => {
                        old.into_iter().filter(|f| !set.contains(f)).collect()
                    }
                    GroupSelectMode::Add => {
                        let have: BTreeSet<u32> = old.iter().copied().collect();
                        let more = found.into_iter().filter(|f| !have.contains(f));
                        old.iter().copied().chain(more).collect()
                    }
                    _ => found,
                }
            };
            self.scene.selection.set_faces_of(id, faces);
        }
        if !expand {
            self.scene.selection.mode = Mode::Polygon;
            self.scene.selection.tag = None;
        }
        if self.scene != before {
            self.record_selection("Select by Smoothing Group".into(), before);
        }
        Ok(())
    }
}
