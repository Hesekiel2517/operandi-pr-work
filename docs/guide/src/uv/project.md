<!-- help-ids: operandi.uv.project ; template: tool ; since: 0.1.0 -->
# Project

**Project** creates UVs from the shape and position of your polygons.

## How to use

1. In Polygon mode, select the polygons to project. Clear the selection to project all visible polygons on the active mesh.
2. On the **UV** tool tab, click **Project**. The UV view updates as you change the settings.
3. Drop the tool to keep the result, or cancel to restore the previous UVs.

## Properties

| Name | What it does | Default |
|---|---|---|
| **UV Map** | Chooses which UV map to write. | **Texture** |
| **Create New Map** | Creates the named map if it is missing. When off, a missing name uses the current UV map if one exists. | On |
| **Projection Type** | Chooses the projection shape. | **Planar** |
| **Axis** | Sets the main axis for **Planar**, **Cylindrical** and **Spherical**. | **Y** |
| **Settings** | **Automatic** fits the projection to the selection. **Manual** uses **Size**, **Center** and **Rotation**. | **Automatic** |
| **Seam Angle** | Turns the seam around the projection axis for **Cylindrical** or **Spherical**. | 0° |
| **Relative Gap Size** | Sets the spacing between charts for the **Atlas** projections. | 20% |
| **Orientation** | Turns charts so up in the model runs up V. | On |
| **Segments** | Sets the approximate chart count for **Atlas 2**. | 6 |
| **Iterations** | Sets how strictly **Atlas 2** groups polygons by direction. | 2 |
| **World Space** | Includes the item’s position, rotation and scale in the projection. Turn it off to use the mesh’s own coordinates. | On |

## Projection directions

- **Planar** on **Y** maps +X to increasing U and +Z to increasing V. In **Automatic**, each axis stretches independently to fill the tile.
- **Cylindrical** on **Y** starts U at −Z and increases toward −X. V follows height. A polygon crossing the seam extends below U = 0 to keep its corners together.
- **Spherical** uses the same U direction and maps V by latitude from pole to pole.
- **Barycentric** projects each polygon separately. Each quad uses all four corners of the UV tile. Triangles and polygons with more than four corners keep their proportions.
- **Cubic** projects each polygon along the direction it faces most. In **Automatic**, all six directions use the same bounds of the selected polygons. Polygons projected from different directions can overlap in the tile.

## Related

- [Fit UVs](fit-uvs.md)
- [Flip U and Flip V](flip-uvs.md)
