# Smoothing groups

Rules: SMOOTHING-GROUPS.md (SMG-01..51), measured 2026-12-30.

- **SMG-Q01 (answered 2026-12-30, SMG-35).** With the polygon tag selection
  mode on and its type set to Smoothing Group, a click compares the whole
  label: AB picks only AB. Not measured: Shift and Ctrl+click. Ours add and
  remove, as for the other tag types.
- **SMG-Q02 (answered 2026-12-30, SMG-34).** For Expand Selection by
  Smoothing Group a polygon that shares only a point is a neighbor too.
- **SMG-Q03 (answered 2026-12-30, SMG-23).** Rename and Delete in the
  Statistics list act on the whole label. Ours already did.
- **SMG-Q04 (answered 2026-12-30, COMMANDS.md v2).** The reference opens the
  manager as a form popover (`smgpTools`); ours is a palette
  (`layout.window hash:smoothingGroups`). The `set` argument of `poly.smgp`
  does nothing, so ours takes it and ignores it.
