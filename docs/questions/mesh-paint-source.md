# Mesh Paint: which mesh gets copied

Rules: MPS-01..08 (#2211, #53, 2026-12-30). **Random from Group** is our own
addition (#53), not something the reference has.

- **MPS-Q01 (open).** The exact words and the starting choice of Geometry
  Source in each variant.
- **MPS-Q02 (open).** What the Specific choice offers and does with a hidden
  mesh, the mesh being painted on, a mesh that is also selected, or nothing
  picked. Until it's measured: hidden meshes are offered, the painted mesh
  isn't, and with nothing picked the press is refused with a message.
- **MPS-Q03 (open).** Whether the pick survives a rename, a delete, dropping
  the tool and reopening the scene. Until it's measured it goes by item, so a
  rename keeps it; it stays for the session and is cleared with another scene.
- **MPS-Q04 (open).** Active Mesh / Active Items when only the painted mesh is
  selected, and what All BG makes in the instance and instancer variants. Not
  built; All BG stays as it was.
- **MPS-Q05 (not built).** Mesh Layer Preset and Random Preset.
