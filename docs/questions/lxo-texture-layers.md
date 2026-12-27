# LXO import: texture layer settings

Texture layers come in by LSS-08 and the material preset rules (LXP §4, §7).
Asked of research 2026-12-27. Until an answer arrives, a changed setting
below keeps Operandi's starting value and the import report counts it
(`lxo/texture_import.rs`, the `*_UNREAD` tables).

- **LTX-Q01 (open).** Texture Locator: the stored form of `projType`,
  `projAxis`, `tileU`/`tileV`, `fallType`, `randOffset` and `useOcclusion`,
  the unit of `uvRotation`, and what `world` and `worldXfrm` change. Read
  today: the words the preset converter knows, and `wrapU`/`wrapV` as the
  repeat counts (locator spec §4 and §5; the effect isn't measured).
- **LTX-Q02 (open).** Where does a texture land when its locator is parented
  to a mesh or another locator? Today it is placed without that parent, and
  the report counts it.
- **LTX-Q03 (open).** Image Map: what `alpha`, `pixBlend`, `swizzling`,
  `sourceLow` and `sourceHigh` store and do, and whether `rgba` counts while
  `swizzling` is 0. Today `rgba` is always read (LXP §4.2).
- **LTX-Q04 (open).** Clips: the other stored `colorspace` names,
  `alphaMode`, `udim`. Today a name that isn't known reads as Default, with
  a note.
- **LTX-Q05 (open).** Do texture layers take their values from the item
  record or from the action layer? Today: the item record (LXA-02), and for
  gradient curves the action layer over it (LXP-B07a).
- **LTX-Q06 (open).** Weave: its channel names. Left out and listed today,
  though Operandi has a Weave.
