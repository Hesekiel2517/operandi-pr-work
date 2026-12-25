//! Matching and ranking. Every typed word must be in the name (or, for a
//! command, its tab; for an item, its type). A word at the start of the
//! name counts most, then one at the start of a word inside it.
use operandi_core::Scene;
use operandi_core::shader_tree::{NodeId, NodeKind, TagMask, TagType};

/// A word at the very start, at the start of a later word, in the middle
/// of one, or only in the tab's name: lower is better.
const AT_START: usize = 0;
const AT_WORD: usize = 1;
const INSIDE: usize = 3;
const IN_PLACE_NAME: usize = 5;

/// The typed text as lower-case words.
pub(super) fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

/// How well a match at byte `at` of `text` counts.
fn rank(text: &str, at: usize) -> usize {
    match text.as_bytes()[..at].last() {
        None => AT_START,
        Some(b) if b.is_ascii_alphanumeric() => INSIDE,
        Some(_) => AT_WORD,
    }
}

/// A command's score for `words`, lower first; `None` when it doesn't
/// match. A shorter name wins a tie.
pub(super) fn command_score(name: &str, place: &str, words: &[String]) -> Option<(usize, usize)> {
    let (name, place) = (name.to_lowercase(), place.to_lowercase());
    let mut score = 0;
    for word in words {
        score += match name.find(word.as_str()) {
            Some(at) => rank(&name, at),
            None if place.contains(word.as_str()) => IN_PLACE_NAME,
            None => return None,
        };
    }
    Some((score, name.len()))
}

/// Up to `max` of `all` (each its searched text) that match, best first
/// and in list order within a score, and how many match in all.
pub(super) fn best<'a>(
    all: impl Iterator<Item = &'a str>,
    words: &[String],
    max: usize,
) -> (usize, Vec<usize>) {
    let mut by_score: Vec<Vec<usize>> = vec![Vec::new(); words.len() * INSIDE + 1];
    let mut count = 0;
    'all: for (i, text) in all.enumerate() {
        let mut score = 0;
        for word in words {
            match text.find(word.as_str()) {
                Some(at) => score += rank(text, at),
                None => continue 'all,
            }
        }
        count += 1;
        if by_score[score].len() < max {
            by_score[score].push(i);
        }
    }
    (count, by_score.into_iter().flatten().take(max).collect())
}

/// The parts of `name` the typed words matched, as byte ranges in order.
/// Empty when lower case has other lengths (some non-Latin letters).
pub(super) fn matched(name: &str, words: &[String]) -> Vec<std::ops::Range<usize>> {
    let lower = name.to_lowercase();
    if lower.len() != name.len() {
        return Vec::new();
    }
    let mut found: Vec<_> = words
        .iter()
        .filter_map(|w| lower.find(w.as_str()).map(|at| at..at + w.len()))
        .filter(|r| name.is_char_boundary(r.start) && name.is_char_boundary(r.end))
        .collect();
    found.sort_by_key(|r| r.start);
    let mut out: Vec<std::ops::Range<usize>> = Vec::new();
    for r in found {
        match out.last_mut() {
            Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
            _ => out.push(r),
        }
    }
    out
}

/// The scene's names ready to search. Building it is one pass over the
/// items, so it is made when Find opens and again only after an edit.
#[derive(Default)]
pub(super) struct SceneIndex {
    pub revision: Option<u64>,
    /// Item id, and its name and type in lower case.
    pub items: Vec<(u64, String)>,
    /// A material's row in the Shader Tree, its name, and that in lower
    /// case.
    pub materials: Vec<(NodeId, String, String)>,
}

impl SceneIndex {
    pub(super) fn of(scene: &Scene, revision: u64) -> SceneIndex {
        let listed = scene.items.iter().filter(|i| i.in_item_list());
        let items = listed
            .map(|i| {
                let kind = crate::render::item_icons::type_name(i);
                (i.id, format!("{} {kind}", i.name).to_lowercase())
            })
            .collect();
        SceneIndex {
            revision: Some(revision),
            items,
            materials: materials(scene),
        }
    }
}

/// The scene's materials: each material tag's group under the tag's name,
/// each node material, and a material layer outside any such group.
fn materials(scene: &Scene) -> Vec<(NodeId, String, String)> {
    let tree = &scene.shader_tree;
    let tag = |kind: &NodeKind| match kind {
        NodeKind::Group(g) if g.tag_type == TagType::Material => match &g.tag {
            TagMask::Name(name) => Some(name.clone()),
            _ => None,
        },
        _ => None,
    };
    let in_group = |parent: Option<NodeId>| {
        parent
            .and_then(|p| tree.get(p))
            .is_some_and(|p| tag(&p.kind).is_some())
    };
    tree.nodes
        .iter()
        .filter_map(|n| {
            let name = match &n.kind {
                NodeKind::NodeMaterial(_) => n.name.clone(),
                NodeKind::Material(_) if !in_group(n.parent) => n.name.clone(),
                kind => tag(kind)?,
            };
            let lower = name.to_lowercase();
            Some((n.id, name, lower))
        })
        .collect()
}
