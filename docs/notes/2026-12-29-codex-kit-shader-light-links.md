## What's new

- Renderer kits can now tell which lights a Shader includes or excludes for a surface.

## Build log

- Export the evaluated Shader rule as optional material `light_links` in the render snapshot. Tests cover masked inheritance, independent shadow visibility, empty and deleted groups, and snapshots with and without the field.
