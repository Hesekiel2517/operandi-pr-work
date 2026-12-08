# `geometry/`: the mesh and its storage (core)

The base area: the `Mesh` (points, polygons, maps, tags), its derived
topology, compact storage for big meshes, and copy-on-write sharing.
Everything else in core builds on this. It should depend on as little as
possible.

## Start here

- `mesh.rs`: `Mesh`, points and polygons, and `MAX_MESH_ELEMENTS`
  (100 million points or polygons).
- `polygon_kind.rs`: what a polygon is (face, subdivision cage, curve,
  patch).
- `component_modes.rs`: vertex, edge, polygon, item modes.
- `mesh_attributes.rs`: sparse authored attributes (missing entries stay
  missing, never zero).
- `normal_rows.rs`: compact vertex normal maps (`NormalRow`, 12 bytes a
  corner, no heap block for a triangle or quad) and `CornerRow`, the trait
  the corner-map helpers share.
- `topology_cache.rs`: the per-topology memo of `edges`, `edge_counts` and
  `validate`. Drag frames depend on it.
- `shared.rs`: copy-on-write sharing of big payloads between undo steps,
  live-tool bases and instances.
- `packed_mesh.rs`, `mesh_pack.rs`, `mesh_slot.rs`: compact storage of big
  meshes, in memory and in scene files. `packed_mesh/builder.rs`
  (`PackedBuilder`) builds a packed mesh directly, for importers.
- `slice_cut.rs`: the shared cutting engine of the Slice tools.
- `heat_geodesic.rs`, `fxhash.rs`, `topology.rs`: helpers.

## Testing

`tests/packed_mesh.rs`, `mesh_slot.rs`, `shared_payloads.rs`,
`mesh_size_limit.rs`, `heat_geodesic.rs`, `one_point_polygon.rs`,
`no_keyholes.rs`.

## Gotchas

- **No keyhole polygons.** A polygon never repeats a point. Don't add code
  that makes, accepts or special-cases keyholes; importers convert
  them on the way in (`split_keyholes`).
- **Fast drags.** Don't build whole-mesh maps per frame. Put new
  topology-only results in `topology_cache.rs` instead of recomputing
  them, and prefer flag arrays (`Mesh::used_points`) to sets.
- Keep this area at the bottom: it shouldn't reach up into tools. The
  remaining upward link is the Solid Sketch data a mesh carries.

## See also

[DATA_MODEL.md](../../../../docs/DATA_MODEL.md) "Meshes".
