//! Selecting on a Mesh Stack's geometry (BEHAVIOR-MESHOP-SELECTIONS
//! MSS-30..33, MSS-40..43; mesh_stack_selection.rs): picks number the
//! stack's result at the selected row, remember that row and its counts,
//! clear when the stack below changes, and feed a new op's Select by Index.
use operandi_core::evaluate::Purpose;
use operandi_core::mesh_stack::MeshOp;
use operandi_core::mesh_stack_editor::{IndexEdit, OpRef, OpRow};
use operandi_core::mesh_stack_selection::{CLEARED_NOTE, OTHER_LEVEL_NOTE, StackLevel};
use operandi_core::meshop_selection::SelKind;
use operandi_core::{Command, Component, Editor};

const CUBE: &str = "prim.cube.item";
const TRI: &str = "pmodel.triangulate.item";

/// A mesh with a Cube op (6 quads) and a Triangulate on the whole mesh
/// (12 triangles); the Triangulate row is selected.
fn cube_and_triangles() -> (Editor, OpRef, OpRef) {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let id = e.scene.items.last().unwrap().id;
    let cube = add(&mut e, id, CUBE);
    let tri = add(&mut e, id, TRI);
    (e, cube, tri)
}
fn add(e: &mut Editor, item: u64, type_id: &str) -> OpRef {
    e.scene.select_item(Some(item));
    e.dispatch(Command::MeshOpCreate(type_id.into())).unwrap();
    let row = e.meshop_row.unwrap();
    OpRef {
        item,
        op: row.op.unwrap(),
    }
}
fn row(e: &mut Editor, r: Option<OpRef>) {
    e.dispatch(Command::MeshOpSelect(r.map(|r| OpRow {
        item: r.item,
        op: Some(r.op),
    })))
    .unwrap();
}
fn pick(e: &mut Editor, item: u64, face: u32, replace: bool) -> Result<(), String> {
    e.dispatch(Command::Select {
        item,
        hit: Component::Polygon(face),
        replace,
        remove: false,
    })
}
fn op(e: &Editor, r: OpRef) -> &MeshOp {
    let s = e.scene.item(r.item).unwrap().mesh_stack.as_ref().unwrap();
    &s.ops[s.index_of(r.op).unwrap()]
}
/// The op's bottom Select by Index numbers and the count they were made on.
fn index_of(e: &Editor, r: OpRef) -> Option<(String, Option<u32>)> {
    op(e, r)
        .selection
        .iter()
        .find_map(|l| match l.view(&e.scene.selection_items)?.kind {
            SelKind::Index { index, made_on } => Some((index, made_on)),
            _ => None,
        })
}
fn shown(e: &Editor, item: u64) -> (usize, Vec<u32>) {
    let s = e.evaluated(Purpose::Display { base_edit: None });
    (
        s.item(item).unwrap().mesh.faces.len(),
        s.selection.faces.to_vec(),
    )
}

/// MSS-30/31: with an op row selected, a pick numbers that row's result
/// (polygon 9 exists only on the triangulated result), and the viewport
/// draws and picks that geometry with the selection on it. The Base
/// Mesh's own selection stays empty (SAFE-06).
#[test]
fn picks_number_the_result_at_the_selected_row() {
    let (mut e, _, tri) = cube_and_triangles();
    pick(&mut e, tri.item, 9, true).unwrap();
    let s = e.scene.selection.on_stack.as_deref().unwrap();
    assert_eq!(s.level, StackLevel::Op(tri.op));
    assert_eq!(s.faces, vec![9]);
    assert!(e.scene.selection.faces.is_empty());
    assert_eq!(shown(&e, tri.item), (12, vec![9]));
    let pick_scene = e.evaluated(Purpose::Pick);
    assert_eq!(pick_scene.item(tri.item).unwrap().mesh.faces.len(), 12);
    // Item mode picks the document's mesh, as before.
    e.dispatch(Command::Mode(operandi_core::Mode::Item))
        .unwrap();
    let base = e.scene.item(tri.item).unwrap().mesh.faces.len();
    assert_eq!(
        e.evaluated(Purpose::Pick)
            .item(tri.item)
            .unwrap()
            .mesh
            .faces
            .len(),
        base
    );
}

/// MSS-31/32: selecting a lower row shows that row's geometry; the
/// selection made higher up is remembered with its row, hidden there and
/// shown again back at its row.
#[test]
fn a_selection_is_remembered_with_its_row() {
    let (mut e, cube, tri) = cube_and_triangles();
    pick(&mut e, tri.item, 9, true).unwrap();
    row(&mut e, Some(cube));
    assert_eq!(shown(&e, tri.item), (6, vec![]));
    assert!(e.scene.selection.on_stack.is_some());
    // No row: the whole stack, which is the Triangulate's result too, but
    // another row.
    row(&mut e, None);
    assert_eq!(shown(&e, tri.item), (12, vec![]));
    row(&mut e, Some(tri));
    assert_eq!(shown(&e, tri.item), (12, vec![9]));
    // A fresh pick at another row replaces it.
    row(&mut e, Some(cube));
    pick(&mut e, tri.item, 2, false).unwrap();
    let s = e.scene.selection.on_stack.as_deref().unwrap();
    assert_eq!(
        (s.level, s.faces.to_vec()),
        (StackLevel::Op(cube.op), vec![2])
    );
}

/// MSS-32: a change below the selection's row that changes its counts
/// clears it, with the one-line note.
#[test]
fn a_changed_count_below_clears_with_a_note() {
    let (mut e, _, tri) = cube_and_triangles();
    pick(&mut e, tri.item, 9, true).unwrap();
    e.dispatch(Command::MeshOpEnable { op: tri, on: false })
        .unwrap();
    assert!(e.scene.selection.on_stack.is_none());
    assert_eq!(e.stack_selection_note.as_deref(), Some(CLEARED_NOTE));
}

/// MSS-32: an op added above the selection's row leaves it alone.
#[test]
fn a_change_above_keeps_it() {
    let (mut e, cube, tri) = cube_and_triangles();
    row(&mut e, Some(cube));
    pick(&mut e, tri.item, 1, true).unwrap();
    row(&mut e, Some(tri));
    e.dispatch(Command::MeshOpEnable { op: tri, on: false })
        .unwrap();
    assert!(e.scene.selection.on_stack.is_some());
    assert!(e.stack_selection_note.is_none());
}

/// Picks are undoable like any selection.
#[test]
fn undo_and_redo_carry_it() {
    let (mut e, _, tri) = cube_and_triangles();
    pick(&mut e, tri.item, 9, true).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.selection.on_stack.is_none());
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(shown(&e, tri.item).1, vec![9]);
    e.dispatch(Command::ClearSelection).unwrap();
    assert!(e.scene.selection.on_stack.is_none());
}

/// MSS-40..42: a new op takes the selection made at its input as its
/// Select by Index, numbered on that geometry, and the selection clears.
#[test]
fn a_new_op_captures_the_selection_at_its_input() {
    let (mut e, _, tri) = cube_and_triangles();
    pick(&mut e, tri.item, 0, true).unwrap();
    pick(&mut e, tri.item, 11, false).unwrap();
    let top = add(&mut e, tri.item, TRI);
    assert_eq!(index_of(&e, top), Some(("0,11".into(), Some(12))));
    assert!(e.scene.selection.on_stack.is_none());
    assert!(e.stack_selection_note.is_none());
}

/// MSS-41: made at another row than the new op's input, nothing is
/// captured and the status line says why.
#[test]
fn a_selection_from_another_row_is_not_captured() {
    let (mut e, cube, tri) = cube_and_triangles();
    row(&mut e, None);
    pick(&mut e, tri.item, 9, true).unwrap();
    row(&mut e, Some(cube));
    let middle = add(&mut e, tri.item, TRI);
    assert_eq!(index_of(&e, middle), None);
    assert_eq!(e.stack_selection_note.as_deref(), Some(OTHER_LEVEL_NOTE));
}

/// MSS-43: Set reads the selection made at the op's input (the row below
/// it), while the op's own row is selected.
#[test]
fn set_reads_the_selection_at_the_op_input() {
    let (mut e, cube, tri) = cube_and_triangles();
    row(&mut e, Some(cube));
    pick(&mut e, tri.item, 3, true).unwrap();
    row(&mut e, Some(tri));
    e.dispatch(Command::MeshOpIndex {
        op: tri,
        edit: IndexEdit::Set,
    })
    .unwrap();
    assert_eq!(index_of(&e, tri), Some(("3".into(), Some(6))));
    // Picked on the op's own result instead: refused, with how to fix it.
    pick(&mut e, tri.item, 5, true).unwrap();
    let err = e
        .dispatch(Command::MeshOpIndex {
            op: tri,
            edit: IndexEdit::Set,
        })
        .unwrap_err();
    assert!(err.contains("another row"), "{err}");
}

/// MSS-33: Edit Base Mesh keeps its own selection on the Base Mesh, and
/// direct tools never run on the stack's result.
#[test]
fn base_mesh_selection_stays_separate() {
    let (mut e, _, tri) = cube_and_triangles();
    pick(&mut e, tri.item, 9, true).unwrap();
    let base_before = e.scene.item(tri.item).unwrap().mesh.clone();
    assert!(e.dispatch(Command::Triple).is_err());
    assert_eq!(e.scene.item(tri.item).unwrap().mesh, base_before);
    e.dispatch(Command::MeshOpEditBase {
        item: tri.item,
        on: true,
    })
    .unwrap();
    assert!(e.stack_level(tri.item).is_none());
    // Picks there go to the Base Mesh's own selection (a Cube op's Base
    // Mesh is empty, so there is nothing to pick); the stack's selection
    // is untouched.
    let _ = pick(&mut e, tri.item, 9, true);
    assert!(e.scene.selection.faces.iter().all(|&f| f != 9));
    assert_eq!(
        e.scene.selection.on_stack.as_deref().unwrap().faces,
        vec![9]
    );
    e.dispatch(Command::MeshOpEditBase {
        item: tri.item,
        on: false,
    })
    .unwrap();
    assert!(e.scene.selection.on_stack.is_some());
}

/// MSS-30: Use Selection Set picks on the shown result, where the picks
/// are, and leaves the Base Mesh's own selection alone.
#[test]
fn a_selection_set_picks_on_the_result() {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let item = e.scene.items.last().unwrap().id;
    e.scene.item_mut(item).unwrap().mesh = crate::mesh_stack_tools::cube().into();
    e.scene.select_item(Some(item));
    e.dispatch(Command::Mode(operandi_core::Mode::Polygon))
        .unwrap();
    e.dispatch(Command::ClearSelection).unwrap();
    pick(&mut e, item, 2, true).unwrap();
    e.dispatch(Command::AssignSelectionSet("top".into()))
        .unwrap();
    e.dispatch(Command::ClearSelection).unwrap();
    // Keeps every polygon and its sets.
    add(&mut e, item, "pmodel.invertPolys.item");
    e.dispatch(Command::Mode(operandi_core::Mode::Polygon))
        .unwrap();
    e.dispatch(Command::UseSelectionSet {
        name: "top".into(),
        mode: operandi_core::UseSetMode::Replace,
    })
    .unwrap();
    assert_eq!(shown(&e, item).1, vec![2]);
    assert!(e.scene.selection.faces.is_empty());
    assert_eq!(e.picked_count(), 1);
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.selection.on_stack.is_none());
}

/// MSS-30/33: what is picked on a mesh is read on the result, at the
/// current row only, and on the Base Mesh in Edit Base Mesh.
#[test]
fn picked_components_follow_the_shown_geometry() {
    let (mut e, cube, tri) = cube_and_triangles();
    pick(&mut e, tri.item, 9, true).unwrap();
    assert_eq!(e.picked_components(tri.item).faces, vec![9]);
    row(&mut e, Some(cube));
    assert!(e.picked_components(tri.item).is_empty());
    assert_eq!(e.picked_count(), 0);
    // The Base Mesh's own selection doesn't show on the result.
    e.scene.selection.faces = vec![0].into();
    assert_eq!(e.picked_count(), 0);
    e.dispatch(Command::MeshOpEditBase {
        item: tri.item,
        on: true,
    })
    .unwrap();
    assert_eq!(e.picked_count(), 1);
}
