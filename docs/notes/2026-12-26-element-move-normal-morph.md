## What's new

- **Element Move** can carry a mesh's normals and morph along: **Normal**
  (**Edit**, **Update**) and **Morph** (**Transform**, **Keep Positions**).

## Build log

- Normal and Morph (EMV-30, EMV-43..45, branch element-move-normal-morph, on
  top of element-move-mix-mode): `deformers/tweak_maps.rs`, with the measured
  numbers as its tests. Not built: partly moved points, absolute and several
  morphs (EMV-Q15). Not hand-checked.
