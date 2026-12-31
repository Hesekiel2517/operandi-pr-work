//! LXO import of Mesh Operations (spec lxo-mesh-operations, LMO-xx): each
//! operation item linked (`deformers`) to an imported mesh becomes a step
//! of that mesh's Mesh Stack, in the order the links number (LMO-02), with
//! its name, its eye, its settings and the meshes it reads. The file's mesh
//! is the Base Mesh (LMO-04), so the stack runs once the scene is open.
//!
//! Most operations have the same type id and setting names here as in the
//! file; the tables below hold what differs, `mesh_op_words.rs` the
//! choices. Some are saved as several items (an Array is a grid generator
//! and a clone effector): [`RECIPES`]. What can't come in is counted by
//! name in the report, never dropped silently. A step that loses the
//! selection or falloff that held it back comes in switched off, so it
//! doesn't change the whole mesh.
use super::actions::PLACEHOLDER;
use super::mesh_op_words::{from_number, from_word};
use super::morph_influence_import::{self, MorphOps};
use super::phase1::{Extras, RawItem, Value};
use super::{Control, Report, Result};
use crate::Scene;
use crate::animation::ChannelKey;
use crate::mesh_stack::{MeshOp, OpKind};
use crate::meshop_types::{Field, FieldKind, OpDef, op_def};
use serde_json::{Map, Value as Json, json};
use std::collections::{BTreeMap, BTreeSet};

/// The link from an operation to the mesh it works on (LMO-01).
const ON_MESH: &str = "deformers";
/// The link from a generator (or a falloff) to the step it feeds.
const TOOL: &str = "tool";
/// The link from a selection operation to the step it is for.
const SELECTION: &str = "selops";
const MERGE_MESHES: &str = "pmodel.meshmerge";
const BRIDGE: &str = "edge.bridge.item";
/// Merge Hierarchy is an item tag, not a setting (MMS-60).
const HIERARCHY_TAG: &str = "mmHY";
/// `selectionType`'s number is a four-letter code (LMO-08).
const POLYGONS: f64 = 0x504f_4c59 as f64;

/// The operations saved as several items: Operandi's step, the effector
/// that is on the mesh, and the generators linked to it by [`TOOL`].
#[rustfmt::skip]
const RECIPES: &[(&str, &str, &[&str])] = &[
    ("array.clone.item", "effector.clone.item", &["pmodel.array"]),
    ("mirror.clone.item", "effector.clone.item", &["pmodel.mirror"]),
    ("linear.clone.item", "effector.clone.item", &["pmodel.linear"]),
    ("radial.array.item", "effector.clone.item", &["pmodel.helix"]),
    ("scatter.clone.item", "effector.clone.item", &["pmodel.scatter"]),
    ("curve.clone.item", "effector.clone.item", &["gen.pathsteps.item", "pmodel.pathGenCurve"]),
    ("pen.clone.item", "effector.clone.item", &["pmodel.penGen"]),
    ("radial.sweep.item", "effector.sweep.item", &["pmodel.helix"]),
    ("curve.extrude.item", "effector.sweep.item", &["gen.pathsteps.item", "pmodel.pathGenCurve"]),
    ("curve.slice.item", "effector.cutter.item", &["gen.pathsteps.item", "pmodel.pathGenCurve"]),
    ("pen.slice.item", "effector.cutter.item", &["pmodel.penGen"]),
    ("prim.slice.item", "effector.cutter.item", &["content.preset.item", "gen.primitive.item"]),
];

/// The links that name the meshes a step reads, stored on those meshes:
/// the step (or the generator in it), the link's name, and the setting it
/// fills here.
#[rustfmt::skip]
const SOURCES: &[(&str, &str, &str)] = &[
    ("boolean.meshop.item", "boolean.graph", "driver"),
    ("solidDrill.meshop.item", "solidDrill.graph", "driver"),
    ("axisDrill.meshop.item", "axisDrill.graph", "driver"),
    (MERGE_MESHES, "pmodel.meshmerge.graph", "sources"),
    ("surfaceConstraint.meshop.item", "surfaceConstraint.graph", "surface"),
    ("uvtransform", "uvtransform.graph", "target"),
    ("laceGeom", "laceGeom.graph", "guide"),
    ("curve.rebuildSpan", "curve.rebuildSpan.graph", "alignmentMesh"),
    ("pmodel.pathGenCurve", "pmodel.pathGenCurve.curvegraph", "curveItem"),
    ("pmodel.penGen", "pmodel.penGen.graph", "curveItem"),
];

/// Settings that only say how the reference draws an operation's handles
/// or which one it edits next.
#[rustfmt::skip]
const DISPLAY_ONLY: &[&str] = &[
    "handleMode", "showCorner", "showPart", "showShape", "showRotate", "showHandle",
    "sx", "sy", "sw", "edit", "curr", "newSel", "drawSliced", "preview",
    "handleId", "handleLineWidth", "alpha1", "alpha2", "alphaN",
];

/// The steps made, by the Modo items' reference IDs.
#[derive(Default)]
pub(super) struct Steps {
    pub(super) morphs: MorphOps,
    /// (mesh item, Mesh Stack op id); every item of a step saved as
    /// several has an entry.
    ops: BTreeMap<u32, (u64, u64)>,
}

impl Steps {
    /// Where a key on Modo item `modo`'s channel `name` goes, when that
    /// item is (part of) an imported step.
    pub(super) fn channel(&self, modo: u32, name: &str) -> Option<ChannelKey> {
        let step = self.ops.get(&modo).filter(|_| name != "level");
        step.map(|(mesh, op)| ChannelKey::new(*mesh, &format!("op{op}.{}", here(name))))
            .or_else(|| morph_influence_import::channel(&self.morphs, modo, name))
    }
}

/// A link into an item: its name, the item it comes from and its number.
type Incoming<'a> = BTreeMap<u32, Vec<(&'a str, u32, u32)>>;

/// Whether items of type `kind` are Mesh Operations or part of one, which
/// this module brings in or reports.
pub(super) fn handled(kind: &str) -> bool {
    // The switch beside every Bridge only says what the reference draws.
    is_step(kind) || kind == "cmRangeToArray"
}

/// Whether items of type `kind` become a step, alone or with others.
fn is_step(kind: &str) -> bool {
    let part = |(_, effector, generators): &(&str, &str, &[&str])| {
        *effector == kind || generators.contains(&kind)
    };
    op_def(kind).is_some() || RECIPES.iter().any(part)
}

/// Whether an item of type `kind` on a mesh deforms it instead of being a
/// Mesh Operation.
fn deforms(kind: &str) -> bool {
    super::rig_import::handled(kind)
        || kind.starts_with("deform")
        || matches!(kind, "locator" | "locdeform" | "softLag" | "itemInfluence")
}

/// Whether an item of type `kind` is a deformer nothing here reads yet
/// (docs/questions/lxo-mesh-operations.md).
fn lost_deformer(kind: &str) -> bool {
    deforms(kind) && !super::rig_import::handled(kind) && kind != "locator"
}

/// Operandi's name for setting `name`.
fn here(name: &str) -> &str {
    match name {
        "segs" | "level" => "segments",
        _ => name,
    }
}

fn oid(id: u32) -> u64 {
    u64::from(id) + 1
}

/// Working memory charged for one step: the operations with the most
/// settings hold about this much, however short their record is.
const STEP_COST: usize = 8 * 1024;

/// Charges for the steps [`create`] will make, before it makes them.
pub(super) fn charge(items: &BTreeMap<u32, RawItem>, c: &mut Control<'_>) -> Result<()> {
    let on_a_mesh = |i: &&RawItem| !deforms(&i.kind) && i.link(ON_MESH).is_some();
    let steps = items.values().filter(on_a_mesh).count();
    c.charge(steps.saturating_mul(STEP_COST))
}

/// Makes the Mesh Stacks of the imported meshes, Morph Influences last.
pub(super) fn create(
    scene: &mut Scene,
    items: &BTreeMap<u32, RawItem>,
    extras: &Extras,
    report: &mut Report,
) -> Steps {
    let mut incoming = Incoming::new();
    for item in items.values() {
        for (graph, target, number) in &item.links {
            let to = incoming.entry(*target).or_default();
            to.push((graph, item.id, *number));
        }
    }
    let mut found: Vec<(u32, u32, &RawItem)> = Vec::new();
    for item in items.values().filter(|i| !deforms(&i.kind)) {
        if let Some((_, mesh, number)) = item.links.iter().find(|(g, ..)| g == ON_MESH) {
            found.push((*mesh, *number, item));
        }
    }
    found.sort_by_key(|(mesh, number, item)| (*mesh, *number, item.order));
    let mut steps = Steps::default();
    let mut made = 0usize;
    for (mesh, _, item) in found {
        let mesh = oid(mesh);
        if !scene.item(mesh).is_some_and(|i| i.is_mesh()) {
            continue;
        }
        let step = Step::read(item, items, &incoming);
        let op = step.build(scene, mesh, extras, report);
        let Some(target) = scene.item_mut(mesh) else {
            continue;
        };
        let stack = target.mesh_stack.get_or_insert_default();
        let id = stack.next_id;
        stack.next_id += 1;
        stack.ops.push(MeshOp { id, ..op });
        for part in &step.parts {
            steps.ops.insert(part.id, (mesh, id));
        }
        made += 1;
    }
    if made > 0 {
        let note = format!("{made} Mesh Operations imported into Mesh Stacks");
        report.notes.push(note);
        report.notes.extend(crate::mesh_stack::break_loops(scene));
    }
    let parts = items.values().filter(|i| is_step(&i.kind));
    for loose in parts.filter(|i| !steps.ops.contains_key(&i.id)) {
        report.omit(format!(
            "“{}” items that aren't on an imported mesh",
            loose.kind
        ));
    }
    for item in items.values().filter(|i| lost_deformer(&i.kind)) {
        report.omit(format!("“{}” deformers", item.kind));
    }
    steps.morphs = morph_influence_import::create(scene, items, report);
    steps
}

/// One Mesh Operation of the file.
struct Step<'a> {
    /// Operandi's type for it; the file's when there is none.
    kind: &'a str,
    /// Its item on the mesh, then the generators that feed it.
    parts: Vec<&'a RawItem>,
    /// The links into those items, with the item type each goes to.
    links: Vec<(&'a str, &'a str, &'a RawItem, u32)>,
}

impl<'a> Step<'a> {
    fn read(item: &'a RawItem, items: &'a BTreeMap<u32, RawItem>, incoming: &Incoming<'a>) -> Self {
        let into = |to: &'a RawItem| {
            let links = incoming.get(&to.id).into_iter().flatten();
            links.filter_map(move |(graph, from, number)| {
                Some((to.kind.as_str(), *graph, items.get(from)?, *number))
            })
        };
        let generator = |kind: &str| RECIPES.iter().any(|(.., g)| g.contains(&kind));
        let mut generators: Vec<&RawItem> = into(item)
            .filter(|(_, graph, from, _)| *graph == TOOL && generator(&from.kind))
            .map(|(_, _, from, _)| from)
            .collect();
        generators.sort_by_key(|i| &i.kind);
        let fits = |(_, effector, parts): &&(&str, &str, &[&str])| {
            *effector == item.kind
                && generators
                    .iter()
                    .map(|g| g.kind.as_str())
                    .eq(parts.iter().copied())
        };
        let recipe = RECIPES.iter().find(fits);
        let mut parts = vec![item];
        parts.extend(generators);
        let mut links: Vec<_> = parts
            .iter()
            .flat_map(|p| into(p))
            .filter(|(_, _, from, _)| !parts.iter().any(|p| p.id == from.id))
            .collect();
        links.sort_by_key(|(.., number)| *number);
        Self {
            kind: recipe.map_or(item.kind.as_str(), |(kind, ..)| kind),
            parts,
            links,
        }
    }

    /// The step on mesh `mesh`, with id 0 until it is on the stack.
    fn build(&self, scene: &Scene, mesh: u64, extras: &Extras, report: &mut Report) -> MeshOp {
        let name = Some(self.parts[0].label()).filter(|n| !n.is_empty());
        let read = |key: &str| Setting::read(&self.parts, extras, key);
        let on = |part: &&RawItem| {
            let enable = Setting::read(std::slice::from_ref(part), extras, "enable");
            !matches!(enable, Some(Setting { value: Value::Number(n), .. }) if *n == 0.)
        };
        let mut enabled = self.parts.iter().all(on);
        let kind = match op_def(self.kind) {
            Some(def) => {
                let mut values = Values::new(&*def, self.kind);
                values.settings(read);
                values.leftovers(&self.parts, extras);
                self.sources(&mut values, scene, mesh);
                values.finish(report)
            }
            None => {
                report.omit(format!(
                    "“{}” mesh operations (kept as steps that do nothing)",
                    self.kind
                ));
                OpKind::from_raw(self.kind, 1, self.kept(extras))
            }
        };
        let held = |graph: &str| self.links.iter().any(|(_, g, ..)| *g == graph);
        for (graph, what) in [(SELECTION, "selection"), (TOOL, "falloff")] {
            if held(graph) {
                enabled = false;
                report.omit(format!(
                    "mesh operation {what}s (their steps come in switched off)"
                ));
            }
        }
        MeshOp {
            name,
            id: 0,
            enabled,
            kind,
            selection: vec![],
            falloffs: vec![],
            stash: None,
            unplugged: false,
            past_end: false,
        }
    }

    /// Fills the settings that name other meshes from the links they are
    /// stored as.
    fn sources(&self, values: &mut Values<'_>, scene: &Scene, mesh: u64) {
        for (to, graph, from, _) in &self.links {
            let known = SOURCES.iter().find(|(t, g, _)| t == to && g == graph);
            let Some((.., key)) = known else {
                if graph.ends_with(".graph") {
                    values.lost.insert(format!("link “{graph}”"));
                }
                continue;
            };
            let id = oid(from.id);
            let there = id != mesh && scene.item(id).is_some_and(|i| i.is_mesh());
            if !(there && values.link(key, id)) {
                values.lost.insert(format!("source ({})", from.kind));
            }
        }
        if self.kind == MERGE_MESHES {
            let on = self.parts[0].tags.get(HIERARCHY_TAG);
            values.set("hierarchy", json!(on.is_some_and(|t| t == "1")));
        }
        if self.kind == BRIDGE {
            let polygons = matches!(
                self.parts[0].channels.get("selectionType"),
                Some(Value::Number(n)) if *n == POLYGONS
            );
            values.set("selectionType", json!(u32::from(polygons)));
        }
    }

    /// Every setting as the file has it, for a step Operandi doesn't know.
    fn kept(&self, extras: &Extras) -> Json {
        let names = self.parts.iter().flat_map(|p| p.channels.keys());
        let value = |name: &String| {
            let found = Setting::read(&self.parts, extras, name)?;
            Some((
                name.clone(),
                match found.value {
                    Value::Number(n) => json!(n),
                    Value::Text(t) => json!(t),
                },
            ))
        };
        Json::Object(names.filter_map(value).collect())
    }
}

/// The action layers, the one that counts first (LMO-05).
fn layers(extras: &Extras) -> [&super::actions::Layer; 3] {
    let a = &extras.actions;
    [&a.edit, &a.scene, &a.setup]
}

/// A setting's value in the file.
struct Setting<'a> {
    value: &'a Value,
    /// An action list has it: it was changed from its start value.
    changed: bool,
}

impl<'a> Setting<'a> {
    /// Setting `key` of the first of `parts` that has it: the action
    /// lists' value (edit, scene, setup), else the one its record repeats
    /// (LMO-05, LMO-06).
    fn read(parts: &[&'a RawItem], extras: &'a Extras, key: &str) -> Option<Self> {
        let has = |p: &&&'a RawItem| {
            p.channels.contains_key(key)
                || layers(extras)
                    .iter()
                    .any(|l| l.records.get(&p.id).is_some_and(|r| r.contains_key(key)))
        };
        let part = *parts.iter().find(has)?;
        let listed = layers(extras).into_iter().find_map(|layer| {
            let record = layer.records.get(&part.id)?.get(key)?;
            record
                .value
                .as_ref()
                .filter(|_| record.ty & PLACEHOLDER == 0)
        });
        match listed {
            Some(value) => Some(Self {
                value,
                changed: true,
            }),
            None => Some(Self {
                value: part.channels.get(key)?,
                changed: false,
            }),
        }
    }
}

/// A step's values while they are filled in.
struct Values<'a> {
    def: &'a dyn OpDef,
    /// The type id.
    kind: &'a str,
    map: Map<String, Json>,
    /// What had to be left out.
    lost: BTreeSet<String>,
}

impl<'a> Values<'a> {
    fn new(def: &'a dyn OpDef, kind: &'a str) -> Self {
        let map = match def.defaults() {
            Json::Object(map) => map,
            _ => Map::new(),
        };
        Self {
            def,
            kind,
            map,
            lost: BTreeSet::new(),
        }
    }

    /// Sets `key`, keeping what was there when the operation doesn't take
    /// the value.
    fn set(&mut self, key: &str, value: Json) -> bool {
        let before = self.map.insert(key.into(), value);
        if self
            .def
            .read(self.def.version(), &Json::Object(self.map.clone()))
            .is_ok()
        {
            return true;
        }
        match before {
            Some(v) => self.map.insert(key.into(), v),
            None => self.map.remove(key),
        };
        false
    }

    /// Fills in every setting the file has under the same name, or the one
    /// [`here`] and [`Self::rounding`] know.
    fn settings(&mut self, read: impl Fn(&str) -> Option<Setting<'a>>) {
        let def = self.def;
        for field in def.fields() {
            let key: &str = &field.key;
            if is_link(field) {
                continue;
            }
            let found = match (key, read(key)) {
                ("segments", None) => read("segs"),
                (_, found) => found,
            };
            let Some(found) = found else {
                continue;
            };
            let Some(value) = self.convert(field, found.value) else {
                if found.changed {
                    self.lose(key);
                }
                continue;
            };
            let same = self.map.get(key) == Some(&value);
            let unused =
                matches!(field.kind, FieldKind::Hidden) || def.unsupported_fields().contains(&key);
            if !(same || self.set(key, value)) || (unused && !same) {
                self.lose(key);
            }
        }
        // Round Level L is 2 L segments, 0 is one (EBC-B3-02).
        if let Some(Setting {
            value: Value::Number(level),
            ..
        }) = read("level")
        {
            self.set("segments", json!((2. * level).max(1.) as u32));
        }
    }

    fn lose(&mut self, key: &str) {
        if !DISPLAY_ONLY.contains(&key) {
            self.lost.insert(format!("setting “{key}”"));
        }
    }

    /// Lists the settings changed in the file that Operandi's step doesn't
    /// have.
    fn leftovers(&mut self, parts: &[&RawItem], extras: &Extras) {
        for part in parts {
            for layer in layers(extras) {
                for (key, record) in layer.records.get(&part.id).into_iter().flatten() {
                    let known = matches!(key.as_str(), "enable" | "selectionType")
                        || self.def.fields().iter().any(|f| f.key == here(key));
                    if !known && record.ty & PLACEHOLDER == 0 {
                        self.lose(key);
                    }
                }
            }
        }
    }

    /// Links mesh `id` to setting `key`.
    fn link(&mut self, key: &str, id: u64) -> bool {
        match self.map.get(key) {
            Some(Json::Array(list)) => {
                let mut list = list.clone();
                list.push(json!(id));
                self.set(key, Json::Array(list))
            }
            Some(Json::Number(n)) if n.as_u64() == Some(0) => self.set(key, json!(id)),
            _ => false,
        }
    }

    /// The file's `value` as `field` stores it here.
    fn convert(&self, field: &Field, value: &Value) -> Option<Json> {
        let key: &str = &field.key;
        if let FieldKind::Choice(names) = &field.kind {
            let index = match value {
                Value::Text(word) => from_word(self.kind, key, word),
                Value::Number(n) => from_number(self.kind, key, *n),
            };
            return index
                .filter(|i| (*i as usize) < names.len())
                .map(|i| json!(i));
        }
        match (self.map.get(key)?, value) {
            (Json::Bool(_), Value::Number(n)) => Some(json!(*n != 0.)),
            (Json::Number(old), Value::Number(n)) if old.is_f64() => Some(json!(n)),
            (Json::Number(_), Value::Number(n)) if n.fract() == 0. => Some(json!(*n as i64)),
            (Json::String(_) | Json::Null, Value::Text(t)) => Some(json!(t)),
            _ => None,
        }
    }

    fn finish(self, report: &mut Report) -> OpKind {
        for what in self.lost {
            report.omit(format!("{} {what} not imported", self.def.label()));
        }
        OpKind::from_raw(self.kind, self.def.version(), Json::Object(self.map))
    }
}

/// Whether `field` names other items, which the file stores as links.
fn is_link(field: &Field) -> bool {
    matches!(
        field.kind,
        FieldKind::Item | FieldKind::Items | FieldKind::Locators | FieldKind::AnyItem
    )
}
