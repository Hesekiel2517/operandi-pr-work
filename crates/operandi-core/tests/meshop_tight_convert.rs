//! Tight Conversion on Mesh Stack selection rows (GitHub #502, MSS-111,
//! Operandi's own): picked polygons hand over only the edges two of them
//! share and the points inside, never the outline; and the corrected
//! "all parts" rule for edges to polygons (MSS-110).
use glam::dvec3;
use operandi_core::mesh_stack::MeshOp;
use operandi_core::mesh_stack_editor::{OpRef, SelOpEdit};
use operandi_core::meshop_selection::{SelKind, SelOp, resolve};
use operandi_core::meshop_types::SelElement;
use operandi_core::{Command, Editor, Face, Mesh, persistence};
use serde_json::Value;

fn cube() -> Mesh {
    operandi_core::cube_geometry(glam::DVec3::ZERO, glam::DVec3::ONE).unwrap()
}
fn index(text: &str) -> SelOp {
    SelOp::new(SelKind::Index {
        index: text.into(),
        made_on: None,
    })
}
fn tight(s: SelOp) -> SelOp {
    SelOp { tight: true, ..s }
}
fn from(s: SelOp, k: SelElement) -> SelOp {
    SelOp {
        convert: Some(k),
        ..s
    }
}
fn count(row: &SelOp, m: &Mesh, el: SelElement) -> usize {
    resolve(std::slice::from_ref(row), m, el)
        .unwrap()
        .unwrap()
        .len()
}
/// The cube's polygons other than polygon 0 that share an edge with it.
fn neighbour_of_0(m: &Mesh) -> usize {
    let zero = &m.faces[0].vertices;
    (1..m.faces.len())
        .find(|&f| {
            m.faces[f]
                .vertices
                .iter()
                .filter(|v| zero.contains(v))
                .count()
                == 2
        })
        .unwrap()
}
/// A 2 x 1 strip of quads: open, so it has a border.
fn strip() -> Mesh {
    let quad = |v: [u32; 4]| Face {
        vertices: v.to_vec(),
        uv: None,
        material: "Default".into(),
        smooth: false,
        part: None,
        material_label: None,
    };
    Mesh {
        vertices: vec![
            dvec3(0., 0., 0.),
            dvec3(1., 0., 0.),
            dvec3(2., 0., 0.),
            dvec3(0., 0., 1.),
            dvec3(1., 0., 1.),
            dvec3(2., 0., 1.),
        ],
        faces: vec![quad([0, 1, 4, 3]), quad([1, 2, 5, 4])].into(),
        ..Default::default()
    }
}

/// Polygons to edges: tight keeps only the edges two picked polygons
/// share; off (the default) keeps every edge they touch.
#[test]
fn polygons_to_edges_keeps_shared_edges() {
    let m = cube();
    let pair = format!("0,{}", neighbour_of_0(&m));
    let row = from(index(&pair), SelElement::Polygon);
    assert_eq!(count(&row, &m, SelElement::Edge), 7);
    assert_eq!(count(&tight(row), &m, SelElement::Edge), 1);
    // One polygon alone encloses no edge.
    let one = tight(from(index("0"), SelElement::Polygon));
    assert_eq!(count(&one, &m, SelElement::Edge), 0);
    // The whole cube: every edge.
    let all = tight(from(index("0,1,2,3,4,5"), SelElement::Polygon));
    assert_eq!(count(&all, &m, SelElement::Edge), 12);
}

/// Polygons to points: tight keeps only points every polygon around is
/// picked for.
#[test]
fn polygons_to_points_keeps_surrounded_points() {
    let m = cube();
    // Five sides (all but polygon 0): the four corners away from it.
    let five = from(index("1,2,3,4,5"), SelElement::Polygon);
    assert_eq!(count(&five, &m, SelElement::Point), 8);
    assert_eq!(count(&tight(five), &m, SelElement::Point), 4);
    let all = tight(from(index("0,1,2,3,4,5"), SelElement::Polygon));
    assert_eq!(count(&all, &m, SelElement::Point), 8);
}

/// Edges to polygons (MSS-110): a polygon needs all its edges, with or
/// without Tight Conversion.
#[test]
fn edges_to_polygons_needs_every_edge() {
    let m = cube();
    // Polygon 0's four edges, numbered as the mesh's edge list.
    let edges = m.edges();
    let zero = &m.faces[0].vertices;
    let picked: Vec<String> = edges
        .iter()
        .enumerate()
        .filter(|(_, (a, b))| zero.contains(a) && zero.contains(b))
        .map(|(i, _)| i.to_string())
        .collect();
    assert_eq!(picked.len(), 4);
    let row = from(index(&picked.join(",")), SelElement::Edge);
    let got = |r: &SelOp| {
        resolve(std::slice::from_ref(r), &m, SelElement::Polygon)
            .unwrap()
            .unwrap()
    };
    assert_eq!(got(&row), [0]);
    assert_eq!(got(&tight(row)), [0]);
    let three = from(index(&picked[..3].join(",")), SelElement::Edge);
    assert!(
        got(&three).is_empty(),
        "three of four edges make no polygon"
    );
}

/// MSS-111: Tight matches Convert then Boundary Edges Subtract, which
/// keeps an edge two picked polygons share even where a third, unpicked
/// polygon also uses it.
#[test]
fn a_shared_edge_counts_even_with_an_unpicked_third_polygon() {
    let mut m = strip();
    // A fin: a third quad standing on the middle edge (points 1 and 4).
    let n = m.vertices.len() as u32;
    m.vertices.push(dvec3(1., 1., 0.));
    m.vertices.push(dvec3(1., 1., 1.));
    let mut faces = m.faces.to_vec();
    let mut fin = faces[0].clone();
    fin.vertices = vec![1, n, n + 1, 4];
    faces.push(fin);
    m.faces = faces.into();
    let both = tight(from(index("0,1"), SelElement::Polygon));
    assert_eq!(count(&both, &m, SelElement::Edge), 1);
}

/// The mesh's border never counts as enclosed: picking a whole open
/// strip keeps only its middle edge and no point (every point is on the
/// border).
#[test]
fn the_border_is_not_inside() {
    let m = strip();
    let both = tight(from(index("0,1"), SelElement::Polygon));
    assert_eq!(count(&both, &m, SelElement::Edge), 1);
    assert_eq!(count(&both, &m, SelElement::Point), 0);
}

/// Picks that change kind without Convert From (a polygon set read on an
/// edge op, as Select by Previous Operation does) convert tightly too;
/// points and same-kind rows are unchanged.
#[test]
fn implicit_conversions_and_unchanged_kinds() {
    let mut m = cube();
    let pair = [0, neighbour_of_0(&m) as u32];
    m.attributes
        .polygon_sets
        .insert("Pair".into(), pair.into_iter().collect());
    let set = SelOp::new(SelKind::SelectionSet {
        name: "Pair".into(),
    });
    assert_eq!(count(&set, &m, SelElement::Edge), 7);
    assert_eq!(count(&tight(set), &m, SelElement::Edge), 1);
    // Same kind: nothing to convert.
    assert_eq!(count(&tight(index("0,1")), &m, SelElement::Polygon), 2);
    // Points already convert tightly either way.
    let point = from(index("0"), SelElement::Point);
    assert_eq!(
        count(&point, &m, SelElement::Edge),
        count(&tight(point), &m, SelElement::Edge)
    );
}

fn op(e: &Editor, r: OpRef) -> &MeshOp {
    let s = e.scene.item(r.item).unwrap().mesh_stack.as_ref().unwrap();
    &s.ops[s.index_of(r.op).unwrap()]
}

/// On an op the setting is the row's own: undo, save and reopen (native
/// version 92; an older number is refused) and an untouched scene keeps
/// its older version.
#[test]
fn tight_row_undoes_saves_and_reopens() {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let item = e.scene.items.last().unwrap().id;
    e.scene.select_item(Some(item));
    e.dispatch(Command::MeshOpCreate("prim.cube.item".into()))
        .unwrap();
    e.dispatch(Command::MeshOpCreate("pmodel.triangulate.item".into()))
        .unwrap();
    let stack = e.scene.item(item).unwrap().mesh_stack.as_ref().unwrap();
    let r = OpRef {
        item,
        op: stack.ops.last().unwrap().id,
    };
    let row = from(index("0"), SelElement::Edge);
    e.dispatch(Command::MeshOpSelOp {
        op: r,
        edit: SelOpEdit::Add(row.clone()),
    })
    .unwrap();
    let version = |e: &Editor| {
        let doc: Value = serde_json::from_slice(&persistence::encode(&e.scene).unwrap()).unwrap();
        doc["version"].as_u64().unwrap()
    };
    assert!(version(&e) < 92, "no tight row, older version");
    e.dispatch(Command::MeshOpSelOp {
        op: r,
        edit: SelOpEdit::Set(0, tight(row)),
    })
    .unwrap();
    assert!(op(&e, r).selection[0].tight);
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 92);
    assert_eq!(persistence::decode(&bytes).unwrap(), e.scene);
    let mut old = doc.clone();
    old["version"] = 91.into();
    let msg = persistence::decode(&serde_json::to_vec(&old).unwrap()).unwrap_err();
    assert!(msg.contains("version 92"), "{msg}");
    e.dispatch(Command::Undo).unwrap();
    assert!(!op(&e, r).selection[0].tight);
}
