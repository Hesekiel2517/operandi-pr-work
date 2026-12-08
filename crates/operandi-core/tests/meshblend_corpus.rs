//! MeshBlend test corpus (operandi-core `meshblend::corpus`, once the B0
//! spike): every listed case has a scene, and the sharp union the corpus
//! checks build on is closed, leaves bad sources out with a reason, and
//! doesn't depend on source order.
use operandi_core::meshblend::corpus::{
    self,
    sharp::{self, Role, Source},
};
use operandi_core::meshblend::{check, strips};

fn scene(name: &str) -> corpus::Scene {
    corpus::all()
        .into_iter()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("no corpus scene {name}"))
}

#[test]
fn corpus_has_a_scene_for_every_listed_case() {
    let all = corpus::all();
    assert!(all.len() >= 25, "{} scenes", all.len());
    for name in corpus::PICTURED {
        scene(name);
    }
}

#[test]
fn sharp_union_of_two_cubes_is_closed_and_one_shell() {
    let s = scene("two-cubes");
    let sharp = sharp::build(&s.sources, 1).unwrap();
    let r = check::st10(&sharp.mesh(), s.width, None);
    assert!(r.passes(), "{:?}", r.failures());
    assert_eq!(r.shells, 1);
}

#[test]
fn open_primary_is_left_out_with_a_reason() {
    // BLD-C15 / SB-70: the open box is named and the other still builds.
    let s = scene("open-primary");
    let sharp = sharp::build(&s.sources, 1).unwrap();
    assert!(
        sharp
            .notes
            .iter()
            .any(|n| n.contains("A has") && n.contains("open edges")),
        "{:?}",
        sharp.notes
    );
    assert!(!sharp.tris.is_empty());
}

#[test]
fn identical_subtract_is_exactly_empty() {
    // BLD-C17 / SB-73.
    let s = scene("identical");
    let sharp = sharp::build(&s.sources, 1).unwrap();
    assert!(sharp.tris.is_empty());
    assert!(sharp.notes.iter().any(|n| n.contains("empty")));
}

#[test]
fn intersect_trim_that_misses_leaves_the_primary_whole() {
    // BLD-C23 / SB-14.
    let s = scene("intersect-miss");
    let sharp = sharp::build(&s.sources, 1).unwrap();
    assert!(!sharp.tris.is_empty());
    assert!(sharp.notes.iter().any(|n| n.contains("doesn't reach")));
}

#[test]
fn results_do_not_depend_on_source_order() {
    // BLD-C24 / ST-09: the same sources listed the other way round give
    // bit-identical sharp results and strips.
    let s = scene("two-cubes");
    let mut flipped: Vec<Source> = s.sources.clone();
    flipped.reverse();
    let a = sharp::build(&s.sources, 1).unwrap();
    let b = sharp::build(&flipped, 1).unwrap();
    assert_eq!(check::fingerprint(&a.mesh()), check::fingerprint(&b.mesh()));
    let da = strips::build(&a.joined(), 0.1, 100., 2);
    let db = strips::build(&b.joined(), 0.1, 100., 2);
    assert_eq!(check::fingerprint(&da.mesh), check::fingerprint(&db.mesh));
}

#[test]
fn trims_follow_their_listed_primary_after_reordering() {
    // A Subtractive Trim names its Primary by list index; reordering must
    // keep the relationship (ST-09 canonical order).
    let s = scene("subtract");
    let flipped = vec![
        Source {
            role: Role::Subtract(vec![1]),
            ..s.sources[1].clone()
        },
        s.sources[0].clone(),
    ];
    let a = sharp::build(&s.sources, 1).unwrap();
    let b = sharp::build(&flipped, 1).unwrap();
    assert_eq!(check::fingerprint(&a.mesh()), check::fingerprint(&b.mesh()));
}
