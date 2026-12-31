//! A wire that would close a loop is named before it is made (NG-185).
use super::*;
use crate::rig::Piece;

/// Item 1's Scale Y into Math 10, which drives `out`.
fn math(out: Option<(u64, &str)>) -> Piece {
    let mut p = Piece::new(10, "mod.math", out.map_or(0, |o| o.0), vec![]);
    p.names.insert("in.A".into(), "1:scl.Y".into());
    if let Some((_, channel)) = out {
        p.names.insert("driven".into(), channel.into());
    }
    p
}

fn link(id: u64, from: (u64, &str), to: (u64, &str)) -> Piece {
    let mut p = Piece::new(id, "link", to.0, vec![from.0]);
    p.names.insert("driver".into(), from.1.into());
    p.names.insert("driven".into(), to.1.into());
    p
}

fn scene(pieces: Vec<Piece>) -> Scene {
    let mut s = Scene::default();
    s.animation.rig.pieces = pieces;
    s
}

#[test]
fn a_modifier_back_into_the_channel_it_reads_is_a_loop() {
    let s = scene(vec![math(None)]);
    assert!(!inputs(&s.animation.rig.pieces[0]).is_empty(), "A is wired");
    let why = refusal(&s, ("piece:10", "out"), ("item:1", "scl.Y")).unwrap();
    assert!(why.starts_with("This would make a loop through "), "{why}");
    assert!(why.contains("scl.Y"), "{why}");
}

#[test]
fn another_channel_of_the_same_item_is_no_loop() {
    let s = scene(vec![math(None)]);
    assert_eq!(refusal(&s, ("piece:10", "out"), ("item:1", "pos.X")), None);
}

#[test]
fn a_loop_through_a_link_names_both_channels_and_not_the_link() {
    let s = scene(vec![
        math(Some((2, "pos.X"))),
        link(11, (2, "pos.X"), (3, "pos.X")),
    ]);
    let why = refusal(&s, ("item:3", "pos.X"), ("item:1", "scl.Y")).unwrap();
    assert_eq!(why.matches(", ").count(), 3, "{why}");
    assert!(why.ends_with("item 3 pos.X"), "{why}");
}

#[test]
fn a_whole_vectors_wire_loops_when_one_of_its_parts_does() {
    let s = scene(vec![link(11, (2, "pos.Y"), (3, "pos.Y"))]);
    let why = refusal(&s, ("item:3", "pos"), ("item:2", "pos")).unwrap();
    assert!(why.contains("pos.Y"), "{why}");
    assert_eq!(refusal(&s, ("item:2", "pos"), ("item:3", "pos")), None);
    assert_eq!(refusal(&s, ("item:3", "pos"), ("item:2", "rot")), None);
}

#[test]
fn a_piece_that_is_off_closes_no_loop() {
    let mut p = math(None);
    p.values.insert("enable".into(), 0.);
    let s = scene(vec![p]);
    if s.animation.rig.pieces[0].flag("enable") {
        panic!("the piece is still on");
    }
    assert_eq!(refusal(&s, ("piece:10", "out"), ("item:1", "scl.Y")), None);
}
