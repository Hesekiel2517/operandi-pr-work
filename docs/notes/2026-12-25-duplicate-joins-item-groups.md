## What's new

- **Duplicate** and **Instance** put the copy in every item group its source is
  in.

## Build log

- keKit port gap 22, rule KC-30 (branch duplicate-joins-item-groups).
  `Scene::join_groups_of` in `scene_items/item_groups.rs`, called by Duplicate
  (`many_items.rs`) and Instance (`duplicate_items.rs`).
- Test: `copies_join_their_sources_groups`. Not hand-checked.
