//! Edge docks (the viewport zones, window_pie.rs in the app): a panel
//! docks on one side of the view area, outside it, and leaves again giving
//! its room back to the panels it took it from, so they are exactly the
//! size they were before.
//!
//! The view area's own frame tree is never split here: the dock is a
//! sibling of the view area's tile (LAY-Q11 keeps side-column kinds out of
//! view-area slots).
use super::*;

impl Layout {
    /// Dock the tab tile `source` on `side` of the view area, taking
    /// `share` (0..1) of the extent the view area had that way.
    pub fn dock_tile_beside_views(
        &mut self,
        source: TileId,
        side: Side,
        share: f32,
    ) -> Result<(), String> {
        let views: Vec<Pane> = panes_of(&self.main)
            .into_iter()
            .filter(|p| p.view_key().is_some())
            .collect();
        self.dock_tile_beside(source, &views, side, share)
    }

    /// Dock the tile `source` (a pane not in the tree yet) on `side` of the
    /// smallest tile of the main window holding every one of `panes` (a
    /// row of tabs counting as one), taking `share` (0..1) of that tile's
    /// extent that way.
    pub fn dock_tile_beside(
        &mut self,
        source: TileId,
        panes: &[Pane],
        side: Side,
        share: f32,
    ) -> Result<(), String> {
        let Some(Tile::Pane(pane)) = self.main.tiles.get(source).cloned() else {
            return Err("No dock source".into());
        };
        gather(&mut self.main, panes);
        let area = smallest_holding(&self.main, panes).ok_or("No view area in the main window")?;
        let area = group_in_split(&mut self.main, area, panes);
        self.dock_tile_at(source, area, side, None)?;
        let tree = &mut self.main;
        let tile = tree.tiles.find_pane(&pane).ok_or("The panel moved")?;
        let parent = tree.tiles.parent_of(tile).ok_or("The panel moved")?;
        // The split may have joined the target's own split of the same
        // direction: every sibling holding one of `panes` is the target's.
        let heirs: Vec<TileId> = siblings_holding(tree, parent, tile, panes);
        if let Some(Tile::Container(egui_tiles::Container::Linear(linear))) =
            tree.tiles.get_mut(parent)
            && !heirs.is_empty()
        {
            let area: f32 = heirs.iter().map(|&h| linear.shares[h]).sum();
            let total = area + linear.shares[tile];
            let share = share.clamp(0.1, 0.9);
            if area > 0. {
                for &h in &heirs {
                    let part = linear.shares[h] / area;
                    linear.shares.set_share(h, total * (1. - share) * part);
                }
            }
            linear.shares.set_share(tile, total * share);
        }
        Ok(())
    }

    /// Take `pane` out of its tree, its room going only to the siblings
    /// in its split that hold one of `heirs` (in proportion to their
    /// sizes), rather than to both neighbours. With no such sibling the
    /// pane simply leaves, as [`Layout::remove`].
    pub fn remove_giving_room_to(&mut self, pane: Pane, heirs: &[Pane]) -> Result<(), String> {
        if let Some(tree) = self.tree_of_mut(pane)
            && let Some(mut tile) = tree.tiles.find_pane(&pane)
        {
            // A tab alone in its row leaves with the row.
            while let Some(parent) = tree.tiles.parent_of(tile)
                && let Some(Tile::Container(egui_tiles::Container::Tabs(tabs))) =
                    tree.tiles.get(parent)
                && tabs.children.len() == 1
            {
                tile = parent;
            }
            if let Some(parent) = tree.tiles.parent_of(tile) {
                let takers = siblings_holding(tree, parent, tile, heirs);
                if let Some(Tile::Container(egui_tiles::Container::Linear(linear))) =
                    tree.tiles.get_mut(parent)
                    && !takers.is_empty()
                {
                    let room = linear.shares[tile];
                    let total: f32 = takers.iter().map(|&t| linear.shares[t]).sum();
                    for &t in &takers {
                        let part = if total > 0. {
                            linear.shares[t] / total
                        } else {
                            1. / takers.len() as f32
                        };
                        let grown = linear.shares[t] + room * part;
                        linear.shares.set_share(t, grown);
                    }
                    linear.shares.set_share(tile, 0.);
                }
            }
        }
        self.remove(pane)
    }

    /// Keep a dock at its previous width after an outer split changes.
    /// At the dock's own split only the view siblings take the difference.
    pub fn set_edge_dock_width(&mut self, pane: Pane, views: &[Pane], outer: f32, width: f32) {
        use egui_tiles::{Container, LinearDir};
        let tree = &mut self.main;
        let Some(tile) = tree.tiles.find_pane(&pane) else {
            return;
        };
        let Some(parent) = tree.tiles.parent_of(tile) else {
            return;
        };
        let Some(parent_width) = laid_width(tree, parent, outer) else {
            return;
        };
        let heirs = siblings_holding(tree, parent, tile, views);
        let Some(Tile::Container(Container::Linear(row))) = tree.tiles.get(parent) else {
            return;
        };
        if row.dir != LinearDir::Horizontal {
            return;
        }
        let visible = row
            .children
            .iter()
            .copied()
            .filter(|&id| tree.tiles.is_visible(id));
        let (count, total) = visible.fold((0usize, 0.), |(n, total), id| {
            (n + 1, total + row.shares[id])
        });
        let available = parent_width - GAP * count.saturating_sub(1) as f32;
        if available <= 0. || width <= 0. {
            return;
        }
        let target = total * width / available;
        let delta = row.shares[tile] - target;
        let heir_total: f32 = heirs.iter().map(|&id| row.shares[id]).sum();
        if heir_total <= 0. || heir_total + delta <= 0. {
            return;
        }
        if let Some(Tile::Container(Container::Linear(row))) = tree.tiles.get_mut(parent) {
            row.shares.set_share(tile, target);
            for heir in heirs {
                let share = row.shares[heir];
                row.shares
                    .set_share(heir, share + delta * share / heir_total);
            }
        }
    }

    /// The next key [`Layout::new_viewport_key`] would hand out.
    pub fn peek_viewport_key(&self) -> u32 {
        self.next_viewport
    }

    /// Never hand out a key below `key` (a layout put back from before
    /// some keys were used keeps them used).
    pub fn reserve_viewport_keys(&mut self, key: u32) {
        self.next_viewport = self.next_viewport.max(key);
    }
}

/// The children of split `parent` other than `tile` that hold one of
/// `panes`.
fn siblings_holding(
    tree: &Tree<Pane>,
    parent: TileId,
    tile: TileId,
    panes: &[Pane],
) -> Vec<TileId> {
    let Some(Tile::Container(egui_tiles::Container::Linear(linear))) = tree.tiles.get(parent)
    else {
        return Vec::new();
    };
    linear
        .children
        .iter()
        .copied()
        .filter(|&c| c != tile && holds_any(tree, c, panes))
        .collect()
}

/// Put `panes` in a split of their own again when they share one with other
/// panels. Side-by-side views lose theirs once the side columns are in the
/// tree: a row in a row is laid out, and saved, as one row. Docking beside
/// that whole row would put the dock at the window's edge.
fn gather(tree: &mut Tree<Pane>, panes: &[Pane]) {
    let Some(area) = smallest_holding(tree, panes) else {
        return;
    };
    let Some(Tile::Container(egui_tiles::Container::Linear(row))) = tree.tiles.get(area) else {
        return;
    };
    let (dir, children) = (row.dir, row.children.clone());
    let holds = |c: &TileId| holds_any(tree, *c, panes);
    let Some(first) = children.iter().position(holds) else {
        return;
    };
    let inside: Vec<TileId> = children.iter().copied().filter(holds).collect();
    // Other panels between them stay between them.
    if inside.len() == children.len() || children[first..first + inside.len()] != inside {
        return;
    }
    let mut own = egui_tiles::Linear::new(dir, inside.clone());
    let mut total = 0.;
    for &child in &inside {
        own.shares.set_share(child, row.shares[child]);
        total += row.shares[child];
    }
    let own = tree.tiles.insert_container(own);
    if let Some(Tile::Container(egui_tiles::Container::Linear(row))) = tree.tiles.get_mut(area) {
        row.children.splice(first..first + inside.len(), [own]);
        row.shares.set_share(own, total);
    }
}

/// The smallest tile holding every one of `panes`; a row of tabs counts
/// as one tile.
fn smallest_holding(tree: &Tree<Pane>, panes: &[Pane]) -> Option<TileId> {
    let tiles: Vec<TileId> = panes
        .iter()
        .filter_map(|p| tree.tiles.find_pane(p))
        .collect();
    let inside = |mut tile: TileId, area: TileId| loop {
        if tile == area {
            return true;
        }
        match tree.tiles.parent_of(tile) {
            Some(parent) => tile = parent,
            None => return false,
        }
    };
    let mut area = *tiles.first()?;
    while !tiles.iter().all(|&t| inside(t, area)) {
        area = tree.tiles.parent_of(area)?;
    }
    if let Some(parent) = tree.tiles.parent_of(area)
        && matches!(
            tree.tiles.get(parent),
            Some(Tile::Container(egui_tiles::Container::Tabs(_)))
        )
    {
        area = parent;
    }
    Some(area)
}

/// The tile to dock at when `panes` stand in split `area`. Views split side
/// by side join the window's own row of columns, so `area` can hold the
/// side columns too: then the children from the first to the last one with
/// one of `panes` get a split of their own, at the same sizes.
fn group_in_split(tree: &mut Tree<Pane>, area: TileId, panes: &[Pane]) -> TileId {
    use egui_tiles::{Container, Linear};
    let Some(Tile::Container(Container::Linear(row))) = tree.tiles.get(area) else {
        return area;
    };
    let holds = |&c: &TileId| holds_any(tree, c, panes);
    let (Some(first), Some(last)) = (
        row.children.iter().position(holds),
        row.children.iter().rposition(holds),
    ) else {
        return area;
    };
    if last == first || last - first + 1 == row.children.len() {
        return area;
    }
    let mut inner = Linear::new(row.dir, row.children[first..=last].to_vec());
    let mut room = 0.;
    for &child in &inner.children {
        room += row.shares[child];
    }
    for child in inner.children.clone() {
        inner.shares.set_share(child, row.shares[child]);
    }
    let group = tree.tiles.insert_container(inner);
    if let Some(Tile::Container(Container::Linear(row))) = tree.tiles.get_mut(area) {
        row.children.splice(first..=last, [group]);
        row.shares.set_share(group, room);
    }
    group
}

fn holds_any(tree: &Tree<Pane>, tile: TileId, panes: &[Pane]) -> bool {
    match tree.tiles.get(tile) {
        Some(Tile::Pane(p)) => panes.contains(p),
        Some(Tile::Container(c)) => c.children().any(|&t| holds_any(tree, t, panes)),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two views split `dir` beside an Items column, as the main window
    /// holds them once the side columns are in the tree.
    fn views_and_items(dir: egui_tiles::LinearDir) -> (Layout, TileId) {
        let mut layout = Layout::single_viewport();
        let mut tiles = Tiles::default();
        let v0 = tiles.insert_pane(Pane::Viewport(0));
        let v1 = tiles.insert_pane(Pane::Viewport(1));
        let views = tiles.insert_container(egui_tiles::Linear::new(dir, vec![v0, v1]));
        let items = tiles.insert_pane(Pane::Items);
        let root = tiles.insert_horizontal_tile(vec![views, items]);
        layout.main = Tree::new("views-and-side", root, tiles);
        layout.next_viewport = 2;
        (layout, views)
    }

    /// How much of the main window's width and height view `key` gets.
    fn extent(layout: &Layout, key: u32) -> [f32; 2] {
        let tree = &layout.main;
        let mut tile = tree.tiles.find_pane(&Pane::Viewport(key)).unwrap();
        let mut out = [1., 1.];
        while let Some(parent) = tree.tiles.parent_of(tile) {
            if let Some(Tile::Container(egui_tiles::Container::Linear(linear))) =
                tree.tiles.get(parent)
            {
                let total: f32 = linear.children.iter().map(|&c| linear.shares[c]).sum();
                let axis = usize::from(linear.dir == egui_tiles::LinearDir::Vertical);
                out[axis] *= linear.shares[tile] / total;
            }
            tile = parent;
        }
        out
    }

    fn share_of(layout: &Layout, tile: TileId) -> f32 {
        let tree = &layout.main;
        let parent = tree.tiles.parent_of(tile).unwrap();
        let Some(Tile::Container(egui_tiles::Container::Linear(linear))) = tree.tiles.get(parent)
        else {
            panic!("not in a split");
        };
        let total: f32 = linear.children.iter().map(|&c| linear.shares[c]).sum();
        linear.shares[tile] / total
    }

    /// The UV layout as a file has it: both views in one row with the side
    /// columns. A dock goes beside the views, not at the window's edge.
    #[test]
    fn a_dock_goes_beside_views_that_share_a_row_with_other_panels() {
        for side in [Side::Left, Side::Right, Side::Bottom] {
            let mut layout = Layout::single_viewport();
            let mut tiles = Tiles::default();
            let panes = [
                Pane::Toolbox,
                Pane::Viewport(0),
                Pane::Viewport(1),
                Pane::Items,
            ];
            let row = panes.map(|pane| tiles.insert_pane(pane));
            let [tools, _, _, items] = row;
            let root = tiles.insert_horizontal_tile(row.to_vec());
            if let Some(Tile::Container(egui_tiles::Container::Linear(l))) = tiles.get_mut(root) {
                for (tile, share) in row.into_iter().zip([0.2, 0.3, 0.3, 0.2]) {
                    l.shares.set_share(tile, share);
                }
            }
            layout.main = Tree::new("one-row", root, tiles);
            layout.next_viewport = 2;
            let (pane, source) = layout.new_dock_tab(Slot::new("Mesh Stack"));
            layout.dock_tile_beside_views(source, side, 0.5).unwrap();
            layout.validate().unwrap();
            let same = |a: f32, b: f32| assert!((a - b).abs() < 1e-5, "{side:?}: {a} {b}");
            same(share_of(&layout, tools), 0.2);
            same(share_of(&layout, items), 0.2);
            let halved = usize::from(side == Side::Bottom);
            same(
                extent(&layout, 0)[halved],
                if halved == 0 { 0.15 } else { 0.5 },
            );
            let ends = |layout: &Layout| match layout.main.tiles.get(root) {
                Some(Tile::Container(c)) => {
                    let row: Vec<TileId> = c.children().copied().collect();
                    (row[0], row[row.len() - 1])
                }
                _ => panic!("the row is gone"),
            };
            assert_eq!(ends(&layout), (tools, items), "{side:?}");
            layout
                .remove_giving_room_to(pane, &[Pane::Viewport(0), Pane::Viewport(1)])
                .unwrap();
            same(share_of(&layout, tools), 0.2);
            assert_eq!(ends(&layout), (tools, items), "{side:?}");
        }
    }

    #[test]
    fn a_dock_on_each_side_leaves_the_views_exactly_as_they_were() {
        use egui_tiles::LinearDir::{Horizontal, Vertical};
        for dir in [Horizontal, Vertical] {
            for side in [Side::Left, Side::Right, Side::Bottom] {
                let (mut layout, _) = views_and_items(dir);
                let before = [extent(&layout, 0), extent(&layout, 1)];
                let (pane, source) = layout.new_dock_tab(Slot::new("Mesh Stack"));
                layout.dock_tile_beside_views(source, side, 0.25).unwrap();
                layout.validate().unwrap();
                // The dock took a quarter of the views' room that way.
                let axis = usize::from(side == Side::Bottom);
                let stacked = (dir == Vertical) == (axis == 1);
                let room = |e: [[f32; 2]; 2]| {
                    if stacked {
                        e[0][axis] + e[1][axis]
                    } else {
                        e[0][axis]
                    }
                };
                let now = room([extent(&layout, 0), extent(&layout, 1)]);
                let was = room(before);
                assert!(
                    (now / was - 0.75).abs() < 1e-4,
                    "{dir:?} {side:?}: {now} of {was}"
                );
                layout
                    .remove_giving_room_to(pane, &[Pane::Viewport(0), Pane::Viewport(1)])
                    .unwrap();
                layout.validate().unwrap();
                for key in [0, 1] {
                    let e = extent(&layout, key);
                    let b = before[key as usize];
                    assert!(
                        (e[0] - b[0]).abs() < 1e-5 && (e[1] - b[1]).abs() < 1e-5,
                        "{dir:?} {side:?}: view {key} {e:?} != {b:?}"
                    );
                }
            }
        }
    }

    /// The panes under `tile`, left to right and top to bottom.
    fn across(tree: &Tree<Pane>, tile: TileId) -> Vec<Pane> {
        match tree.tiles.get(tile) {
            Some(Tile::Pane(pane)) => vec![*pane],
            Some(Tile::Container(c)) => c.children().flat_map(|&t| across(tree, t)).collect(),
            None => Vec::new(),
        }
    }

    /// Views split side by side join the row of the side columns. A dock
    /// still stands beside the views, not at the window's edge.
    #[test]
    fn a_dock_stands_beside_views_that_share_the_columns_row() {
        for side in [Side::Left, Side::Right, Side::Bottom] {
            let mut layout = Layout::single_viewport();
            let mut tiles = Tiles::default();
            let row = [
                Pane::Toolbox,
                Pane::Viewport(0),
                Pane::Viewport(1),
                Pane::Items,
            ]
            .map(|p| tiles.insert_pane(p));
            let mut linear =
                egui_tiles::Linear::new(egui_tiles::LinearDir::Horizontal, row.to_vec());
            for (tile, share) in row.into_iter().zip([1., 4., 2., 1.]) {
                linear.shares.set_share(tile, share);
            }
            let root = tiles.insert_container(linear);
            layout.main = Tree::new("joined-row", root, tiles);
            layout.next_viewport = 2;
            let width = |layout: &Layout, pane: Pane| {
                let tree = &layout.main;
                let mut tile = tree.tiles.find_pane(&pane).unwrap();
                let mut out = 1.;
                while let Some(parent) = tree.tiles.parent_of(tile) {
                    if let Some(Tile::Container(egui_tiles::Container::Linear(l))) =
                        tree.tiles.get(parent)
                        && l.dir == egui_tiles::LinearDir::Horizontal
                    {
                        out *= share_of(layout, tile);
                    }
                    tile = parent;
                }
                out
            };
            let (pane, source) = layout.new_dock_tab(Slot::new("Mesh Stack"));
            layout.dock_tile_beside_views(source, side, 0.25).unwrap();
            layout.validate().unwrap();
            let v0 = Pane::Viewport(0);
            let v1 = Pane::Viewport(1);
            let order = across(&layout.main, root);
            let expected = match side {
                Side::Left => [Pane::Toolbox, pane, v0, v1, Pane::Items],
                _ => [Pane::Toolbox, v0, v1, pane, Pane::Items],
            };
            assert_eq!(order, expected, "{side:?}");
            // The side columns keep their width, and the views 2 to 1.
            for column in [Pane::Toolbox, Pane::Items] {
                assert!((width(&layout, column) - 0.125).abs() < 1e-4, "{side:?}");
            }
            let (a, b) = (width(&layout, v0), width(&layout, v1));
            assert!((a / b - 2.).abs() < 1e-3, "{side:?}: {a} {b}");
            let views = if side == Side::Bottom { 0.75 } else { 0.5625 };
            assert!((a + b - views).abs() < 1e-4, "{side:?}: {a} {b}");
        }
    }

    #[test]
    fn a_left_dock_takes_its_share_of_the_view_area_only() {
        let (mut layout, views) = views_and_items(egui_tiles::LinearDir::Vertical);
        let items = layout.main.tiles.find_pane(&Pane::Items).unwrap();
        let items_before = share_of(&layout, items);
        let (pane, source) = layout.new_dock_tab(Slot::new("Mesh Stack"));
        layout
            .dock_tile_beside_views(source, Side::Left, 0.25)
            .unwrap();
        let dock = layout.main.tiles.find_pane(&pane).unwrap();
        let (d, v) = (share_of(&layout, dock), share_of(&layout, views));
        assert!((d / (d + v) - 0.25).abs() < 1e-4);
        assert!((share_of(&layout, items) - items_before).abs() < 1e-5);
    }

    #[test]
    fn keys_reserved_after_a_put_back_layout_stay_used() {
        let (mut layout, _) = views_and_items(egui_tiles::LinearDir::Vertical);
        layout.reserve_viewport_keys(7);
        assert_eq!(layout.new_viewport_key(), 7);
        layout.reserve_viewport_keys(3);
        assert_eq!(layout.peek_viewport_key(), 8);
    }
}
