//! The choice channels' words follow each choice's own `ALL` order, so a
//! keyed choice (stored as its index) and a script word name the same
//! setting.
use super::*;

#[test]
fn choice_words_follow_each_choice_list() {
    let words = |all: &[&str]| all.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    let method: Vec<String> = SolverMethod::ALL.iter().map(|m| m.word().into()).collect();
    assert_eq!(words(METHOD_WORDS), method);
    let compute: Vec<String> = SolverCompute::ALL.iter().map(|m| m.word().into()).collect();
    assert_eq!(words(COMPUTE_WORDS), compute);
    let kind: Vec<String> = ForceType::ALL.iter().map(|m| m.word().into()).collect();
    assert_eq!(words(FORCE_TYPE_WORDS), kind);
    let falloff: Vec<String> = FalloffKind::ALL.iter().map(|m| m.word().into()).collect();
    assert_eq!(words(FALLOFF_WORDS), falloff);
    let curve: Vec<String> = FalloffCurve::ALL.iter().map(|m| m.word().into()).collect();
    assert_eq!(words(CURVE_WORDS), curve);
}

#[test]
fn channel_names_are_unique_and_prefixed() {
    let mut names: Vec<&str> = SOLVER.iter().chain(FORCE).map(|c| c.name).collect();
    assert!(SOLVER.iter().all(|c| c.name.starts_with("solver")));
    assert!(FORCE.iter().all(|c| c.name.starts_with("force")));
    let count = names.len();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), count);
}
