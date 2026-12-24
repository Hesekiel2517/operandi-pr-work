//! Hidden-limits sweep A1: the undo history counts the mesh data its steps
//! keep, so edits of a big mesh trim old steps instead of filling memory.
use glam::DVec3;
use operandi_core::*;

/// A flat grid of `n` x `n` quads as the only mesh, in Polygon mode.
fn grid(n: u32) -> Editor {
    grid_with(n, false)
}

/// `grid`, with a normal per corner when `normals` is set.
fn grid_with(n: u32, normals: bool) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let mut mesh = Mesh::default();
    for y in 0..=n {
        for x in 0..=n {
            mesh.vertices.push(DVec3::new(x as f64, 0., y as f64));
        }
    }
    let row = n + 1;
    let faces: Vec<Face> = (0..n)
        .flat_map(|y| (0..n).map(move |x| (x, y)))
        .map(|(x, y)| Face {
            vertices: vec![
                y * row + x,
                y * row + x + 1,
                (y + 1) * row + x + 1,
                (y + 1) * row + x,
            ],
            uv: None,
            material: "Default".into(),
            smooth: false,
            part: None,
            material_label: None,
        })
        .collect();
    mesh.faces = faces.into();
    if normals {
        let rows = (0..n * n).map(|_| NormalRow::filled(4, DVec3::Y)).collect();
        mesh.attributes
            .corner_normals
            .insert("Imported Normals".into(), rows);
    }
    e.scene.active_mut().unwrap().mesh = MeshSlot::new(mesh);
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e.history.undo.clear();
    e
}

#[test]
fn undo_history_counts_mesh_data_and_trims_to_its_budget() {
    let mut e = grid(100); // 10,000 polygons, about a MB per changed copy
    e.dispatch(Command::FlipPolygons).unwrap();
    let one_step = e.undo_memory_bytes();
    assert!(
        one_step > 10_000 * std::mem::size_of::<Face>(),
        "a step that replaced the polygons is charged for them: {one_step}"
    );
    e.history.undo_memory_budget = Some(one_step * 5 + one_step / 2);
    for _ in 0..20 {
        e.dispatch(Command::FlipPolygons).unwrap();
    }
    assert!(
        e.history.undo.len() < 10,
        "old steps were trimmed: {}",
        e.history.undo.len()
    );
    assert!(
        e.history.undo.len() >= 4,
        "but not more than needed: {}",
        e.history.undo.len()
    );
    assert!(e.undo_memory_bytes() <= e.history.undo_memory_budget.unwrap());
    // The kept steps still undo.
    let n = e.history.undo.len();
    for _ in 0..n {
        e.dispatch(Command::Undo).unwrap();
    }
    assert!(e.history.undo.is_empty());
}

#[test]
fn shared_data_is_counted_once() {
    // Item edits that leave the mesh alone keep sharing it: the history
    // then holds almost nothing beyond the scene.
    let mut e = grid(100);
    for k in 0..10 {
        e.dispatch(Command::Rename(format!("Grid {k}"))).unwrap();
    }
    assert!(e.history.undo.len() >= 10);
    assert!(
        e.undo_memory_bytes() < 1 << 20,
        "renames share the mesh: {}",
        e.undo_memory_bytes()
    );
}

#[test]
fn free_memory_caps_the_history() {
    let mut e = grid(100);
    e.dispatch(Command::FlipPolygons).unwrap();
    let one_step = e.undo_memory_bytes();
    // Little memory free: the history may take half of what it and the
    // free memory add up to, keeping at least the newest step.
    e.free_memory = FreeMemory(Some(|| 1));
    for _ in 0..10 {
        e.dispatch(Command::FlipPolygons).unwrap();
    }
    assert!(
        e.history.undo.len() <= 2,
        "{} steps of {one_step} bytes",
        e.history.undo.len()
    );
}

/// An edit of the mesh's attributes alone: a new weight map, every point
/// set.
fn new_weight_map(k: usize) -> Command {
    Command::NewWeightMap {
        name: format!("Weight {k}"),
        value: Some(0.5),
    }
}

#[test]
fn corner_normals_are_charged() {
    // Huge-scene B3: a step that rewrites the normals keeps its own copy
    // of them, and is charged for it, not for an empty attributes box.
    let rows = 10_000;
    let mut plain = grid_with(100, false);
    plain.dispatch(new_weight_map(0)).unwrap();
    let mut normals = grid_with(100, true);
    normals.dispatch(new_weight_map(0)).unwrap();
    let extra = normals.undo_memory_bytes() - plain.undo_memory_bytes();
    assert!(
        extra >= rows * std::mem::size_of::<NormalRow>(),
        "the normal rows are counted: {extra} extra bytes"
    );
}

/// Resident memory of this process, in bytes (Linux only).
fn resident_bytes() -> usize {
    let statm = std::fs::read_to_string("/proc/self/statm").unwrap();
    let pages: usize = statm.split_whitespace().nth(1).unwrap().parse().unwrap();
    pages * 4096
}

/// Huge-scene B3 probe: after 20 edits of a normals-heavy mesh, the
/// reported undo bytes against how much the process really grew. Linux
/// only, alone:
/// `cargo test --release --workspace -- undo_bytes_match_growth --ignored --nocapture --test-threads=1`.
#[test]
#[ignore = "memory probe"]
fn undo_bytes_match_growth() {
    let mut e = grid_with(300, true);
    e.history.undo_memory_budget = Some(usize::MAX);
    e.dispatch(new_weight_map(0)).unwrap();
    let before = resident_bytes();
    let reported_before = e.undo_memory_bytes();
    for k in 1..=20 {
        e.dispatch(new_weight_map(k)).unwrap();
    }
    let grew = resident_bytes() - before;
    let reported = e.undo_memory_bytes() - reported_before;
    println!(
        "B3 20 edits: process grew {:.1} MB, undo reports {:.1} MB ({:.0}%)",
        grew as f64 / 1e6,
        reported as f64 / 1e6,
        reported as f64 * 100. / grew as f64
    );
}

/// The shader tree, the materials and the image list are shared by the
/// copies every command and undo step makes, until one of them changes.
#[test]
fn commands_and_undo_steps_share_the_shading() {
    let mut e = grid(4);
    e.scene
        .materials
        .insert("Paint".into(), Material::default());
    e.scene.images.push(backdrop::SceneImage {
        id: 1,
        name: "Wood".into(),
        path: "wood.png".into(),
        width: 1,
        height: 1,
        colorspace: Default::default(),
    });
    let before = e.scene.clone();
    let shares = |a: &Scene, b: &Scene| {
        Shared::same(&a.shader_tree, &b.shader_tree)
            && Shared::same(&a.materials, &b.materials)
            && Shared::same(&a.images, &b.images)
    };
    e.dispatch(Command::FlipPolygons).unwrap();
    assert!(shares(&before, &e.scene), "a mesh edit copies no shading");
    let step = e.history.undo.last().unwrap();
    assert!(shares(&step.before, &step.after));

    // A change goes into the changed scene only.
    e.scene.materials.remove("Paint");
    assert!(before.materials.contains_key("Paint"));
    e.scene.shader_tree.nodes.clear();
    assert!(before.shader_tree.is_default());
}
