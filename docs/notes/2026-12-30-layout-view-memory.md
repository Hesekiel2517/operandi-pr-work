## What's new

- Turning a view or resizing the window no longer counts as changing a
  layout. Each layout still remembers how you left its views, but the
  layouts that come with Operandi now keep getting our improvements until
  you really rearrange one (move, add or resize a panel, or set its keys).

## Build log

- LAY-41, LSW-63 (layout fix 4, 2026-12-30; branch layout-view-memory). A
  shipped layout's views (camera, display, Items filter) are remembered in
  `layout-views.json`, apart from the arrangement. `Entry::remember` makes a
  user copy only for another arrangement and marks it `own_arrangement`.
  Copies without the mark come from older builds and stay as they are.
- Resizing the window also made copies: the tool bar and the panels'
  minimums are in points, so their shares of the window change. Shares that
  only followed the window are remembered with the views.
- Views remembered for an arrangement the shipped layout no longer has are
  left out.
- Tests: `layout_memory_tests.rs`.
