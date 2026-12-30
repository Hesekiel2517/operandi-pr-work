## What's new

- **Keep Copies in Place** on the **Instancer** tab: turn it on, and the copies stay where they are when you move or turn their prototype's center. Off (the start), they move against it, as before.

## Build log

- Instancer copies and a prototype center edit (REPC-Q01, answered by CMC-02 to CMC-06; branch replicator-prototype-center). The default is unchanged and now tested against CMC-02 to CMC-04. `Replicator::keep_copies_in_place` (off) lets `duplication/replica_center.rs` `keep_copies`, called from `center_pivot.rs` `keep_geometry`, store `Replicator::center_offsets`, the last factor of each copy's offset in `replicator.rs` `place`, so renders, exports and Freeze Instancer read the same copies; `set_replicator` drops them when it is off, and presets and duplicated Stitch items renumber them (`renumber_centers`). New saved data: `scene-features/replica_centers.feature`. Known gap: Use Source Transforms on with the option off still shifts copies when the center moves (CMC-06). Tests `tests/replica_center.rs`, `keep_copies_in_place_is_off_until_clicked`. Not hand-checked.
