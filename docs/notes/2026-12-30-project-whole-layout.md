## What's new

- **File > Project Presets > Save Layout to Project** saves the whole layout:
  the views, the panels around and inside them, and folded sides. It used to
  carry little more than the side columns' tabs.

## Build log

- LAY-71 (layout fix 5, 2026-12-30; branch project-whole-layout).
  `workspaces/layout.json` is the layout's own file plus the entries older
  builds read, so they still load what they always did from it.
- Load Project Layout puts it on the open layout, as before. That one keeps
  its name, its place, its star, and its own keys when the shared layout has
  none. Reset Layout still goes back to the shipped arrangement.
- A file without a `frame` is from an older build and loads as it did. A
  damaged file, or one from a newer build, changes nothing.
- Tests: `layout_memory_tests.rs`.
