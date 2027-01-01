## What's new

- **Macros** record what you select: clicks, lassos, the selection mode and
  the items you pick. A replay selects the same points, edges or polygons by
  number.

## Build log

- Selections in macros (#2778; UIC-224, MAC-12b, MGP-20..39, branch
  macro-selection). `selections/select_element.rs` in core has
  `select.element` and `operandi.select.elements`; `macro_selection.rs` in
  the app writes the lines. Tests: `macro_selection_tests`,
  `select_element_picks_by_number`.
- Not built: picks in Materials mode, on a Mesh Stack's result, of single UV
  points and of an Instancer's copies (stopping names them as Selection).
