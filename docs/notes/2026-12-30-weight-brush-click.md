## What's new

- One click with a weight brush (**Paint**, **Smooth**, **Scale Down**,
  **Erase**, **Set Value**) now changes the points under it. Before, it did
  nothing until you dragged. **Mask Paint** does the same.

## Build log

- `Stroke::press` lays a dab for the Vertex Map Tools; sculpting dab
  brushes still wait one spacing (SF-03, SF-04). #2981, branch
  weight-brush-click. `sculpting/sculpt.rs`; tests `a_click_with_*` in
  `sculpt_ui_tests.rs`. Not hand-checked.
