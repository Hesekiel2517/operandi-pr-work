# Mesh Paint Instancer: which Instancer a stroke adds to

The rules are MPR-01..08 (`duplication/painted_instancer.rs`, 2026-12-26).

- **MPR-Q01 (open).** Painting with several sources when each already has an
  Instancer of its own: once, the points went into the first source's. Why?
  Operandi follows MPR-08 there too and makes one Instancer for the whole set.
- **MPR-Q02 (open).** Which Instancer takes the points when two or more copy
  the same source? [ours] Operandi adds to the newest, because scenes painted
  in older builds have one per stroke and would otherwise get yet another
  each time.
- **MPR-Q03 (open).** What happens when the cloud was deleted and the Instancer
  kept, or when the points come from a mesh with polygons, from a mesh with a
  Mesh Stack, or from a cloud something else uses too? Operandi makes a new
  Instancer and leaves that mesh alone.
