## What's new

- **Bend++** shades the mesh where the current ring acts, strongest at the ring and fading toward its neighbours. **View > Show Falloffs** hides it.

## Build log

- Bend++ ring shading (Jason, 2026-12-30), on #2963 and #2962.
  `editor/bend_ring_reach.rs` works out the weights: the rings' own blend with
  the current ring at 1 and the others at 0. `viewport/bend_ring_shading.rs`
  keeps them and hands them to the falloff shading. The active mesh only, as
  a falloff's. Tests: `the_current_ring_reaches_to_its_neighbours`,
  `the_current_ring_shades_its_reach`.
