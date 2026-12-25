## What's new

- **Viewport Properties > Visibility** has a **Displacements** switch under
  **Performance**. Off, materials don't move the surface in that view, which
  keeps heavy scenes quick. Renders don't change.
- **Viewport Properties** opens tall enough to show a tab's last row.
- Scripts can bookmark a work plane on polygons and go back to it:
  `operandi.workPlane.addBookmark`, `useBookmark`, `renameBookmark` and
  `removeBookmark`. The plane follows the polygons when they move.

## Build log

- Grid settings spec v2, GS-42 to 42c and GS-45; builds on
  grid-work-plane-settings. `transforms/workplane_bookmarks.rs`.
- A bookmark is a name on polygons, stored with the polygon sets under a
  reserved prefix and kept out of every set list. LWO and LXO files don't
  carry them; the export report says so.
- Use on a name no selected mesh has changes nothing and says so (GS-42c).
- `panel::content_height` left out the spacing after each bar and row, so a
  long tab came up short; `every_tab_opens_showing_its_last_row`.
- No panel rows for bookmarks, Align to Screen, Lock Plane to Origin, Show
  Pivots, Show Centers, Use Shader Tree or Use Texture yet: see
  `docs/questions/work-plane-bookmarks.md`.
- Tests: `tests/workplane_bookmarks.rs`,
  `displacements_off_leaves_the_surface_where_it_is`,
  `displacements_starts_on_above_mesh_smoothing`. Not checked by hand on a Mac.
