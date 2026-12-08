<!-- help-ids: ; template: concept ; since: 0.1.0 -->
# Alembic files

**File > Import…** and **File > Open…** read Alembic files (`.abc`). **File > Export ▸ Alembic (.abc)…** writes one.

## What comes in

- **Meshes.** Every polygon mesh and subdivision mesh in the file becomes a mesh item, at the file's first frame, with the file's transforms built into its points.
- **Texture coordinates.** The file's `uv` set comes in as the **Texture** UV map.
- **Normals.** A polygon mesh's normals (Alembic `N`) come in as a vertex normal map named **Surface Normal**, which the views and renders shade with, so hard edges and smooth areas look as they were exported. Each corner keeps the normal the file gives it; normals stored per point, per polygon or once for the whole mesh are spread to the corners. If the file has no usable normals, or a zero scale flattens the mesh, Operandi shades it from the imported shape.

Operandi reads Alembic coordinates as metres with Y up. To change how they align with your scene, set **Up Axis** under **Preferences > Input > Distance Units**. Points and normals turn together.

## What is left out

- Animation (only the first frame comes in), curves, points, cameras, lights and materials.
- Subdivision meshes carry no normals in Alembic, so they get no normal map.
- Extra UV sets beyond `uv`, and other attributes.
- HDF5 archives: only Ogawa archives can be read.

## Export

Export writes one polygon mesh per visible mesh item with surface polygons, in world space. It writes one UV set when available, preferring **Texture**. Normals, animation and materials aren't written.
