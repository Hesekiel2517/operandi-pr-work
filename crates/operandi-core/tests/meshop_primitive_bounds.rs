//! Min and Max on the primitive steps (mesh-op gap lane 4, 2026-12-16):
//! the lowest and highest corner, kept in step with Position and Size.
use operandi_core::mesh_stack::OpKind;
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::{Command, Editor, Mesh};
use serde_json::{Value, json};

/// (step, whether Size is the full size rather than a radius).
const STEPS: [(&str, bool); 6] = [
    ("prim.cube.item", true),
    ("prim.sphere.item", false),
    ("prim.cylinder.item", false),
    ("prim.cone.item", false),
    ("prim.capsule.item", false),
    ("prim.ellipsoid.item", false),
];

struct Step {
    e: Editor,
    item: u64,
}
impl Step {
    fn new(id: &str) -> Self {
        let mut e = Editor::default();
        e.scene.new_mesh().unwrap();
        let item = e.scene.items[0].id;
        e.scene.select_item(Some(item));
        e.dispatch(Command::MeshOpCreate(id.into())).unwrap();
        Self { e, item }
    }
    fn op(&self) -> OpRef {
        let stack = self
            .e
            .scene
            .item(self.item)
            .unwrap()
            .mesh_stack
            .as_ref()
            .unwrap();
        OpRef {
            item: self.item,
            op: stack.ops[0].id,
        }
    }
    fn set(&mut self, v: Value) {
        let Value::Object(values) = v else {
            panic!("an object")
        };
        let op = self.op();
        self.e.dispatch(Command::MeshOpSet { op, values }).unwrap();
    }
    fn values(&self) -> Value {
        let stack = self
            .e
            .scene
            .item(self.item)
            .unwrap()
            .mesh_stack
            .as_ref()
            .unwrap();
        stack.ops[0].kind.values()
    }
    fn mesh(&self) -> Mesh {
        (*self
            .e
            .mesh_stack
            .current(&self.e.scene, self.e.scene.item(self.item).unwrap())
            .unwrap()
            .mesh)
            .clone()
    }
}

fn n(v: &Value, k: &str) -> f64 {
    v[k].as_f64().unwrap_or_else(|| panic!("no {k}"))
}
fn half(v: &Value, a: &str, full: bool) -> f64 {
    let s = n(v, &format!("size{a}"));
    if full { s / 2. } else { s }
}
fn consistent(v: &Value, full: bool, what: &str) {
    for a in ["X", "Y", "Z"] {
        let c = n(v, &format!("cen{a}"));
        let h = half(v, a, full);
        assert!(
            (n(v, &format!("min{a}")) - (c - h)).abs() < 1e-12,
            "{what} min{a}"
        );
        assert!(
            (n(v, &format!("max{a}")) - (c + h)).abs() < 1e-12,
            "{what} max{a}"
        );
    }
}

#[test]
fn new_steps_have_their_corners() {
    for (id, full) in STEPS {
        consistent(&Step::new(id).values(), full, id);
    }
}

#[test]
fn moving_a_corner_holds_the_other() {
    for (id, full) in STEPS {
        let mut s = Step::new(id);
        let max_x = n(&s.values(), "maxX");
        s.set(json!({"minX": -2.0}));
        let v = s.values();
        assert_eq!(n(&v, "minX"), -2.0, "{id}");
        assert_eq!(n(&v, "maxX"), max_x, "{id}");
        consistent(&v, full, id);
        // The shape spans the new corners along X.
        let m = s.mesh();
        let lo = m.vertices.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
        let hi = m
            .vertices
            .iter()
            .map(|p| p.x)
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(
            (lo + 2.).abs() < 1e-6 && (hi - max_x).abs() < 1e-6,
            "{id}: {lo}..{hi}"
        );
    }
}

#[test]
fn position_and_size_move_the_corners() {
    for (id, full) in STEPS {
        let mut s = Step::new(id);
        s.set(json!({"cenY": 3.0, "sizeZ": 2.0}));
        consistent(&s.values(), full, id);
        s.set(json!({"minY": 1.0, "maxY": 5.0}));
        let v = s.values();
        assert_eq!(n(&v, "cenY"), 3.0, "{id}");
        assert_eq!(half(&v, "Y", full), 2.0, "{id}");
        s.e.dispatch(Command::Undo).unwrap();
        consistent(&s.values(), full, id);
    }
}

#[test]
fn older_steps_read_their_corners() {
    for (id, full) in STEPS {
        let mut v = Step::new(id).values();
        let map = v.as_object_mut().unwrap();
        for k in ["minX", "minY", "minZ", "maxX", "maxY", "maxZ"] {
            map.remove(k);
        }
        map.insert("cenX".into(), 1.5.into());
        let old = OpKind::from_raw(id, 2, v);
        consistent(&old.values(), full, id);
    }
}
