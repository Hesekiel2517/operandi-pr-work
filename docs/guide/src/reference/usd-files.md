<!-- help-ids: scene.saveAs format:usd ; scene.saveAs format:usda ; scene.saveAs format:usdc ; scene.saveAs format:usdz ; template: concept ; since: 0.1.0 -->
# USD files

**File > Export ▸ USD (.usd)…**, **USD ASCII (.usda)…**, **USD Binary (.usdc)…** and **USDZ (.usdz)…** write the scene as standard USD that other programs open as it is: meshes, curves, Mesh Instances, cameras, lights, materials, animation and the item hierarchy. **File > Open…** and **File > Import…** read USD files back.

## What goes out

- **Items and parents.** Every item becomes a prim under `/root`, with its own position, rotation and scale. Hidden items stay in the file, hidden.
- **Asset kinds.** The file marks its parts the way pipeline tools expect: `/root` is an *assembly*, a **Group Locator** holding geometry is a *group*, and each item with its own geometry is a *component*. Items below a component, and cameras, lights and empty locators, get no kind. Tools that list assets show one entry per component.
- **Bounds.** Every mesh, curve, light and scatter carries its bounding box, including animated ones, so other programs can frame and cull the scene without reading every point.
- **Pictures and light profiles.** Pictures the materials use, the environment picture and the IES files of photometric lights are copied into a folder named `<file name>_textures` next to the file, and the file names them relative to itself. Move the file and that folder together.
- **USDZ packages** hold everything in one file. A USDZ can only hold PNG, JPEG and EXR pictures, so the environment goes in as EXR, and IES light profiles are left out (the light keeps its shape and brightness; the export report says so).

## Tips

- Keep the `_textures` folder next to a `.usd`, `.usda` or `.usdc` file you send on, or its pictures show as missing.
- Choose **USDZ (.usdz)…** when you need a single file to hand over.

## Related

- [File menu](../menus/file.md)
