## What's new

- Select random polygons without shared edges or vertices, using a count or percentage and a seed.

## Build log

- Added a seeded selection command and dialog in non_adjacent_selection.rs and select_tools_ui.rs. The command uses one seeded order so larger counts retain earlier picks, even when adjacency limits the result.
