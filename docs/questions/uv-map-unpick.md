# No UV map picked: what isn't measured

Rules CUM-20..35 say how a UV map is let go of. Left as they were until
they're measured (branch uv-map-let-go, 2026-12-29):

- **CUM-Q01 (open).** Unwrap, Project and a new shape on a mesh with no UV
  map picked and no map called Texture. Unwrap and Project from View fill
  the first map in the list; a new shape makes Texture and picks it.
- **CUM-Q02 (open).** What the 3D view draws textures, the checker and UV
  seams with. Still Texture, else the first map.
- **CUM-Q03 (open).** Which other commands are refused, apart from Clear,
  Copy and Paste (CUM-31). Ours refuses every command that changes or
  exports the picked map's UVs. Select Error UVs and Select Connected still
  use Texture.
- **CUM-Q04 (open).** Ctrl+click on a picked map in the list. Ours lets it
  go, as it does for weight maps.
