//! Room between the nodes of a material graph (NG-311d).
use super::*;
use eframe::egui::{pos2, vec2};

fn drawn(nodes: &[(Pos2, Vec2)]) -> Vec<Pos2> {
    let mut at: Vec<_> = nodes.iter().map(|n| Some(n.0)).collect();
    let sizes: Vec<_> = nodes.iter().map(|n| n.1).collect();
    make_room(&mut at, &sizes);
    at.into_iter().flatten().collect()
}

#[test]
fn nodes_with_room_stay_where_they_were_put() {
    let small = vec2(NODE_W, 66.);
    let nodes = [
        (pos2(0., 0.), small),
        (pos2(NODE_W + 20., 0.), small),
        (pos2(30., 72.), small),
        (pos2(-500., 900.), small),
    ];
    assert_eq!(drawn(&nodes), nodes.map(|n| n.0));
}

/// Sylvain, 2026-12-28: a widened Surface nearly touched the output.
#[test]
fn a_node_grown_wide_leaves_room_before_the_next() {
    let small = vec2(NODE_W, 66.);
    let at = drawn(&[
        (pos2(0., 0.), vec2(285., 170.)),
        (pos2(220., 0.), small),
        (pos2(220., 400.), small),
        (pos2(440., 400.), small),
        (pos2(0., 400.), small),
    ]);
    assert_eq!(at[1].x, 285. + ROOM.x);
    // The column moves as one, and what's after it too.
    assert_eq!(at[2].x, at[1].x);
    assert_eq!(at[3].x - at[2].x, 220.);
    assert_eq!(at[4], pos2(0., 400.));
}

#[test]
fn a_node_grown_tall_pushes_the_ones_under_it_down() {
    let small = vec2(NODE_W, 66.);
    let at = drawn(&[
        (pos2(0., 0.), vec2(NODE_W, 200.)),
        (pos2(0., 120.), small),
        (pos2(0., 240.), small),
        (pos2(220., 120.), small),
    ]);
    assert_eq!(at[1].y, 200. + ROOM.y);
    assert_eq!(at[2].y, at[1].y + 66. + ROOM.y);
    assert_eq!(at[3], pos2(220., 120.));
}

/// What was drawn is what gets saved after a move, so drawing it again
/// must change nothing.
#[test]
fn a_graph_given_room_once_stays_as_drawn() {
    let nodes: Vec<(Pos2, Vec2)> = (0..60)
        .map(|i| {
            let (c, r) = ((i % 8) as f32, (i / 8) as f32);
            let size = vec2(176. + (i * 37 % 150) as f32, 44. + (i * 53 % 190) as f32);
            (pos2(c * 220., r * 120.), size)
        })
        .collect();
    let once = drawn(&nodes);
    let again: Vec<_> = once.iter().zip(&nodes).map(|(p, n)| (*p, n.1)).collect();
    assert_eq!(drawn(&again), once);
    let rects: Vec<_> = again
        .iter()
        .map(|n| Rect::from_min_size(n.0, n.1))
        .collect();
    for (i, a) in rects.iter().enumerate() {
        for b in &rects[i + 1..] {
            assert!(!a.intersects(*b), "{a:?} on {b:?}");
        }
    }
}
