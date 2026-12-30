## What's new

- **Timeline** stays with its layout. Opening it in **Animate** no longer
  leaves it on screen when you go back to **Model**, and each layout
  remembers whether you had it open and how high it was.
- **Animate** shows every mesh shaded, not only the selected ones, so an image
  sequence on a plane plays without selecting the plane. **Model** still draws
  unselected meshes in wireframe.

## Build log

- UIC-195, UIC-198, UIC-199 (reported by a kit author, 2026-12-30; branch
  layout-timeline). The strip was one app-wide switch that Animate's open
  command turned on. `Live` and `WindowLayout` now hold a `TimelineState`; the
  file only when it differs from what the open command shows.
  Tests: `uic195_…` and `uic199_…timeline` in `layouts_tests.rs`.
- Shaded Animate: Jason's pick, 2026-12-30. A layout file's
  `shade_every_mesh` goes into its built-in viewport presets
  (`fit_to_preferences`), so picking or resetting a preset in Animate keeps it.
  A saved **Default for 3D Viewport** still wins. Tests:
  `animate_shades_every_mesh`, `an_older_animate_shades_every_mesh_at_launch`.
