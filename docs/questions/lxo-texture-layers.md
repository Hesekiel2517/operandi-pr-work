# LXO import: texture layer settings

Texture layers come in by LSS-08 and the material preset rules (LXP §4, §7).
Asked of research 2026-12-27; Q01 to Q03 and Q05 were measured the same day
(spec LXO-TEXTURE-LAYERS, LTL-01..36). Until the rest is answered, a changed
setting below keeps Operandi's starting value and the import report counts
it (`lxo/texture_import.rs`, the `*_UNREAD` tables).

- **LTX-Q01 (answered, LTL-10..18).** The Texture Locator's stored words and
  units. Still open: `triplanarBlending`, `overscan`, `useRealSize`, and which
  of our Random Offsets `item` is.
- **LTX-Q02 (answered, LTL-20, 21).** A texture parented to an item follows
  it with all its parents; `worldXfrm` 0 leaves only its own place.
- **LTX-Q03 (answered, LTL-30..36).** `alpha`, `rgba`, `swizzling`,
  `pixBlend`. `sourceLow` and `sourceHigh` showed no effect: listed.
- **LTX-Q04 (open).** Clips: the other stored `colorspace` names,
  `alphaMode`, `udim`. Today a name that isn't known reads as Default, with
  a note.
- **LTX-Q05 (answered, LTL-01..03).** Numbers, choices and switches count
  from the action list only.
- **LTX-Q06 (open).** Weave: its channel names. Left out and listed today,
  though Operandi has a Weave.
- **LTX-Q07 (open).** The built-in values of the types LTL-05 doesn't list
  (constant, cellular, wood, grid, checker, dots, process, occlusion). Until
  they are known, a value that only the item record holds is kept for those
  types: in a file the format's own app saved, it is the built-in one.
- **LTX-Q08 (open, rendering, not import).** Operandi draws some imported
  settings differently from LTL-12, 14, 15, 16 and 33: repeats and UV
  Rotation turn about (0, 0), not the middle; planar X and Y are mirrored;
  Brightness multiplies; Low and High Value come last and only on
  single-number effects. Those were chosen before anything was measured.
