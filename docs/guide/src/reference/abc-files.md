<!-- help-ids: ; template: concept ; since: 0.1.0 -->
# Alembic files

**File > Import…** and **File > Open…** read Alembic files (`.abc`). **File > Export ▸ Alembic (.abc)…** writes one.

## What comes in

- **The hierarchy.** The file's groups and transforms come in as items, each under its parent, with its own position, rotation and scale. Every part keeps its own center, so a door group sits at its hinge and turns about it.
- **Meshes.** Every polygon mesh and subdivision mesh in the file becomes a mesh item at the file's first frame, with its points in its own space. A transform that holds just one mesh and nothing else becomes one mesh item, named after the transform. A transform that holds several meshes becomes a **Group Locator**, with a mesh item under it for each.
- **Nulls and locators.** A transform with nothing under it, such as a rig control or a marker, comes in as a **Group Locator**.
- **Texture coordinates.** The file's `uv` set comes in as the **Texture** UV map.
- **Normals.** A polygon mesh's normals (Alembic `N`) come in as a vertex normal map named **Surface Normal**, which the views and renders shade with, so hard edges and smooth areas look as they were exported. Each corner keeps the normal the file gives it; normals stored per point, per polygon or once for the whole mesh are spread to the corners. If the file has no usable normals, Operandi shades the mesh from the imported shape.

Operandi reads Alembic coordinates as metres with Y up. To change how they align with your scene, set **Up Axis** under **Preferences > Input > Distance Units**: the top items turn, and everything under them turns with them.

An item can't scale an axis to nothing, so a transform that flattens an axis to zero keeps a very small scale on it (0.000001), and Operandi says so after the import.

## What is left out

- Animation (only the first frame comes in), curves, points, cameras, lights and materials.
- Face sets (named groups of polygons in a mesh).
- Shear in a transform.
- Subdivision meshes carry no normals in Alembic, so they get no normal map.
- Extra UV sets beyond `uv`, and other attributes.
- HDF5 archives: only Ogawa archives can be read.

## Export

Export writes one polygon mesh per visible mesh item with surface polygons, in world space. It writes one UV set when available, preferring **Texture**. Normals, animation and materials aren't written.
