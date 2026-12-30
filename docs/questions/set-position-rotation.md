# Set Position and Set Rotation

Rules: SET.md (SET-01..14), measured on items 2026-12-30.

- **SET-Q01 (open).** Whether Local on a center or a pivot writes the value,
  as it does on items (SET-03), or adds it. Not measured; Center and Pivot
  mode still add it (`center_pivot_edit.rs`), and a center's World rotation
  still turns Z first where items and pivots turn X first (SET-05).
- **SET-Q02 (answered, SET-10..13).** The window opens at 0 and Local, and
  keeps its last numbers only while the same items stay selected.
- **SET-Q03 (open).** World Position on an item with a moved pivot. Unchanged.
