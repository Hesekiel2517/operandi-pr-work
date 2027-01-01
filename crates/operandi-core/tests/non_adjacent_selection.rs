//! Select Non-Adjacent Polygons, as the Select menu's tool and as a Mesh
//! Stack selection row.
use crate::meshop_tidy_selops::grid;
use operandi_core::mesh_stack::Runtime;
use operandi_core::mesh_stack_editor::{OpRef, SelOpEdit};
use operandi_core::meshop_selection::{SelKind, SelOp, resolve};
use operandi_core::meshop_types::SelElement;
use operandi_core::non_adjacent_selection::{NonAdjacentOptions, select};
use operandi_core::select_tools::SelectRequest;
use operandi_core::{Command, Editor, Mesh, Mode, persistence};
use std::collections::BTreeSet;

fn options(number: u32, allow_shared_vertex: bool, seed: u32) -> NonAdjacentOptions {
    NonAdjacentOptions {
        number,
        allow_shared_vertex,
        seed,
        ..Default::default()
    }
}

/// How many points the two polygons have in common; in a grid two is an
/// edge.
fn shared(mesh: &Mesh, a: u32, b: u32) -> usize {
    let ring = |f: u32| {
        mesh.faces[f as usize]
            .vertices
            .iter()
            .collect::<BTreeSet<_>>()
    };
    ring(a).intersection(&ring(b)).count()
}

/// The most points any two of the picks share.
fn most_shared(mesh: &Mesh, picks: &[u32]) -> usize {
    let pairs = picks
        .iter()
        .enumerate()
        .flat_map(|(i, a)| picks[i + 1..].iter().map(move |b| (*a, *b)));
    pairs.map(|(a, b)| shared(mesh, a, b)).max().unwrap_or(0)
}

#[test]
fn picks_never_touch_unless_a_shared_vertex_is_allowed() {
    let mesh = grid(12, 12);
    let mut touched = false;
    for seed in 0..8 {
        // More than fit: every polygon left out touches a picked one.
        let apart = select(&mesh, options(1000, false, seed)).unwrap();
        assert_eq!(most_shared(&mesh, &apart), 0, "seed {seed}");
        for f in (0..144).filter(|f| !apart.contains(f)) {
            assert!(apart.iter().any(|p| shared(&mesh, f, *p) > 0), "{f}");
        }
        let corners = select(&mesh, options(1000, true, seed)).unwrap();
        let most = most_shared(&mesh, &corners);
        assert!(most < 2, "seed {seed}: never a whole edge");
        touched |= most == 1;
        assert!(corners.len() > apart.len(), "seed {seed}");
    }
    assert!(touched, "a shared corner is really allowed");
}

#[test]
fn a_higher_number_keeps_the_picks_before_it() {
    let mesh = grid(12, 12);
    let all = select(&mesh, options(20, false, 3)).unwrap();
    assert_eq!(all.len(), 20);
    for n in 1..20 {
        let fewer = select(&mesh, options(n, false, 3)).unwrap();
        assert_eq!(fewer, all[..n as usize], "{n}");
    }
    assert_ne!(select(&mesh, options(20, false, 4)).unwrap(), all);
}

#[test]
fn percentage_counts_only_when_number_is_zero_and_stays_in_range() {
    let mesh = grid(10, 10);
    let share = |percentage| {
        let share = NonAdjacentOptions {
            percentage,
            ..Default::default()
        };
        select(&mesh, share)
    };
    assert_eq!(share(10.).unwrap().len(), 10);
    assert!(share(0.).unwrap().is_empty());
    for bad in [-1., 100.5, f64::NAN] {
        assert!(share(bad).unwrap_err().contains("between 0 and 100"));
    }
    assert_eq!(select(&mesh, options(3, false, 0)).unwrap().len(), 3);
}

fn editor(mesh: Mesh) -> (Editor, u64) {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let id = e.scene.items[0].id;
    e.scene.item_mut(id).unwrap().mesh = mesh.into();
    e.scene.select_item(Some(id));
    (e, id)
}

#[test]
fn the_tool_selects_in_one_undo_step_and_deselect_takes_the_same_picks_away() {
    let (mut e, _) = editor(grid(6, 6));
    e.scene.selection.mode = Mode::Item;
    let run = |e: &mut Editor, deselect| {
        let options = options(4, false, 1);
        let request = SelectRequest::NonAdjacent { options, deselect };
        e.dispatch(Command::SelectTool(request)).unwrap();
    };
    let steps = e.history.undo.len();
    run(&mut e, false);
    assert_eq!(e.scene.selection.mode, Mode::Polygon);
    assert_eq!(e.scene.selection.faces.len(), 4);
    assert_eq!(e.history.undo.len(), steps + 1);
    e.scene.selection.faces = (0..36).collect::<Vec<u32>>().into();
    run(&mut e, true);
    assert_eq!(e.scene.selection.faces.len(), 32);
}

#[test]
fn the_mesh_stack_row_picks_the_same_and_survives_saving() {
    let kind = SelKind::NonAdjacent {
        number: 5,
        percent: 10.,
        allow_shared_vertex: false,
        seed: 9,
    };
    let mesh = grid(8, 8);
    let row = SelOp::new(kind.clone());
    let mut tool = select(&mesh, options(5, false, 9)).unwrap();
    tool.sort_unstable();
    let picked = resolve(std::slice::from_ref(&row), &mesh, SelElement::Polygon);
    assert_eq!(picked.unwrap().unwrap(), tool);

    let (mut e, id) = editor(mesh);
    e.dispatch(Command::MeshOpCreate("poly.bevel.item".into()))
        .unwrap();
    let stack = e.scene.item(id).unwrap().mesh_stack.as_ref().unwrap();
    let op = OpRef {
        item: id,
        op: stack.ops.last().unwrap().id,
    };
    let edit = SelOpEdit::Add(row);
    e.dispatch(Command::MeshOpSelOp { op, edit }).unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back, e.scene);
    assert!(back.selection_items.items.iter().any(|i| i.kind == kind));
    let shown = |s| Runtime::default().current(s, s.item(id).unwrap()).unwrap();
    // The five picked polygons are bevelled: four new sides each.
    assert_eq!(shown(&back).mesh.faces.len(), 64 + 20);
}
