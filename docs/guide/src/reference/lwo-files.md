<!-- help-ids: scene.importReference format:lwo, scene.saveAs format:lwo, scene.saveAs format:lwo3 ; template: concept ; since: 0.1.0 -->
# LWO files

**File > Import…** and **File > Open…** read LWO object files (`.lwo`): every layer as an item, with its pivot, parent, maps and surfaces. **File > Export ▸ LWO (.lwo)** writes LWO2. Choose **File > Export ▸ LWO3 (.lwo)** for a node material and vertex normals. Both use the same file extension. Save an **.opscene** copy to keep imported LWO3 surface records.

## What comes in

- **Layers.** Each layer becomes a mesh item with the layer's name. The layer's pivot becomes the item's position, so the points stay where they were and the item turns around its pivot. A layer with a parent layer comes in under that item. Hidden layers come in hidden.
- **Polygons.** Ordinary polygons stay polygons. Subpatch polygons come in as **Subdivs**, and Catmull-Clark ones as **Catmull-Clark**.
- **Maps, by their own names.** Every UV map, weight map, morph (relative or absolute), vertex colour map, vertex normal map and point selection set comes in under the name it had in the file.
- **LWO2 surfaces.** Each surface becomes a material group in the **Shader Tree**, named after the surface. Colour, diffuse, specular, glossiness, reflection, transparency, refraction index and luminosity set the **Material**. Image layers mapped by a UV map come in as **Image Map** layers on the same input, reading that UV map. A surface with a smoothing angle makes its polygons smooth.
- **LWO3 surfaces.** Open the material group in the **Shader Tree** to edit the values from the connected Standard or Principled BSDF material. These include colour, roughness, metalness, transparency and emission. A connected constant Scalar can supply a value such as roughness. Disconnect that input in the source object to use the material’s stored setting. A still image wired directly from Color to Color with default sampling and a named UV map becomes an editable image layer. Operandi treats it as sRGB. Roughness and Metallic can each read a separate channel from the same picture. Bump and Normal arrive as separate image layers. Operandi reads these four maps as data.
- **Parts.** Part names come in as each polygon's part.

Older object files (the format before layers had pivots) come in too: points, polygons and surface colours.

LWO files are in metres with Y up, so nothing is rescaled.

## What is left out

The import report lists what didn't come in. The common ones:

- Curves, bones, metaballs, and one- and two-point polygons.
- Image layers placed by planar, cylindrical, spherical, cubic or front projection, procedural textures and gradients.
- Bump layers and envelopes (animated surface values).
- LWO3 node networks do not become editable graphs. Textures, procedural nodes and plug-in effects can change the look. Check the import report for settings that used a stored value or a default material.

The material group’s tags keep the original LWO3 surface record, including disconnected nodes. They do not include external pictures. Editing the material changes the shading in Operandi and leaves that record alone. Keep the original files if you need to use the network again. LWO2 export leaves out the record and vertex normals.

## What goes out

- **Items as layers.** Every mesh item becomes a layer under its own name, with its position as the pivot and the nearest mesh item above it as its parent. A layer has a pivot but no rotation or scale, so an item that is turned or scaled has that baked into its points; the export report says how many were. Hidden items are written as hidden layers.
- **Polygons.** Polygons, **Subdivs** and **Catmull-Clark** polygons. Curves and polygons with more than 1,023 corners are left out.
- **Maps.** Every UV map, weight map, morph, colour map and vertex selection set, under its own name.
- **LWO2 surfaces.** Each material tag becomes a surface with what the renderer shades with: colour, specular, glossiness, reflection, transparency and refraction index, and luminosity. Pictures on those inputs go out as UV-mapped image layers.
- **LWO3 surfaces.** Check the export report for each material. A supported Standard or Principled BSDF network keeps its node positions, unaffected wires and unused material nodes. You can change a value such as roughness or metalness, or replace a linked picture. A constant Scalar can take an edit if it drives just that input. The exporter checks that the result recreates the edited shading in Operandi.
- **LWO3 pictures.** Base colour, roughness, metalness, bump and normal maps can go out as still images on named UV maps. Use default scale, rotation and repeat wrapping. The file links to pictures on disk. Keep them available when moving the object to another computer.
- **Changing connections.** Change the image layer’s effect or channel in the **Shader Tree**. For example, switch roughness from green to blue. On a supported network, export changes that wire and leaves other uses of the same picture alone. Replacing a picture on one of several shared inputs can add a node. Disabling a layer can leave an unused node in the exported object.
- **Surface detail.** Use a greyscale height picture for Bump and a tangent-space picture for Normal. Check bump strength and normal direction in the receiving project. Custom strengths, inversion, masks and layered effects can require conversion.
- **Conversion.** When the network or edit is unsupported, export builds a new Principled BSDF with supported pictures and constant material settings. Other maps, animated inputs and procedural textures can change the look. The file includes named corner normals. Save an **.opscene** copy and export to a new object file to keep your source intact.

## Tips

- Keep the pictures next to the object file, or in an `Images` folder beside it or one level up. Operandi looks in those places; a picture it can't find shows as missing.
- A surface's diffuse and colour come back as one colour after a round trip, because the Shader Tree keeps them together.

## Related

- [File menu](../menus/file.md)
- [glTF files](gltf-files.md)
