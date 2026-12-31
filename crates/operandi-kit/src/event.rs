// SPDX-License-Identifier: MIT
//! Tools that hear clicks: what they are told and what they answer.
use crate::call::{slice, text};
use crate::edit::{Edit, Packed};
use crate::entry::guarded;
use crate::{Call, Result};
use operandi_kit_api::abi::{
    HostV4, MESH_EVALUATE_INTRODUCED_IN, MeshCall, Status, ToolEventCall, ToolStepHeader,
};
use operandi_kit_api::identity::{HandleId, ItemId};
use operandi_kit_api::interaction::{Depth, DrawPrimitive, Primitive, Space, ThemeRole};
use operandi_kit_api::mesh_packet::ALIGN;
use operandi_kit_api::tool_event::{EventHit, EventKind, EventRay, ItemRef, PlanEntry, ToolStep};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

/// One press, drag, release or key, or another reason Operandi asks the tool
/// what it makes now. Points are in the world, in meters.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Event {
    pub kind: EventKind,
    /// The point that was meant: the snapped one, else the surface under the
    /// pointer, else the Work Plane.
    pub position: Option<[f64; 3]>,
    /// Where snapping put it, with the `"snapping"` layer.
    pub snapped: Option<[f64; 3]>,
    /// The surface under the pointer. During a drag, as it was at the press.
    pub hit: Option<EventHit>,
    /// Where the pointer meets the Work Plane.
    pub plane: Option<[f64; 3]>,
    pub ray: Option<EventRay>,
    /// The pointer in the view, from its top left corner.
    pub screen: Option<[f64; 2]>,
    /// The number of the drawn [`Mark`] the press took hold of.
    pub handle: Option<u64>,
    /// Which of the tool's `keys`, for [`EventKind::Key`].
    pub key: Option<String>,
    pub shift: bool,
    pub control: bool,
    pub alt: bool,
    pub command: bool,
    /// The active item.
    pub item: Option<ItemId>,
    world: [f64; 16],
}

impl Event {
    /// The event, or `None` for a kind a later Operandi added.
    ///
    /// # Safety
    ///
    /// `raw` is a table Operandi filled in, with what it points at.
    unsafe fn read(raw: &ToolEventCall) -> Option<Self> {
        let kind = match raw.kind {
            ToolEventCall::START => EventKind::Start,
            ToolEventCall::VALUES => EventKind::Values,
            ToolEventCall::PRESS => EventKind::Press,
            ToolEventCall::DRAG => EventKind::Drag,
            ToolEventCall::RELEASE => EventKind::Release,
            ToolEventCall::MOVE => EventKind::Move,
            ToolEventCall::KEY => EventKind::Key,
            _ => return None,
        };
        let given = |flag| raw.given & flag != 0;
        let held = |flag| raw.modifiers & flag != 0;
        // SAFETY: the caller's promise.
        let key = unsafe { text(raw.key) };
        Some(Self {
            kind,
            position: given(ToolEventCall::POSITION).then_some(raw.position),
            snapped: given(ToolEventCall::SNAPPED).then_some(raw.snapped),
            hit: given(ToolEventCall::HIT).then_some(EventHit {
                item: raw.hit_item.0,
                polygon: given(ToolEventCall::HIT_POLYGON).then_some(raw.hit_polygon),
                position: raw.hit_position,
                normal: raw.hit_normal,
            }),
            plane: given(ToolEventCall::PLANE).then_some(raw.plane),
            ray: given(ToolEventCall::RAY).then_some(EventRay {
                origin: raw.ray_origin,
                direction: raw.ray_direction,
            }),
            screen: given(ToolEventCall::SCREEN).then_some(raw.screen),
            handle: given(ToolEventCall::HANDLE).then_some(raw.handle),
            key: (!key.is_empty()).then(|| key.to_owned()),
            shift: held(ToolEventCall::SHIFT),
            control: held(ToolEventCall::CONTROL),
            alt: held(ToolEventCall::ALT),
            command: held(ToolEventCall::COMMAND),
            item: given(ToolEventCall::ACTIVE_ITEM).then_some(raw.active_item),
            world: raw.world,
        })
    }

    /// A point of the active mesh's own space in the world.
    pub fn to_world(&self, point: [f64; 3]) -> [f64; 3] {
        let m = &self.world;
        let [x, y, z] = point;
        std::array::from_fn(|i| m[i] * x + m[4 + i] * y + m[8 + i] * z + m[12 + i])
    }

    /// A point of the world in the space of the active mesh, which is where
    /// the points of [`Call::mesh`] are.
    pub fn to_item(&self, point: [f64; 3]) -> [f64; 3] {
        let column = |c: usize| -> [f64; 3] { std::array::from_fn(|i| self.world[4 * c + i]) };
        let (x, y, z, origin) = (column(0), column(1), column(2), column(3));
        let away = std::array::from_fn(|i| point[i] - origin[i]);
        // Cramer's rule. Operandi refuses a mesh that is squashed flat.
        let size = dot(x, cross(y, z));
        [cross(y, z), cross(z, x), cross(x, y)].map(|side| dot(away, side) / size)
    }
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// What a tool answers. What it leaves out stays as it was, so an empty
/// answer changes nothing.
#[derive(Default)]
pub struct Answer {
    values: Option<Map<String, Value>>,
    draw: Option<Vec<DrawPrimitive>>,
    plan: Option<Plan>,
}

impl Answer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Everything the tool made since it started, in place of the last plan.
    pub fn plan(mut self, plan: Plan) -> Self {
        self.plan = Some(plan);
        self
    }

    /// The marks in the 3D views, in place of the last ones. For a
    /// [`EventKind::Move`] only these can change.
    pub fn draw(mut self, marks: impl IntoIterator<Item = Mark>) -> Self {
        self.draw = Some(marks.into_iter().map(|mark| mark.0).collect());
        self
    }

    /// A new value for one of the tool's fields.
    pub fn value(mut self, key: &str, value: impl Into<Value>) -> Self {
        let values = self.values.get_or_insert_default();
        values.insert(key.to_owned(), value.into());
        self
    }
}

/// Everything a tool made since it started, in order. Each entry has a key,
/// a name of your choice that no other entry of the plan has. Undo, Drop and
/// cancel are Operandi's, so a plan never takes anything back: leave it out.
#[derive(Default)]
pub struct Plan {
    entries: Vec<PlanEntry>,
    meshes: Vec<Packed>,
    /// The length of `meshes` in bytes.
    bytes: usize,
}

impl Plan {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an item. Later entries name it by its key.
    pub fn item(&mut self, key: &str, item: NewItem) {
        self.entries.push(PlanEntry::Item {
            key: key.to_owned(),
            of: item.of,
            name: item.name,
            parent: item.parent,
            position: item.position,
            rotation: item.rotation,
            scale: item.scale,
        });
    }

    /// Changes the active mesh: an edit of [`Call::mesh`], for a tool with
    /// `mesh = true`.
    pub fn mesh(&mut self, key: &str, edit: Edit) {
        self.add_mesh(key, None, edit);
    }

    /// Fills the mesh item this plan makes under the key `item`. Start from
    /// [`Edit::new`].
    pub fn mesh_of(&mut self, key: &str, item: &str, edit: Edit) {
        self.add_mesh(key, Some(item.into()), edit);
    }

    /// Sets a value of an item: one this plan makes, by its key, or one of
    /// the scene, by its id. For the second, the kit has to ask for the
    /// capability `scene.channels.edit@1`.
    pub fn channel(
        &mut self,
        key: &str,
        item: impl Into<ItemRef>,
        channel: &str,
        value: impl Into<Value>,
    ) {
        self.entries.push(PlanEntry::Channel {
            key: key.to_owned(),
            item: item.into(),
            channel: channel.to_owned(),
            value: value.into(),
        });
    }

    /// Selects these points of the active mesh, as it is after the entries
    /// before this one, in place of what was selected.
    pub fn select_points(&mut self, key: &str, points: Vec<u32>) {
        self.select(key, Some(points), None, None, None);
    }

    /// Selects edges, each as its two points.
    pub fn select_edges(&mut self, key: &str, edges: Vec<[u32; 2]>) {
        self.select(key, None, Some(edges), None, None);
    }

    pub fn select_polygons(&mut self, key: &str, polygons: Vec<u32>) {
        self.select(key, None, None, Some(polygons), None);
    }

    /// Selects items. The first becomes the active one.
    pub fn select_items(&mut self, key: &str, items: Vec<ItemRef>) {
        self.select(key, None, None, None, Some(items));
    }

    /// Leaves the entry with this key as it was in the last plan. That saves
    /// sending a big mesh again.
    pub fn keep(&mut self, key: &str) {
        let key = key.to_owned();
        self.entries.push(PlanEntry::Keep { key });
    }

    fn add_mesh(&mut self, key: &str, item: Option<ItemRef>, edit: Edit) {
        let mesh = edit.packed();
        self.entries.push(PlanEntry::Mesh {
            key: key.to_owned(),
            item,
            packet: [self.bytes, mesh.bytes],
        });
        self.bytes += mesh.bytes;
        self.meshes.push(mesh);
    }

    fn select(
        &mut self,
        key: &str,
        points: Option<Vec<u32>>,
        edges: Option<Vec<[u32; 2]>>,
        polygons: Option<Vec<u32>>,
        items: Option<Vec<ItemRef>>,
    ) {
        self.entries.push(PlanEntry::Select {
            key: key.to_owned(),
            points,
            edges,
            polygons,
            items,
        });
    }
}

/// An item a [`Plan`] makes.
#[derive(Clone, Debug)]
pub struct NewItem {
    of: String,
    name: Option<String>,
    parent: Option<ItemRef>,
    position: Option<[f64; 3]>,
    rotation: Option<[f64; 3]>,
    scale: Option<[f64; 3]>,
}

impl NewItem {
    /// An item of any type the command `item.create` makes: `"mesh"`,
    /// `"locator"`, `"light.point"` ..., your kit's own included.
    pub fn new(of: &str) -> Self {
        Self {
            of: of.to_owned(),
            name: None,
            parent: None,
            position: None,
            rotation: None,
            scale: None,
        }
    }

    pub fn name(mut self, name: &str) -> Self {
        self.name = Some(name.to_owned());
        self
    }

    /// An item this plan makes, by its key, or one of the scene, by its id.
    pub fn parent(mut self, parent: impl Into<ItemRef>) -> Self {
        self.parent = Some(parent.into());
        self
    }

    /// In the parent's space, in meters.
    pub fn position(mut self, position: [f64; 3]) -> Self {
        self.position = Some(position);
        self
    }

    /// In radians.
    pub fn rotation(mut self, rotation: [f64; 3]) -> Self {
        self.rotation = Some(rotation);
        self
    }

    pub fn scale(mut self, scale: [f64; 3]) -> Self {
        self.scale = Some(scale);
        self
    }
}

/// Something a tool draws in the 3D views, in the world and in meters.
#[derive(Clone, Debug)]
pub struct Mark(DrawPrimitive);

impl Mark {
    pub fn point(position: [f64; 3]) -> Self {
        Self::of(Primitive::Point { position })
    }

    pub fn line(start: [f64; 3], end: [f64; 3]) -> Self {
        Self::of(Primitive::Line { start, end })
    }

    /// `closed` joins the last point to the first.
    pub fn polyline(points: Vec<[f64; 3]>, closed: bool, dashed: bool) -> Self {
        Self::of(Primitive::Polyline {
            points,
            closed,
            dashed,
        })
    }

    pub fn ring(center: [f64; 3], normal: [f64; 3], radius: f64) -> Self {
        Self::of(Primitive::Ring {
            center,
            normal,
            radius,
        })
    }

    pub fn label(position: [f64; 3], text: &str) -> Self {
        let text = text.to_owned();
        Self::of(Primitive::Label { position, text })
    }

    /// Gives the mark a number of its own. A press on it has that number as
    /// [`Event::handle`], for the whole drag.
    pub fn handle(mut self, number: u64) -> Self {
        self.0.handle = Some(HandleId(number));
        if self.0.role == ThemeRole::Guide {
            self.0.role = ThemeRole::Handle;
        }
        self
    }

    /// Picks the color.
    pub fn role(mut self, role: ThemeRole) -> Self {
        self.0.role = role;
        self
    }

    /// Hides it behind surfaces. Without this it is always in front.
    pub fn behind_surfaces(mut self) -> Self {
        self.0.depth = Depth::Tested;
        self
    }

    fn of(primitive: Primitive) -> Self {
        Self(DrawPrimitive {
            space: Space::WorldMetres,
            depth: Depth::Overlay,
            role: ThemeRole::Guide,
            handle: None,
            primitive,
            color: None,
        })
    }
}

/// Runs one of the kit's functions that hear clicks.
///
/// # Safety
///
/// The arguments are those of an `op_tool_event_<name>` function in
/// operandi_kit_v4.h, in a kit whose `op_kit_open` said OK.
pub unsafe fn hear<S: Default + Serialize + DeserializeOwned>(
    host: *const HostV4,
    event: *const ToolEventCall,
    name: &str,
    tool: fn(&Event, &Call, &mut S) -> Result<Answer>,
) -> Status {
    // SAFETY: every table starts with an initialized header.
    let header = unsafe { (&raw const (*event).header).read() };
    if !header.supports(MESH_EVALUATE_INTRODUCED_IN, size_of::<ToolEventCall>()) {
        return Status::INCOMPATIBLE;
    }
    // SAFETY: the header says the whole struct is there.
    let raw = unsafe { &*event };
    let call: *const MeshCall = raw.call;
    // SAFETY: the caller's promise covers the call and what `raw` points at.
    unsafe {
        guarded(host, call, name, |call, room| {
            let Some(event) = Event::read(raw) else {
                return Ok(());
            };
            let given = (raw.given & ToolEventCall::STATE != 0).then(|| slice(raw.state));
            let mut state = match given {
                Some(text) => serde_json::from_slice(text).map_err(|_| {
                    "This tool's notes are from an older build of the kit. Drop the tool and pick \
                     it again"
                })?,
                None => S::default(),
            };
            let written = |state: &S| {
                serde_json::to_vec(state).map_err(|e| format!("{name}'s state can't be kept: {e}"))
            };
            let before = match given {
                Some(text) => text.to_vec(),
                None => written(&state)?,
            };
            let answer = tool(&event, call, &mut state)?;
            let after = written(&state)?;
            write(answer, (after != before).then_some(after), room)
        })
    }
}

/// Writes an answer as operandi_kit_v4.h describes it (OpToolStepHeader).
fn write(answer: Answer, state: Option<Vec<u8>>, room: &crate::entry::Room) -> Result<()> {
    let Answer { values, draw, plan } = answer;
    if values.is_none() && draw.is_none() && plan.is_none() && state.is_none() {
        return Ok(());
    }
    let (entries, meshes, mesh_bytes) = match plan {
        Some(plan) => (Some(plan.entries), plan.meshes, plan.bytes),
        None => (None, Vec::new(), 0),
    };
    let step = ToolStep {
        values,
        draw,
        plan: entries,
        state: None,
    };
    let step = serde_json::to_vec(&step).map_err(|e| format!("The answer can't be sent: {e}"))?;
    let state_flag = if state.is_some() {
        ToolStepHeader::STATE
    } else {
        0
    };
    let state = state.unwrap_or_default();
    let step_at = size_of::<ToolStepHeader>();
    let state_at = (step_at + step.len()).next_multiple_of(ALIGN);
    let mut at = (state_at + state.len()).next_multiple_of(ALIGN);
    let out = room(at + mesh_bytes)?;
    // ToolStepHeader, field by field.
    out[..8].copy_from_slice(&(step.len() as u64).to_ne_bytes());
    out[8..16].copy_from_slice(&(state.len() as u64).to_ne_bytes());
    out[16..20].copy_from_slice(&state_flag.to_ne_bytes());
    out[step_at..][..step.len()].copy_from_slice(&step);
    out[state_at..][..state.len()].copy_from_slice(&state);
    for mesh in meshes {
        mesh.write(&mut out[at..][..mesh.bytes]);
        at += mesh.bytes;
    }
    Ok(())
}
