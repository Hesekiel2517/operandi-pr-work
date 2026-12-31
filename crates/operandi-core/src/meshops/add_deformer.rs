//! The Deformers tab's buttons (DEFORMERS.md, DFT-01..07): one press gives
//! every selected mesh a deformer step on top of its Mesh Stack.
//!
//! The reference makes one influence tied to all the meshes. Here a
//! deformer is a step on each mesh, so two meshes get a step each, and
//! both follow the one effector item (DFT-03, DFT-06).
use crate::mesh_stack::{MeshOp, OpKind};
use crate::mesh_stack_editor::OpRow;
use crate::meshop_bend::BEND_ID;
use crate::meshop_lattice::LATTICE_ID;
use crate::meshop_magnet::MAGNET_ID;
use crate::meshop_mesh_wrap::{MESH_WRAP_ID, rest_of};
use crate::meshop_morph_influence::MORPH_INFLUENCE_ID;
use crate::meshop_rotate_effector::ROTATE_EFFECTOR_ID;
use crate::meshop_spline_nodes::{BEZIER_NODES_ID, SPLINE_NODES_ID};
use crate::meshop_transform_effector::TRANSFORM_EFFECTOR_ID;
use crate::meshop_twist::TWIST_ID;
use crate::meshops::meshop_curve_constraint::CURVE_CONSTRAINT_ID;
use crate::meshops::meshop_deformer_influence::{InfluenceType, NAME_KEY, TYPE_KEY};
use crate::meshops::meshop_effector::{
    EFFECTOR_KEY, PLACEMENT_KEY, Placement, adopt_effector, effector_of,
};
use crate::meshops::meshop_effector_settings::flush;
use crate::{Editor, Result, Scene};
use glam::{DMat4, DVec3};
use serde_json::{Map, Value};

/// The meshes a deformer goes on, and its steps' starting values and name.
struct DeformerPlan {
    meshes: Vec<u64>,
    values: Map<String, Value>,
    name: Option<String>,
}

/// A deformer the tab adds with one press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabDeformer {
    Transform,
    Rotation,
    Bend,
    Twist,
    Magnet,
    Morph,
}

impl TabDeformer {
    /// The words of `item.addDeformer`, in the tab's order.
    pub const WORDS: [(&'static str, Self); 5] = [
        ("rotation", Self::Rotation),
        ("deform.bend", Self::Bend),
        ("deform.vortex", Self::Twist),
        ("deform.magnet", Self::Magnet),
        ("morphDeform", Self::Morph),
    ];

    pub fn parse(word: &str) -> Option<Self> {
        let word = word.trim();
        Self::WORDS
            .into_iter()
            .find(|(w, _)| w.eq_ignore_ascii_case(word))
            .map(|(_, d)| d)
    }

    /// The Mesh Stack step it adds.
    pub fn step(self) -> &'static str {
        match self {
            Self::Transform => TRANSFORM_EFFECTOR_ID,
            Self::Rotation => ROTATE_EFFECTOR_ID,
            Self::Bend => BEND_ID,
            Self::Twist => TWIST_ID,
            Self::Magnet => MAGNET_ID,
            Self::Morph => MORPH_INFLUENCE_ID,
        }
    }
}

/// A lattice side at least this long, so a flat mesh can have one (m).
const THINNEST: f64 = 0.001;
/// Curve Constraint's starting Threshold, in meters (DFT-17).
const CONSTRAINT_THRESHOLD: f64 = 1.;

/// What the tab's Lattice window asks (DFT-10, DFT-14).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LatticeSetup {
    /// Parts along X, Y and Z: one fewer than the control points there.
    pub divisions: [u32; 3],
    /// The lattice starts as exactly the mesh's box.
    pub auto_fit: bool,
    /// The item the lattice goes under; `None`: none.
    pub parent: LatticeParent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LatticeParent {
    /// The mesh it deforms.
    Mesh,
    None,
    Item(u64),
}

impl Default for LatticeSetup {
    fn default() -> Self {
        Self {
            divisions: [2, 4, 2],
            auto_fit: true,
            parent: LatticeParent::Mesh,
        }
    }
}

/// What the tab's Spline window asks (DFT-10, DFT-12, DFT-19).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SplineSetup {
    /// `number` nodes along world axis `axis`, spread over `length`
    /// around the world's origin.
    Along {
        number: u32,
        axis: usize,
        length: f64,
    },
    /// Use Selected Mesh: a node on each point of the mesh's first curve.
    MeshCurve,
}

/// The most nodes a spline is made with.
pub const MOST_NODES: u32 = 100;
/// How large a node's ring is drawn: made along an axis, and on a curve's
/// points (DFT-12, DFT-19).
const NODE_RADIUS: f64 = 0.05;
const CURVE_NODE_RADIUS: f64 = 0.02;

/// The most parts a lattice takes along one axis.
pub const MOST_DIVISIONS: u32 = 15;

impl Editor {
    /// The meshes a Deformers button works on: the selected ones, the last
    /// picked first; with an effector selected, the mesh it deforms.
    fn deformer_targets(&self) -> Vec<u64> {
        let takes = |id: &u64| self.scene.item(*id).is_some_and(|i| i.takes_mesh_stack());
        let picked: Vec<u64> = self
            .scene
            .selected_items()
            .into_iter()
            .filter(takes)
            .collect();
        if !picked.is_empty() {
            return picked;
        }
        self.stack_owner().map(|i| i.id).into_iter().collect()
    }

    /// Why a Deformers button would do nothing now, if it would.
    pub fn add_deformer_problem(&self, deformer: TabDeformer) -> Option<String> {
        self.deformer_plan(deformer).err()
    }

    /// What `deformer` would do now, or why it can't.
    fn deformer_plan(&self, deformer: TabDeformer) -> Result<DeformerPlan> {
        // DFT-07: a message for Transform too.
        let mut meshes = self.deformer_targets();
        if meshes.is_empty() {
            return Err("Select a mesh to deform".into());
        }
        let mut values = Map::new();
        let mut name = None;
        let mesh_of = |id: u64| self.scene.item(id).map(|i| &i.mesh);
        if deformer == TabDeformer::Morph {
            let map = self
                .picked_morphs
                .first()
                .ok_or("Select a morph map in the Vertex Maps list first")?;
            meshes.retain(|&id| {
                mesh_of(id).is_some_and(|m| m.attributes.relative_morphs.contains_key(map.as_str()))
            });
            if meshes.is_empty() {
                return Err(format!("The selected mesh has no morph map {map}"));
            }
            values.insert("mapName".into(), map.as_str().into());
            name = Some(map.clone());
        } else if let Some(map) = &self.selected_weight_map
            && meshes.iter().any(|&id| {
                mesh_of(id).is_some_and(|m| m.attributes.point_weights.contains_key(map.as_str()))
            })
        {
            // DFT-02: a selected weight map limits it; selected polygons
            // don't.
            values.insert(TYPE_KEY.into(), InfluenceType::WeightMap.index().into());
            values.insert(NAME_KEY.into(), map.as_str().into());
        }
        for &id in &meshes {
            if self.scene.item(id).is_some_and(|i| i.deformers_only())
                && !crate::splat_stack::takes_op(deformer.step())
            {
                return Err(crate::splat_stack::NOT_A_DEFORMER.into());
            }
        }
        Ok(DeformerPlan {
            meshes,
            values,
            name,
        })
    }

    /// `item.addDeformer` and `weightMap.addDeformer`: one undo step.
    /// Afterwards the effector is selected and the step picked (DFT-01), as
    /// when a deformer is added in the Mesh Ops list.
    pub(crate) fn add_tab_deformer(&mut self, deformer: TabDeformer) -> Result<()> {
        self.require_idle()?;
        let DeformerPlan {
            meshes,
            values,
            name,
        } = self.deformer_plan(deformer)?;
        let kind = OpKind::new(deformer.step())?.with_values(&values)?;
        let label = format!("Add {}", kind.label());
        let before = self.scene.clone();
        let added = add_steps(&mut self.scene, &meshes, kind, name);
        self.finish_deformer(meshes[0], added, label, before)
    }

    /// Selects what was added to `mesh` and records one undo step, or puts
    /// the scene back as it was.
    fn finish_deformer(
        &mut self,
        mesh: u64,
        added: Result<(u64, Option<u64>)>,
        label: String,
        before: Scene,
    ) -> Result<()> {
        let (op, effector) = match added {
            Ok(added) => added,
            Err(e) => {
                self.scene = before;
                return Err(e);
            }
        };
        self.refuse_loop(&before)?;
        if let Some(effector) = effector {
            self.scene.select_item(Some(effector));
        }
        self.meshop_row = Some(OpRow {
            item: mesh,
            op: Some(op),
        });
        self.record(label, before);
        Ok(())
    }

    /// The mesh the Lattice window works on: the last one picked.
    pub fn lattice_target(&self) -> Result<u64> {
        self.deformer_targets()
            .first()
            .copied()
            .ok_or_else(|| "Select a mesh to deform".into())
    }

    /// `deform.lattice.create` (DFT-14): a lattice over the whole mesh,
    /// around its box or, without Auto Fitting, the unit box at its origin.
    pub(crate) fn add_lattice(&mut self, setup: LatticeSetup) -> Result<()> {
        self.require_idle()?;
        let mesh = self.lattice_target()?;
        if setup
            .divisions
            .iter()
            .any(|n| !(1..=MOST_DIVISIONS).contains(n))
        {
            return Err(format!("Divisions must be 1 to {MOST_DIVISIONS}"));
        }
        let place = if setup.auto_fit {
            self.lattice_box(mesh)
        } else {
            DMat4::IDENTITY
        };
        let [x, y, z] = setup.divisions.map(|n| Value::from(n + 1));
        let placement =
            serde_json::to_value(Placement::new(place, place)).map_err(|e| e.to_string())?;
        let values = Map::from_iter([
            ("divX".to_owned(), x),
            ("divY".to_owned(), y),
            ("divZ".to_owned(), z),
            (PLACEMENT_KEY.to_owned(), placement),
        ]);
        let kind = OpKind::new(LATTICE_ID)?.with_values(&values)?;
        let before = self.scene.clone();
        let added = add_steps(&mut self.scene, &[mesh], kind, None).and_then(|(op, effector)| {
            if let Some(effector) = effector {
                let parent = match setup.parent {
                    LatticeParent::Mesh => Some(mesh),
                    LatticeParent::None => None,
                    LatticeParent::Item(id) => Some(id),
                };
                // The same place in the world, and at rest there.
                self.scene.reparent(effector, parent, true)?;
                self.scene.set_effector_rest(effector)?;
            }
            Ok((op, effector))
        });
        self.finish_deformer(mesh, added, "Add Lattice".into(), before)
    }

    /// The meshes the Wrap window offers as the cage: every mesh that has
    /// polygons but the one it bends.
    pub fn wrap_cages(&self) -> Result<Vec<u64>> {
        let mesh = self.lattice_target()?;
        let cages: Vec<u64> = (self.scene.items.iter())
            .filter(|i| i.id != mesh && i.is_mesh() && i.kit.is_none())
            .filter(|i| i.mesh.polygon_count() > 0 || i.mesh_stack.is_some())
            .map(|i| i.id)
            .collect();
        if cages.is_empty() {
            return Err("Wrap needs a second mesh to be the cage".into());
        }
        Ok(cages)
    }

    /// `deform.wrap.create` (DFT-15): mesh `cage` bends the selected mesh,
    /// fitted to its points as they are now.
    pub(crate) fn add_mesh_wrap(&mut self, cage: u64) -> Result<()> {
        self.require_idle()?;
        let mesh = self.lattice_target()?;
        if self.scene.item(mesh).is_some_and(|i| i.deformers_only())
            && !crate::splat_stack::takes_op(MESH_WRAP_ID)
        {
            return Err(crate::splat_stack::NOT_A_DEFORMER.into());
        }
        let values = Map::from_iter([
            ("cage".to_owned(), cage.into()),
            ("rest".to_owned(), rest_of(&self.scene, mesh, cage)?),
        ]);
        let kind = OpKind::new(MESH_WRAP_ID)?.with_values(&values)?;
        let before = self.scene.clone();
        let added = add_steps(&mut self.scene, &[mesh], kind, None);
        self.finish_deformer(mesh, added, "Add Mesh Wrap".into(), before)
    }

    /// The meshes the Curve Constraint window lists: every mesh that shows a
    /// curve, the bent one too.
    pub fn constraint_curves(&self) -> Result<Vec<u64>> {
        self.lattice_target()?;
        let shown = self.evaluated(crate::evaluate::Purpose::Final);
        let has_curve = |id: u64| {
            let item = shown.item(id).filter(|i| i.is_mesh() && i.kit.is_none());
            item.is_some_and(|i| {
                !crate::meshops::meshop_curve_slice::curve_elements(&i.mesh).is_empty()
            })
        };
        let ids = self.scene.items.iter().map(|i| i.id);
        Ok(ids.filter(|&id| has_curve(id)).collect())
    }

    /// `deform.crvConst.create` (DFT-13): the selected mesh is pulled toward
    /// a curve of mesh `curve`. The reference's effector item does nothing
    /// (SPB-66), so ours makes none.
    pub(crate) fn add_curve_constraint(&mut self, curve: u64) -> Result<()> {
        self.require_idle()?;
        let mesh = self.lattice_target()?;
        if self.scene.item(mesh).is_some_and(|i| i.deformers_only())
            && !crate::splat_stack::takes_op(CURVE_CONSTRAINT_ID)
        {
            return Err(crate::splat_stack::NOT_A_DEFORMER.into());
        }
        if curve != 0 && !self.scene.item(curve).is_some_and(|i| i.is_mesh()) {
            return Err("curve must be a mesh item with a curve".into());
        }
        let values = Map::from_iter([
            // 0: the mesh's own curves.
            (
                "curveItem".to_owned(),
                if curve == mesh { 0 } else { curve }.into(),
            ),
            ("radius".to_owned(), CONSTRAINT_THRESHOLD.into()),
            ("falloff".to_owned(), true.into()),
        ]);
        let kind = OpKind::new(CURVE_CONSTRAINT_ID)?.with_values(&values)?;
        let before = self.scene.clone();
        let added = add_steps(&mut self.scene, &[mesh], kind, None);
        self.finish_deformer(mesh, added, "Add Curve Constraint".into(), before)
    }

    /// What the Spline window starts with (DFT-18, ours): three nodes along
    /// the mesh's longest side.
    pub fn spline_start(&self) -> Result<SplineSetup> {
        let mesh = self.lattice_target()?;
        let world = self.scene.world_matrix(mesh)?;
        let size = self.lattice_box(mesh);
        let side = |k: usize| {
            let row = |c: usize| (world * size).col(c)[k].abs();
            row(0) + row(1) + row(2)
        };
        let axis = (1..3).fold(0, |best, k| if side(k) > side(best) { k } else { best });
        Ok(SplineSetup::Along {
            number: 3,
            axis,
            length: side(axis),
        })
    }

    /// `deform.spline.create` (DFT-12, DFT-19): a curve of draggable nodes
    /// that bends the selected mesh. The nodes aren't selected.
    /// `deform.bezier.create` is the same with a Bezier curve (SPB-40).
    pub(crate) fn add_spline_nodes(&mut self, setup: SplineSetup, bezier: bool) -> Result<()> {
        self.require_idle()?;
        let (id, label) = if bezier {
            (BEZIER_NODES_ID, "Add Bezier Nodes")
        } else {
            (SPLINE_NODES_ID, "Add Spline Nodes")
        };
        let mesh = self.lattice_target()?;
        if self.scene.item(mesh).is_some_and(|i| i.deformers_only())
            && !crate::splat_stack::takes_op(id)
        {
            return Err(crate::splat_stack::NOT_A_DEFORMER.into());
        }
        let (places, axis, radius) = match setup {
            SplineSetup::Along {
                number,
                axis,
                length,
            } => (nodes_along(number, axis, length)?, axis, NODE_RADIUS),
            SplineSetup::MeshCurve => {
                let places = self.mesh_curve(mesh)?;
                let run = *places.last().unwrap_or(&DVec3::X) - places[0];
                let axis = run.abs().max_position();
                (places, axis, CURVE_NODE_RADIUS)
            }
        };
        let kind = OpKind::new(id)?;
        let before = self.scene.clone();
        let made = (self.scene).add_spline_nodes(mesh, &places, axis, radius, bezier);
        let added = made.and_then(|nodes| {
            let values = Map::from_iter([
                ("nodes".to_owned(), nodes.into()),
                ("axis".to_owned(), (axis as u64).into()),
            ]);
            add_steps(&mut self.scene, &[mesh], kind.with_values(&values)?, None)
        });
        self.finish_deformer(mesh, added, label.into(), before)
    }

    /// The points of `mesh`'s first curve, in the world.
    fn mesh_curve(&self, mesh: u64) -> Result<Vec<DVec3>> {
        let world = self.scene.world_matrix(mesh)?;
        let item = self.scene.item(mesh).ok_or("Missing mesh item")?;
        let curve = crate::meshops::meshop_curve_slice::curve_elements(&item.mesh);
        let curve = *curve.first().ok_or("The selected mesh has no curve")?;
        let points = crate::meshops::meshop_curve_common::points_of(&item.mesh, curve);
        if points.len() < 2 || points.len() > MOST_NODES as usize {
            return Err(format!("The curve must have 2 to {MOST_NODES} points"));
        }
        Ok(points.iter().map(|&p| world.transform_point3(p)).collect())
    }

    /// The unit box around the origin, moved and sized to `mesh`'s box, in
    /// the mesh's own space. The box is of the mesh as its stack shows it.
    fn lattice_box(&self, mesh: u64) -> DMat4 {
        let bounds = self.scene.item(mesh).and_then(|item| {
            match self.mesh_stack.current(&self.scene, item) {
                Some(shown) => shown.mesh.bounds(),
                None => item.mesh.bounds(),
            }
        });
        let Some((low, high)) = bounds else {
            return DMat4::IDENTITY;
        };
        DMat4::from_translation((low + high) / 2.)
            * DMat4::from_scale((high - low).max(DVec3::splat(THINNEST)))
    }
}

/// DFT-12: centered on the world's origin, spread over the whole length.
fn nodes_along(number: u32, axis: usize, length: f64) -> Result<Vec<DVec3>> {
    if !(2..=MOST_NODES).contains(&number) {
        return Err(format!("Number must be 2 to {MOST_NODES}"));
    }
    if axis > 2 {
        return Err("Axis must be x, y or z".into());
    }
    if !length.is_finite() || length <= 0. {
        return Err("Length must be above 0".into());
    }
    let step = length / f64::from(number - 1);
    Ok((0..number)
        .map(|n| DVec3::AXES[axis] * (f64::from(n) * step - length / 2.))
        .collect())
}

/// Puts a step of `kind` on top of each mesh's stack (DFT-04). The first
/// one gets a new effector item, when it takes one, and the others link
/// it. Returns the first step and the effector.
fn add_steps(
    scene: &mut Scene,
    meshes: &[u64],
    mut kind: OpKind,
    name: Option<String>,
) -> Result<(u64, Option<u64>)> {
    let mut first = None;
    for &item in meshes {
        let stack = scene
            .item_mut(item)
            .ok_or("Missing mesh item")?
            .mesh_stack
            .get_or_insert_with(Default::default);
        let op = stack.next_id;
        stack.next_id = op.checked_add(1).ok_or("Mesh Stack ID limit reached")?;
        // Files from before deleting a step cleared these can hold some.
        crate::meshops::stack_leftovers::forget_steps(scene, item, &[op]);
        let stack = scene
            .item_mut(item)
            .and_then(|i| i.mesh_stack.as_mut())
            .ok_or("Missing Mesh Stack")?;
        stack.push_on_top(MeshOp {
            name: name.clone(),
            id: op,
            enabled: true,
            kind: kind.clone(),
            selection: Vec::new(),
            falloffs: Vec::new(),
            stash: None,
            unplugged: false,
            past_end: false,
        });
        adopt_effector(scene, item, op)?;
        flush(scene, item, op)?;
        if first.is_none() {
            let effector = scene
                .item(item)
                .and_then(|i| i.mesh_stack.as_ref())
                .and_then(|s| s.ops.iter().find(|o| o.id == op))
                .and_then(|o| effector_of(&o.kind));
            if let Some(effector) = effector {
                let link = Map::from_iter([(EFFECTOR_KEY.to_owned(), effector.into())]);
                kind = kind.with_values(&link)?;
            }
            first = Some((op, effector));
        }
    }
    first.ok_or_else(|| "Select a mesh to deform".into())
}
