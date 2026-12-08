<!-- help-ids: scene.importReference format:lwo, scene.saveAs format:lwo ; template: concept ; since: 0.1.0 -->
# LWO files

**File > Import…** and **File > Open…** read LWO object files (`.lwo`): every layer as an item, with its pivot, parent, maps and surfaces. **File > Export ▸ LWO (.lwo)** writes them back the same way, so a file can go out and come back with its names intact.

## What comes in

- **Layers.** Each layer becomes a mesh item with the layer's name. The layer's pivot becomes the item's position, so the points stay where they were and the item turns around its pivot. A layer with a parent layer comes in under that item. Hidden layers come in hidden.
- **Polygons.** Ordinary polygons stay polygons. Subpatch polygons come in as **Subdivs**, and Catmull-Clark ones as **Catmull-Clark**.
- **Maps, by their own names.** Every UV map, weight map, morph (relative or absolute), vertex colour map and point selection set comes in under the name it had in the file.
- **Surfaces.** Each surface becomes a material group in the **Shader Tree**, named after the surface. Colour, diffuse, specular, glossiness, reflection, transparency, refraction index and luminosity set the **Material**. Image layers mapped by a UV map come in as **Image Map** layers on the same input, reading that UV map. A surface with a smoothing angle makes its polygons smooth.
- **Parts.** Part names come in as each polygon's part.

Older object files (the format before layers had pivots) come in too: points, polygons and surface colours.

LWO files are in metres with Y up, so nothing is rescaled.

## What is left out

The import report lists what didn't come in. The common ones:

- Curves, bones, metaballs, and one- and two-point polygons.
- Image layers placed by planar, cylindrical, spherical, cubic or front projection, procedural textures and gradients.
- Bump layers, envelopes (animated surface values) and vertex normal maps.
- In files from newer versions of the format (LWO3), surface settings: the surfaces come in by name with default settings.

## What goes out

- **Items as layers.** Every mesh item becomes a layer under its own name, with its position as the pivot and the nearest mesh item above it as its parent. A layer has a pivot but no rotation or scale, so an item that is turned or scaled has that baked into its points; the export report says how many were. Hidden items are written as hidden layers.
- **Polygons.** Polygons, **Subdivs** and **Catmull-Clark** polygons. Curves and polygons with more than 1,023 corners are left out.
- **Maps.** Every UV map, weight map, morph, colour map and vertex selection set, under its own name.
- **Surfaces.** Each material tag becomes a surface with what the renderer shades with: colour, specular, glossiness, reflection, transparency and refraction index, and luminosity. Pictures on those inputs go out as UV-mapped image layers.

## Tips

- Keep the pictures next to the object file, or in an `Images` folder beside it or one level up. Operandi looks in those places; a picture it can't find shows as missing.
- A surface's diffuse and colour come back as one colour after a round trip, because the Shader Tree keeps them together.

## Related

- [File menu](../menus/file.md)
- [glTF files](gltf-files.md)
