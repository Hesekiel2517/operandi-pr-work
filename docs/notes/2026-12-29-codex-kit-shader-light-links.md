## What's new

- Renderer kits can now tell which lights a Shader includes or excludes for a surface. Editing the linked group refreshes Preview and the live viewport.

## Build log

- Export the evaluated Shader rule as optional material `light_links` in the render snapshot. Check the referenced group when comparing preview scenes. Tests cover masked inheritance, independent shadow visibility, empty and deleted groups, snapshot compatibility and preview updates.
