# Mesh Paint: which mesh gets copied

Rules: MPS-01..35, version 1 (#2211, #53, 2026-12-30). Our own, on purpose:

- With nothing picked, a stroke is refused with a message (MPS-20).
- Undo of a delete always brings the pick back (MPS-33).
- The pick belongs to its scene (MPS-35).
- **Random from Group** (#53), and **Random BG** for the Instancer, which had
  it before; the reference's has none (MPS-01).

MPS-Q01 to Q03 are answered by version 1. Still open:

- **MPS-Q04.** Active Mesh / Active Item(s) when only the painted mesh is
  selected. Not built.
- **MPS-Q05 (not built).** Mesh Layer Preset and Random Presets.
- **MPS-Q06.** What All BG makes in the instance and Instancer variants. It
  stays as it was, and so does the Instancer's start (Random BG, not the
  measured All BG Meshes, MPS-02), because ours copies only the first mesh.
- **MPS-Q07.** Whether new instances are children of the painted mesh
  (MPS-26), and what each Parent value does. Parent stays as it was.
- **MPS-Q08.** A light, and a locator or camera with children, in the
  instance variant. The list leaves them out.
- **MPS-Q09.** Whether the pick is still there after a restart. It isn't.
