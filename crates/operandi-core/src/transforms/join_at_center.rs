//! Join at Center (JC-01..31, issue #2583): with the Symmetry option on, a
//! point dragged to the symmetry plane or past it stops on the plane, and on
//! release each pair of mirror partners that stopped there becomes one
//! point. Operandi's own design, off by default.
//!
//! Stopping is the last geometry step of every preview, worked out from the
//! drag's start (`stop_at_center`). Joining changes the point count, so it
//! waits until the edit is kept (`join_stopped_pairs`).
use crate::edges::edge_commands::Welded;
use crate::polygons::vertex_commands::join_pairs;
use crate::selections::multi_active::ComponentSelection;
use crate::symmetry::{Side, match_tolerance_shared, partners_of};
use crate::{Editor, Mesh, Result, Scene, Shared, Symmetry, Tool, TweakElement, TweakGrab};
use glam::DVec3;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

/// JC-25: said when the pairs can't become one point each.
pub const NOT_JOINED: &str =
    "Can't join at the center: the mesh would be invalid. The points stay there unjoined";

/// JC-30: said while a tool that doesn't join is open.
pub fn doesnt_join_message(tool: &str) -> String {
    format!("{tool} doesn't join at the center")
}

/// JC-10: the tools that stop and join.
fn joins(tool: Tool) -> bool {
    matches!(
        tool,
        Tool::Move | Tool::Rotate | Tool::Scale | Tool::Transform | Tool::Tweak
    )
}

/// JC-30: the tools that don't join, and say so.
fn says_it_doesnt_join(tool: Tool) -> bool {
    matches!(
        tool,
        Tool::Extrude | Tool::EdgeExtend | Tool::EdgeSlide | Tool::VertexSlide | Tool::Bend
    )
}

/// One mesh's symmetry plane at the start of a drag.
struct Center {
    symmetry: Symmetry,
    normal: DVec3,
    /// Points this close to the plane are on it, as everywhere in Symmetry.
    tolerance: f64,
}

impl Center {
    fn new(start: &Shared<Mesh>, symmetry: Symmetry) -> Option<Self> {
        Some(Self {
            symmetry,
            normal: symmetry.normal()?,
            tolerance: match_tolerance_shared(start),
        })
    }

    /// JC-11/15: a point that started off the plane is now on it or past it.
    fn stops(&self, from: DVec3, to: DVec3) -> bool {
        let height = self.normal.dot(to) - self.symmetry.offset;
        match self.symmetry.side(from, self.tolerance) {
            Some(Side::Positive) => height <= self.tolerance,
            Some(Side::Negative) => height >= -self.tolerance,
            _ => false,
        }
    }

    /// `p` moved straight onto the plane. On a main axis the coordinate is
    /// the offset itself, with no rounding left over.
    fn onto(&self, p: DVec3) -> DVec3 {
        let mut on = self.symmetry.onto_plane(p);
        if let Some(axis @ 0..=2) = self.symmetry.axis {
            on[axis] = self.symmetry.offset;
        }
        on
    }

    /// The points of `now` that moved from `start` and stop at the plane.
    fn stopped(&self, start: &Mesh, now: &Mesh) -> Vec<u32> {
        let mut points = crate::mesh::moved_points(&start.vertices, &now.vertices);
        points.retain(|&v| self.stops(start.vertices[v as usize], now.vertices[v as usize]));
        points
    }

    /// JC-20: the stopped points that are each other's mirror partners, from
    /// either side, with the spot where they meet.
    fn pairs(&self, start: &Mesh, now: &Mesh, stopped: &[u32]) -> Vec<(Vec<u32>, DVec3)> {
        let partners: BTreeMap<u32, u32> = stopped
            .iter()
            .copied()
            .zip(partners_of(start, self.symmetry, stopped))
            .filter_map(|(v, partner)| Some((v, partner?)))
            .collect();
        let side = |v: u32| {
            self.symmetry
                .side(start.vertices[v as usize], self.tolerance)
        };
        partners
            .iter()
            .filter(|&(v, twin)| v < twin && partners.get(twin) == Some(v))
            .filter(|&(&v, &twin)| side(v) != side(twin))
            .map(|(&v, &twin)| {
                let middle = (now.vertices[v as usize] + now.vertices[twin as usize]) / 2.;
                (vec![v, twin], self.onto(middle))
            })
            .collect()
    }
}

/// What the plane did to a drag that is being kept.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct AtCenter {
    /// The plane stopped at least one point.
    pub(crate) stopped: bool,
    /// At least one pair became one point.
    pub(crate) joined: bool,
    /// The Element falloff's pick has a new number, so the drag's start no
    /// longer matches it.
    pub(crate) picked_anew: bool,
}

/// One mesh's result, ready to go into the scene.
struct Join {
    item: u64,
    pairs: Welded,
}

/// The meshes a drag from `start` changed without adding or removing
/// points, by id.
fn moved_meshes(start: &Scene, now: &Scene) -> Vec<u64> {
    let mut ids = start.active_meshes();
    ids.retain(|&id| {
        let (Some(before), Some(after)) = (start.item(id), now.item(id)) else {
            return false;
        };
        !after.mesh.has_packed()
            && !Shared::same(before.mesh.shared(), after.mesh.shared())
            && before.mesh.vertices.len() == after.mesh.vertices.len()
    });
    ids
}

/// JC-22: `selection` on the joined mesh: a joined point is selected when
/// either of its two was, and what vanished is dropped.
fn carry_selection(selection: &mut ComponentSelection, joined: &Welded) {
    let point = |v: u32| joined.points.get(v as usize).copied().flatten();
    let mut taken = BTreeSet::new();
    let vertices = selection.vertices.iter().filter_map(|&v| point(v));
    selection.vertices = vertices.filter(|&v| taken.insert(v)).collect();
    if !selection.edges.is_empty() {
        let there = joined.mesh.edges();
        let mut taken = BTreeSet::new();
        let edges = selection.edges.iter().filter_map(|&(a, b)| {
            let (a, b) = (point(a)?, point(b)?);
            Some((a.min(b), a.max(b)))
        });
        selection.edges = edges
            .filter(|e| there.binary_search(e).is_ok() && taken.insert(*e))
            .collect();
    }
    if !selection.faces.is_empty() {
        let mut now: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for (new, &old) in joined.faces.iter().enumerate() {
            now.entry(old).or_default().push(new as u32);
        }
        let faces = selection.faces.iter().filter_map(|f| now.get(f));
        selection.faces = faces.flatten().copied().collect();
    }
}

/// The Element falloff's picked element on the joined mesh, or `None` when it
/// vanished.
fn carry_element(element: TweakElement, joined: &Welded) -> Option<TweakElement> {
    let point = |v: u32| joined.points.get(v as usize).copied().flatten();
    Some(match element {
        TweakElement::Vertex(v) => TweakElement::Vertex(point(v)?),
        TweakElement::Edge(a, b) => {
            let (a, b) = (point(a)?, point(b)?);
            if a == b {
                return None;
            }
            TweakElement::Edge(a, b)
        }
        TweakElement::Polygon(f) => {
            TweakElement::Polygon(joined.faces.iter().position(|&old| old == f)? as u32)
        }
    })
}

/// The components of mesh `id` in `scene`'s selection, changed by `change`.
fn edit_selection(scene: &mut Scene, id: u64, change: impl FnOnce(&mut ComponentSelection)) {
    let selection = &mut scene.selection;
    if selection.item != Some(id) {
        if let Some(other) = selection.others.get_mut(&id) {
            change(other);
        }
        return;
    }
    let mut own = ComponentSelection {
        vertices: std::mem::take(&mut selection.vertices),
        edges: std::mem::take(&mut selection.edges),
        faces: std::mem::take(&mut selection.faces),
    };
    change(&mut own);
    selection.vertices = own.vertices;
    selection.edges = own.edges;
    selection.faces = own.faces;
}

impl Editor {
    /// Whether the open tool stops points at the plane now (JC-03, JC-10,
    /// JC-27, JC-31).
    fn stops_at_center(&self) -> bool {
        let pen = |p: &crate::PresetSession| p.row().actor.topology_pen;
        self.symmetry.join_at_center
            && self.symmetry.axis.is_some()
            && !self.scene.selection.mode.is_item_selection()
            && !self.session.preset.as_ref().is_some_and(pen)
            && (self.session.live.as_ref())
                .is_some_and(|live| joins(live.tool) && live.params.uv.is_none())
    }

    /// JC-11..15: the last step of a preview, after Symmetry, the falloff
    /// and the background constraint. Every point that would cross its
    /// mesh's plane is put on it.
    pub(crate) fn stop_at_center(&mut self) -> Result<()> {
        if !self.stops_at_center() {
            return Ok(());
        }
        let Some(live) = self.session.live.as_ref() else {
            return Ok(());
        };
        let base = &live.base;
        let mut scene = None;
        for id in moved_meshes(base, &self.scene) {
            let (Some(before), Some(after)) = (base.item(id), self.scene.item(id)) else {
                continue;
            };
            let Some(center) = Center::new(before.mesh.shared(), self.symmetry_in(id)) else {
                continue;
            };
            let stopped = center.stopped(&before.mesh, &after.mesh);
            if stopped.is_empty() {
                continue;
            }
            let scene = scene.get_or_insert_with(|| self.scene.clone());
            let item = scene.item_mut(id).ok_or("Missing item")?;
            for &v in &stopped {
                let p = &mut item.mesh.vertices[v as usize];
                *p = center.onto(*p);
            }
            // Pressed flat against the plane is kept, as a scale to 0 is.
            crate::editor::mark_flat_polygons(&mut item.mesh, &stopped);
            item.mesh.shared().prove_points_moved(before.mesh.shared());
        }
        if let Some(scene) = scene {
            scene.validate()?;
            self.scene = scene;
        }
        Ok(())
    }

    /// JC-20..26: the live tool's change is being kept, so the pairs that
    /// stopped at the plane join. All of them do or none (JC-25).
    pub(crate) fn join_stopped_pairs(&mut self) -> Result<AtCenter> {
        let mut at = AtCenter::default();
        if !self.stops_at_center() {
            return Ok(at);
        }
        let Some(live) = self.session.live.as_ref() else {
            return Ok(at);
        };
        // JC-26: a morph has no topology of its own to change, so a drag
        // that edits one only stops. It moved the points as they are drawn.
        let morphed = |scene: &Scene| self.lensed_scene(scene, self.edit_morph()?);
        let (start, now, in_morph) = match (morphed(&live.base), morphed(&self.scene)) {
            (Some(start), Some(now)) => (Cow::Owned(start), Cow::Owned(now), true),
            _ => (Cow::Borrowed(&live.base), Cow::Borrowed(&self.scene), false),
        };
        let mut joins = Vec::new();
        for id in moved_meshes(&start, &now) {
            let (Some(before), Some(after)) = (start.item(id), now.item(id)) else {
                continue;
            };
            let Some(center) = Center::new(before.mesh.shared(), self.symmetry_in(id)) else {
                continue;
            };
            let stopped = center.stopped(&before.mesh, &after.mesh);
            at.stopped |= !stopped.is_empty();
            let pairs = center.pairs(&before.mesh, &after.mesh, &stopped);
            if pairs.is_empty() || in_morph {
                continue;
            }
            let Ok(pairs) = join_pairs(&after.mesh, &pairs) else {
                self.symmetry_note = Some(NOT_JOINED.into());
                return Ok(at);
            };
            joins.push(Join { item: id, pairs });
        }
        if joins.is_empty() {
            return Ok(at);
        }
        let mut scene = self.scene.clone();
        let mut element = self.falloff_element;
        for Join { item, pairs } in joins {
            if let Some(pick) = element.filter(|pick| pick.item == item) {
                let there = carry_element(pick.element, &pairs);
                element = there.map(|element| TweakGrab { element, ..pick });
            }
            edit_selection(&mut scene, item, |s| carry_selection(s, &pairs));
            scene.item_mut(item).ok_or("Missing item")?.mesh = pairs.mesh.into();
            // Its selection already names the new points.
            self.multi_fresh.insert(item);
        }
        scene.validate()?;
        self.scene = scene;
        self.synchronize_identities()?;
        self.note_unpaired_points();
        at.joined = true;
        at.picked_anew = element != self.falloff_element;
        self.falloff_element = element;
        Ok(at)
    }

    /// JC-30: what to say about the open tool while the option is on.
    pub(crate) fn join_at_center_notice(&self) -> Option<String> {
        let live = self.session.live.as_ref()?;
        (self.symmetry.join_at_center
            && self.symmetry.axis.is_some()
            && live.params.uv.is_none()
            && says_it_doesnt_join(live.tool))
        .then(|| doesnt_join_message(live.tool.label()))
    }
}
