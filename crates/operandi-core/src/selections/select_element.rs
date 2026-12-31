//! `select.element` picks one point, edge or polygon by number
//! (SPEC-MACRO-GAPS section 2, MGP-20..27); `operandi.select.elements`
//! picks many at once. Macros record what a click or a lasso selected as
//! these lines.
use crate::command_args::choice;
use crate::{Command, Component, Editor, Item, Mesh, Mode, Result};
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::hash::Hash;

pub const MANY: &str = "operandi.select.elements";
/// More numbers than any mesh Operandi opens has elements.
const MOST: usize = 1 << 28;
const TYPES: &[&str] = &["vertex", "polygon", "edge"];
const MODES: &[&str] = &["set", "add", "remove", "toggle"];

/// The registry's handler. A mesh or a number that doesn't exist is no
/// error: the line does nothing (MGP-20, MGP-25).
pub fn run(e: &mut Editor, name: &str, a: &Map<String, Value>) -> Result<Option<Command>> {
    if name == MANY {
        return select_many(e, a);
    }
    let kind = pick(name, a, "type", TYPES)?;
    let how = pick(name, a, "mode", MODES)?;
    let layer = number(name, a, "layer")?.ok_or("Give layer: the mesh's number, from 1")?;
    let index = number(name, a, "index")?.ok_or("Give index: the element's number, from 0")?;
    let second = number(name, a, "index2")?;
    // Only for one side of a UV seam, which isn't built yet (MGP-27).
    number(name, a, "index3")?;
    e.require_idle()?;
    let Some((item, mesh)) = mesh_at(e, layer) else {
        return Ok(None);
    };
    let Some(component) = component(mesh, TYPES[kind], index, second) else {
        return Ok(None);
    };
    let before = e.scene.clone();
    let remove = match MODES[how] {
        "remove" => true,
        "toggle" => is_selected(e, item, component),
        _ => false,
    };
    let replace = MODES[how] == "set";
    e.scene
        .select_active_component(item, component, replace, remove);
    if e.scene != before {
        e.record_selection("Selection".into(), before);
        e.revision = e.revision.wrapping_add(1);
    }
    Ok(None)
}

/// `operandi.select.elements`: `select.element` for a list of numbers, as
/// one step. No numbers with `set` clears the type.
fn select_many(e: &mut Editor, a: &Map<String, Value>) -> Result<Option<Command>> {
    let kind = TYPES[pick(MANY, a, "type", TYPES)?];
    let how = MODES[pick(MANY, a, "mode", MODES)?];
    let layer = number(MANY, a, "layer")?.ok_or("Give layer: the mesh's number, from 1")?;
    let numbers = match a.get("numbers") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::String(text)) => read_numbers(text)?,
        Some(Value::Number(n)) => read_numbers(&n.to_string())?,
        Some(_) => return Err(format!("{MANY}: numbers are written like 0-5 8 12")),
    };
    e.require_idle()?;
    let Some((item, mesh)) = mesh_at(e, layer) else {
        return Ok(None);
    };
    let edges = if kind == "edge" {
        mesh.edges()
    } else {
        Vec::new()
    };
    let (points, polygons) = (mesh.vertices.len(), mesh.faces.len());
    let before = e.scene.clone();
    let selection = &mut e.scene;
    if how == "set" {
        selection.clear_active_components(match kind {
            "vertex" => Mode::Vertex,
            "edge" => Mode::Edge,
            _ => Mode::Polygon,
        });
    }
    let mut own = selection.selection.take_components(item);
    match kind {
        "vertex" => change(&mut own.vertices, how, of_mesh(&numbers, points)),
        "edge" => {
            let picked = numbers.iter().filter_map(|&n| edges.get(n as usize));
            change(&mut own.edges, how, picked.copied());
        }
        _ => change(&mut own.faces, how, of_mesh(&numbers, polygons)),
    }
    selection.selection.put_components(item, own);
    if e.scene != before {
        e.record_selection("Selection".into(), before);
        e.revision = e.revision.wrapping_add(1);
    }
    Ok(None)
}

fn of_mesh(numbers: &[u32], len: usize) -> impl Iterator<Item = u32> {
    numbers.iter().copied().filter(move |&n| (n as usize) < len)
}

fn change<T: Copy + Eq + Hash>(list: &mut Vec<T>, how: &str, numbers: impl Iterator<Item = T>) {
    let had: HashSet<T> = list.iter().copied().collect();
    let mut seen = HashSet::new();
    let given: Vec<T> = numbers.filter(|n| seen.insert(*n)).collect();
    if matches!(how, "remove" | "toggle") {
        list.retain(|n| !seen.contains(n));
    }
    if how != "remove" {
        list.extend(given.into_iter().filter(|n| !had.contains(n)));
    }
}

/// `0-5 8 12` as numbers.
fn read_numbers(text: &str) -> Result<Vec<u32>> {
    let wrong = |word: &str| format!("{MANY}: numbers are written like 0-5 8 12, not {word}");
    let mut out = Vec::new();
    for word in text.split_whitespace() {
        let (from, to) = word.split_once('-').unwrap_or((word, word));
        let from: u32 = from.parse().map_err(|_| wrong(word))?;
        let to: u32 = to.parse().map_err(|_| wrong(word))?;
        if to < from || out.len() + (to - from) as usize >= MOST {
            return Err(wrong(word));
        }
        out.extend(from..=to);
    }
    Ok(out)
}

/// `numbers` in their order, runs as `0-5`.
pub fn write_numbers(numbers: &[u32]) -> String {
    let runs = numbers.chunk_by(|a, b| a.checked_add(1) == Some(*b));
    let words = runs.map(|run| match run {
        [one] => one.to_string(),
        [first, .., last] => format!("{first}-{last}"),
        [] => String::new(),
    });
    words.collect::<Vec<_>>().join(" ")
}

/// The mesh with this number, counted from 1 in the order the meshes were
/// made, wherever they stand in the Items list. It has to be selected as an
/// item (MGP-20).
fn mesh_at(e: &Editor, layer: i64) -> Option<(u64, &Mesh)> {
    let place = usize::try_from(layer).ok()?.checked_sub(1)?;
    let id = *meshes_as_made(&e.scene.items).get(place)?;
    let item = e.scene.item(id)?;
    let active = e.scene.active_meshes().contains(&item.id);
    active.then_some((item.id, &item.mesh))
}

/// The number `select.element` knows `item` by.
pub fn layer_of(items: &[Item], item: u64) -> Option<usize> {
    let place = meshes_as_made(items).binary_search(&item).ok()?;
    Some(place + 1)
}

/// Ids only ever grow, so their order is the order of making.
fn meshes_as_made(items: &[Item]) -> Vec<u64> {
    let mut ids: Vec<u64> = { items.iter() }
        .filter(|i| i.is_mesh())
        .map(|i| i.id)
        .collect();
    ids.sort_unstable();
    ids
}

fn component(mesh: &Mesh, kind: &str, index: i64, second: Option<i64>) -> Option<Component> {
    let within = |n: i64, len: usize| u32::try_from(n).ok().filter(|&n| (n as usize) < len);
    match (kind, second) {
        ("vertex", _) => within(index, mesh.vertices.len()).map(Component::Vertex),
        ("polygon", _) => within(index, mesh.faces.len()).map(Component::Polygon),
        // MGP-24: two points, or the edge's own number.
        (_, Some(second)) => {
            let points = mesh.vertices.len();
            let (a, b) = (within(index, points)?, within(second, points)?);
            let edge = (a.min(b), a.max(b));
            mesh.edges().binary_search(&edge).ok()?;
            Some(Component::Edge(edge.0, edge.1))
        }
        (_, None) => {
            let edges = mesh.edges();
            let (a, b) = *edges.get(usize::try_from(index).ok()?)?;
            Some(Component::Edge(a, b))
        }
    }
}

fn is_selected(e: &Editor, item: u64, component: Component) -> bool {
    let selection = &e.scene.selection;
    match component {
        Component::Vertex(v) => selection.vertices_of(item).contains(&v),
        Component::Edge(a, b) => selection.edges_of(item).contains(&(a, b)),
        Component::Polygon(f) => selection.faces_of(item).contains(&f),
        Component::Item => false,
    }
}

/// A word or its number. An unknown word is an error here, though the
/// reference takes it for the first one or for `add` (MGP-22, MGP-23).
fn pick(name: &str, a: &Map<String, Value>, key: &str, words: &[&str]) -> Result<usize> {
    let given = match a.get(key) {
        Some(Value::String(word)) => word.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => return Err(format!("{name}: give {key}: {}", words.join(", "))),
    };
    choice(key, &given, words)
}

fn number(name: &str, a: &Map<String, Value>, key: &str) -> Result<Option<i64>> {
    let whole = |v: &Value| match v {
        Value::String(text) => text.trim().parse().ok(),
        other => other
            .as_i64()
            .or_else(|| other.as_f64().filter(|f| f.fract() == 0.).map(|f| f as i64)),
    };
    match a.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => whole(v)
            .map(Some)
            .ok_or_else(|| format!("{name}: {key} must be a whole number")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_written_as_runs_and_read_back_in_order() {
        let numbers = [4, 5, 6, 2, 9, 8];
        assert_eq!(write_numbers(&numbers), "4-6 2 9 8");
        assert_eq!(read_numbers("4-6 2 9 8").unwrap(), numbers);
        assert_eq!(read_numbers("").unwrap(), [0; 0]);
        for wrong in ["5-2", "a", "-3", "1,2", "0-4294967295"] {
            assert!(read_numbers(wrong).is_err(), "{wrong}");
        }
    }
}
