# Mesh Paint: which mesh gets copied

Rules: MPS-01..55, version 2 (#2211, #53, 2026-12-30). Our own, on purpose:

- With nothing picked, a stroke is refused with a message (MPS-20).
- Undo of a delete always brings the pick back (MPS-33).
- The pick belongs to its scene (MPS-35).
- Active copies always stand on the clicked spot, and with nothing selected
  nothing is painted (MPS-45).
- **Random from Group** (#53), and **Random BG** for the Instancer, which had
  it before; the reference's has none (MPS-01).

MPS-Q01 to Q04 are answered by version 2. Left:

- **MPS-Q05 (not built).** Mesh Layer Preset and Random Presets (MPS-07).
- **MPS-Q06 (open).** What one point of an Instancer with several sources
  shows (MPS-40): all of them or one. Ours shows the first, as before, so
  the Instancer still starts at Random BG and not at the measured All BG
  Meshes (MPS-02).
- **MPS-Q07 (not built).** Parent's six choices and its start at Target
  (MPS-50), a group per Strokes stroke (MPS-52), the Hierarchy and Bounding
  Box boxes (MPS-53, MPS-54) and the Instancer's Parent (MPS-55). Parent
  stays as it was: Off, beside the source.
- **MPS-Q08 (not built).** Group Locators as the pick (MPS-46): without the
  Hierarchy box they would only give empty locators.
- **MPS-Q09 (not built).** After a restart the reference still has the last
  choice, with nothing picked (MPS-34). Ours starts at Random BG.
