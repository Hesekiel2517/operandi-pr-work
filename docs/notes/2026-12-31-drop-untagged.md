## What's new

- **Dragging a material onto a mesh with no material yet** works again
  instead of stopping with "Invalid shader tree layer name". Its polygons get
  a new material named after the one you dropped.

## Build log

- A material dropped on untagged polygons gives them a new tag named after
  the material, as a mixed list does (PB-110, PB1-Q02; #3055, branch
  drop-untagged). They used to count as sharing the tag "", which can't name
  a group. Tagging is one pass, so a large mesh doesn't stall
  (`preset.rs` `shared_tag`, `tag_faces`). Tests:
  `pb_110_a_material_dropped_on_untagged_polygons_tags_them_after_it`,
  `pb_110_tagging_many_polygons_takes_one_pass`. Not hand-checked.
