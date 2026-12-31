## What's new

- A view's **▾** can show any panel in the view's place, such as
  **Properties**, the **Schematic** or a kit's panel, under **All Panels**.
  Split a view first to have both. The row of icons stays along its top,
  so one click brings the **3D View** back.

## Build log

- UIC-193, LAY-73: `operandi.panel.kind` takes any registered panel (branch
  any-panel-in-a-view), which answers most of LAY-Q11.
  `window_layout/view_panels.rs`: the panel is a dock tab marked
  `viewArea` in its slot settings, with the side column's tab it came
  from (`home`), so it goes back there after a restart too.
- Tests: `view_panels_tests.rs`.
- Not built: a panel in a view that has its own window, splitting a
  panel's own place, and the Timeline in a view.
