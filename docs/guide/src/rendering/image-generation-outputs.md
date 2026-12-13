<!-- help-ids: operandi.render.addImageGenOutputs ; template: concept ; since: 0.1.2 -->
# Image generation outputs

Image generators can be steered with pictures of a scene's shape: a depth picture, a normal picture, flat colour areas per material, outlines. Operandi renders these from your scene as Render Outputs, so a 3D layout becomes the guide for a generated picture.

They are made from the data the renderer writes anyway (depth, normals, Segment ID), so they come out the same with **Cycles** and with **Storm (Hydra)**. Storm draws them in a second or two, which suits trying many layouts quickly; see [Rendering with Storm (Hydra)](hydra.md).

## Add them in one step

1. Choose **Render > Add Image Generation Outputs**.
2. Render (**F9**). Each output is saved as a PNG beside the render, under its own name.

The command adds six Render Outputs, named **Image Gen: Depth**, **Image Gen: Shading Normal**, **Image Gen: Material ID**, **Image Gen: Segment ID**, **Image Gen: Line Art** and **Image Gen: Diffuse Color**. Outputs already there under those names are kept as they are, and the whole command is one undo step.

## The outputs

| Output | What it shows | Set up as |
|---|---|---|
| **Depth** | White at the nearest surface, black at the farthest and behind everything. | **Remap Pixel Values** and **Normalize** on, 16-bit PNG. |
| **Shading Normal** | Which way each surface faces, seen from the camera: blue faces you, red faces left, green faces up. | **Normal Space** set to **Image Generation**. |
| **Material ID** | Each material as one flat colour, the same on every item. | |
| **Segment ID** | Each item and material as one flat colour. | |
| **Line Art** | White lines on black where surfaces part. | **Line Width** 1, **Crease Angle** 30°. |
| **Diffuse Color** | The surfaces' own colours, unlit. | |

## Settings

These rows are in the output's Properties (Shader Tree, select the output):

- **Normal Space** (Shading Normal, Geometric Normal): **World** writes the normal as it is; **Camera** writes it as the render camera sees it (x right, y up, z toward the camera); **Image Generation** writes the camera's view as colours an 8-bit file can hold, the way normal-map image generators read them. Nothing hit stays black.
- **Normalize** (Depth, with **Remap Pixel Values** on): the range runs from the picture's nearest to its farthest surface, so **Maximum Depth** isn't needed and greys out.
- **Line Width** (Line Art): the lines' width in pixels, 0.5 to 16.
- **Crease Angle** (Line Art): how far two neighbouring surfaces must turn before a line is drawn between them. Lower draws more lines (the facets of a rounded shape too); higher keeps only sharp edges. Outlines between items, materials, and a surface in front of another always draw.

## Tips

- Lines sit on the surface in front, so outlines stay with the object they belong to.
- Material ID gives the same colour to a material wherever it is used; use Segment ID to tell items with the same material apart.
- **Diffuse Color** needs a renderer that makes it: Cycles does, and Storm does from this version on.

## Related

- [Render item: Settings tab](render-settings.md)
- [Rendering with Storm (Hydra)](hydra.md)
- [Render menu](../menus/render.md)
