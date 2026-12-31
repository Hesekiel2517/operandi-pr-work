//! What a click, a lasso or a mode key changed in the selection, as lines
//! that select the same again (UIC-224, MAC-12b). The recorder compares the
//! selection with how it last saw it, so every way of selecting is covered.
//! MGP-31: the reference's own line for a click can't be replayed.
use operandi_core::select_element::{self, layer_of, write_numbers};
use operandi_core::{Mode, Scene, Selection};

/// A longer line than this is no use in a macro.
const LONGEST: usize = 200_000;

const TYPES: [Mode; 3] = [Mode::Vertex, Mode::Edge, Mode::Polygon];

/// The lines from `was` to the scene's selection now. `None` when no line
/// can say it: a tag mode, components picked on a Mesh Stack's result,
/// single UV copies, an Instancer's copies, Center and Pivot mode.
pub(crate) fn lines(was: &Selection, scene: &Scene) -> Option<Vec<String>> {
    let now = &scene.selection;
    let mut plain = now.clone();
    plain.tag = was.tag.clone();
    plain.on_stack = was.on_stack.clone();
    plain.uv_copies = was.uv_copies.clone();
    plain.uv_edge_picks = was.uv_edge_picks.clone();
    plain.instance_copies = was.instance_copies.clone();
    if plain != *now {
        return None;
    }
    let mut out = Vec::new();
    if now.mode != was.mode {
        out.push(mode_line(now.mode)?.to_owned());
    }
    let items = |s: &Selection| -> Vec<u64> { s.also.iter().copied().chain(s.item).collect() };
    let (had, has) = (items(was), items(now));
    if had != has {
        item_lines(&had, &has, &mut out);
    }
    for kind in TYPES {
        component_lines(kind, was, scene, had != has, &mut out)?;
    }
    (out.iter().map(String::len).sum::<usize>() <= LONGEST).then_some(out)
}

fn mode_line(mode: Mode) -> Option<&'static str> {
    match mode {
        Mode::Vertex => Some("Vertices"),
        Mode::Edge => Some("Edges"),
        Mode::Polygon => Some("Polygons"),
        Mode::Item => Some("Items"),
        _ => None,
    }
}

/// The item selection in the order it was picked, the active item last.
fn item_lines(had: &[u64], has: &[u64], out: &mut Vec<String>) {
    let add = |id: &u64| format!("select.item item:{id} mode:add");
    match has.strip_prefix(had).filter(|_| !had.is_empty()) {
        Some(new) => out.extend(new.iter().map(add)),
        None => match has.split_first() {
            None => out.push("select.item".into()),
            Some((first, rest)) => {
                out.push(format!("select.item item:{first} mode:set"));
                out.extend(rest.iter().map(add));
            }
        },
    }
}

fn component_lines(
    kind: Mode,
    was: &Selection,
    scene: &Scene,
    items_changed: bool,
    out: &mut Vec<String>,
) -> Option<()> {
    let now = &scene.selection;
    let meshes = scene.active_meshes();
    let same = |&id: &u64| match kind {
        Mode::Vertex => was.vertices_of(id) == now.vertices_of(id),
        Mode::Edge => was.edges_of(id) == now.edges_of(id),
        _ => was.faces_of(id) == now.faces_of(id),
    };
    if meshes.iter().all(same) {
        return Some(());
    }
    let mut had = Vec::new();
    let mut has = Vec::new();
    for &id in &meshes {
        // A mesh that changed meanwhile may lack an edge it had.
        had.push(numbers(kind, was, scene, id).unwrap_or_default());
        has.push(numbers(kind, now, scene, id)?);
    }
    // With nothing selected before, a click means "this one", not "this one
    // too".
    let grew = had.iter().zip(&has).all(|(had, has)| has.starts_with(had));
    let adds = !items_changed && grew && had.iter().any(|had| !had.is_empty());
    let mut how = if adds { "add" } else { "set" };
    for ((&id, had), has) in meshes.iter().zip(&had).zip(&has) {
        let picked = if adds { &has[had.len()..] } else { &has[..] };
        if !picked.is_empty() {
            out.push(line(scene, id, kind, how, picked)?);
            how = "add";
        }
    }
    if how == "set" {
        out.push(line(scene, *meshes.first()?, kind, how, &[])?);
    }
    Some(())
}

/// The numbers of what `selection` holds of this kind on mesh `id`, in the
/// order it was picked.
fn numbers(kind: Mode, selection: &Selection, scene: &Scene, id: u64) -> Option<Vec<u32>> {
    match kind {
        Mode::Vertex => Some(selection.vertices_of(id).to_vec()),
        Mode::Edge => {
            let edges = scene.item(id)?.mesh.edges();
            let number = |e: &(u32, u32)| edges.binary_search(e).ok().map(|n| n as u32);
            selection.edges_of(id).iter().map(number).collect()
        }
        _ => Some(selection.faces_of(id).to_vec()),
    }
}

fn line(scene: &Scene, id: u64, kind: Mode, how: &str, numbers: &[u32]) -> Option<String> {
    let layer = layer_of(&scene.items, id)?;
    let word = match kind {
        Mode::Vertex => "vertex",
        Mode::Edge => "edge",
        _ => "polygon",
    };
    Some(match numbers {
        [one] if kind == Mode::Edge => {
            let (a, b) = *scene.item(id)?.mesh.edges().get(*one as usize)?;
            format!("select.element {layer} {word} {how} {a} {b}")
        }
        [one] => format!("select.element {layer} {word} {how} {one}"),
        _ => format!(
            "{} layer:{layer} type:{word} mode:{how} numbers:{{{}}}",
            select_element::MANY,
            write_numbers(numbers)
        ),
    })
}
