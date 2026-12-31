## What's new

- The **World** and **Local** buttons now work on polygons, edges and points too. Both turn and scale from the item's own center. **Local** moves each separate piece along its own directions: a polygon's longer side, its shorter side and the way it faces.

## Build log

- Component modes of the World and Local buttons, from WORLD-LOCAL.md
  (WLT-30..46). The Local button has its own context now,
  `ActionContext::LOCAL_AXIS`, beside `WORLD_AXIS`; Local in the Action Center
  menu is unchanged.
- `own_clusters`: each piece keeps the frame it would have alone, where the
  menu's Local relates them to the first piece (AFS-12). Rotate turns about
  those axes, not the world's (WLT-42).
- `action center local axis` and the bridge's `local_axis` name it.
- Ours and open: `docs/questions/world-local.md`.
- Tests: `tests/world_local_parts.rs`.
