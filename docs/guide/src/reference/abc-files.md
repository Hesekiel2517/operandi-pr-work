<!-- help-ids: scene.importReference format:abc, scene.saveAs format:abc ; template: concept ; since: 0.1.0 -->
# Alembic files

**File > Import…** and **File > Open…** read Alembic files (`.abc`). **File > Export ▸ Alembic (.abc)…** writes one.

## What comes in

- **Meshes.** Every polygon mesh and subdivision mesh in the file becomes a mesh item, at the file's first frame, with the file's transforms built into its points.
- **Texture coordinates.** The file's `uv` set comes in as the **Texture** UV map.
- **Normals.** A polygon mesh's normals (Alembic `N`) come in as a vertex normal map named **Surface Normal**, which the views and renders shade with, so hard edges and smooth areas look as they were exported. Each corner keeps the normal the file gives it; normals stored per point, per polygon or once for the whole mesh are spread to the corners. A mesh with no normals in the file gets no normal map and is shaded from its shape.

Alembic has no unit, so numbers are read as metres, with Y up; the **Up Axis** in **File I/O** preferences turns the points and the normals together.

## What is left out

- Animation (only the first frame comes in), curves, points, cameras, lights and materials.
- Subdivision meshes carry no normals in Alembic, so they get no normal map.
- Extra UV sets beyond `uv`, and other attributes.
- HDF5 archives: only Ogawa archives (the format every current exporter writes) can be read.

## Export

Export writes one polygon mesh per visible item, in world space, with its **Texture** UVs. Normals, animation and materials aren't written.
