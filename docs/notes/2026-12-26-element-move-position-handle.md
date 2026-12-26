## What's new

- **Element Move** has **Position X**, **Y** and **Z**: type exactly how far the
  element you just dragged should end up from where it was.
- Click an element with **Element Move** to get a handle on it, with arrows,
  circles and a middle box. **Center Handle** hides the box.

## Build log

- Position and the handle (EMV-31..37, EMV-61, branch
  element-move-position-handle, on top of element-move-selection-limits). The
  held element is the tool's last step (`Editor::held_element`,
  `transform_repeat.rs`), so typing and handle drags go on from the same grab.
  Handle: `viewport/element_handle.rs`. Tests: `element_handle_tests.rs`.
  Open: EMV-Q09..Q12 in `docs/questions/element-move.md`. Not hand-checked.
