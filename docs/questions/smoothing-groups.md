# Smoothing groups

Rules: SMOOTHING-GROUPS.md (SMG-01..51), measured 2026-12-30.

- **SMG-Q01 (open, SMG-35).** With the polygon tag selection mode on and its type set
  to Smoothing Group, what does a click on a polygon in group AB select:
  everything that shares a letter, or only AB? Until it's measured the type
  stays greyed out there (`tag_selection.rs`), and the Smoothing Group
  Manager and **Select by Smoothing Group** do the selecting.
- **SMG-Q02 (answered 2026-12-30, SMG-34).** For Expand Selection by
  Smoothing Group a polygon that shares only a point is a neighbor too.
- **SMG-Q03 (open).** What Rename and Delete do to a smoothing group in the
  Statistics list (SMG-23): by script they change nothing. Ours is unchanged.
- **SMG-Q04 (answered 2026-12-30, COMMANDS.md v2).** The reference opens the
  manager as a form popover (`smgpTools`); ours is a palette
  (`layout.window hash:smoothingGroups`). The `set` argument of `poly.smgp`
  does nothing, so ours takes it and ignores it.
