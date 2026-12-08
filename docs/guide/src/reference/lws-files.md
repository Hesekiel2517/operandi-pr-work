<!-- help-ids: scene.importReference format:lws, scene.saveAs format:lws ; template: concept ; since: 0.1.0 -->
# LWS scene files

**File > Export ▸ LWS Scene (.lws)** writes the layout of a scene: where every item sits, what it's parented to, and its lights and cameras. The meshes go into an LWO object file with the same name beside it, so the scene file and the object file travel together. **File > Import…** and **File > Open…** read `.lws` files back, loading the objects they name.

## What goes out

- **Meshes** as layers of the object file (`shot.lws` writes `shot.lwo`), each in its own space, and loaded into the scene under its own name.
- **Group Locators** as null objects, so the hierarchy survives.
- **Every item's place.** Position, rotation and scale in its parent's space, and its parent: the nearest written item above it. Items of other kinds (bones, replicators and so on) are skipped, and their children move up to the next written parent.
- **Lights.** Directional, point, spot, cylinder and area lights, with colour, intensity (relative to a new light of that kind), falloff and, for spots, the cone and soft edge. Other light kinds go out as point lights; the export report says which.
- **Cameras**, with their position, rotation and zoom (from the focal length and film width).
- **Animation.** When the scene is animated, each moving item gets a key on every frame of the scene range, so the motion plays back the same without needing curve shapes to match.

## What comes in

- Every object the scene loads, through the [LWO reader](lwo-files.md), placed where the scene puts it. An object loaded twice comes in as two items sharing a mesh.
- Null objects as Group Locators, lights and cameras with the settings above, and parents and pivots.
- The frame rate and frame range. The first camera becomes the render camera.
- Only the first key of each motion comes in for now; the import report says when a scene had more.

The object file is looked for where the scene says, then beside the scene, then in an `Objects` folder beside it or one level up.

## Tips

- Export into a folder of its own: the export writes two files, and the scene file names the object file by its full path.
- A turned or scaled item keeps its rotation and scale on the item, not baked into the points, unlike a plain LWO export.

## Related

- [LWO files](lwo-files.md)
- [File menu](../menus/file.md)
