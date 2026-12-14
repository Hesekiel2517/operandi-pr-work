<!-- help-ids: operandi.view.cycles, operandi.view.cyclesSettings ; template: concept ; since: 0.1.1 -->
# Cycles in the viewport

Use Cycles to see your scene's materials and lighting while you model in a
**Perspective** view.

1. Open the view header's **Display** menu. Its button shows the current
   shading style.
2. Choose **Cycles** below the shading styles, beside **Storm** when the
   Hydra kit is available.
3. Choose a shading style from the same menu to return to the regular view.

The first picture is coarse. It sharpens as Cycles gathers samples. Mesh
wire uses the **Active Meshes** and **Inactive Meshes** settings in
**Viewport Properties**, including wire colours and opacity. The view
also follows **Show Wireframe in Item Mode** and **Fade Wireframe on Small
Polygons**. The grid and depth-tested overlays use the shaded viewport's
occlusion. Selection outlines and tool handles appear over the settled picture.

When you orbit, pan or zoom, Cycles keeps the last picture visible while it
renders the latest view with one sample per block. **Auto** adjusts to the
time each picture takes to arrive while keeping at least 128 rendered
pixels along the viewport’s longer side when it is that large. In smaller
views Auto uses full resolution if needed.

The grid stays visible during navigation when **Show Grid** is on. Wire
and tool handles return when the full-resolution picture for the settled
camera arrives. Cycles refines the image with your **Denoise** setting.

Quick edits can also update live. During edits that take longer to prepare,
the view uses regular shading and resumes Cycles when the edit settles.
A final render takes priority and the viewport preview resumes afterwards.

One view at a time can use Cycles. Orthographic and scene-camera views use
regular shading and show a note. **Cycles** appears in builds that include the
renderer.

## Adjust speed and quality

1. Press **O** over a viewport and choose **Cycles Options**. The tab is
   available in Cycles builds even when the view uses another display mode.
2. Choose **Fast** for fewer samples, fewer bounces and simpler assets, or
   **Full** for the viewport defaults.
3. Adjust any field to make the preset **Custom**. Changes apply live and
   are saved in your preferences.

| Setting | What it does |
|---|---|
| **Samples** | Caps samples per pixel once the view settles. The scene's **Convergence Target** and **Max Render Time** can stop the render sooner. |
| **Noise Threshold** | Higher values let Cycles stop sampling sooner and can leave more grain. Zero disables adaptive sampling. |
| **Denoise** | Removes grain once the view settles. |
| **Shadows** | Toggles shadows from light items. |
| **Reflections** and **Refraction** | Toggle indirect glossy and transmission rays. |
| **Total Bounces**, **Diffuse Bounces**, **Glossy Bounces** and **Transmission Bounces** | Limit the number of ray bounces. **Full** uses the scene's render depths until you edit a limit. |
| **Caustics** | Traces light focused by reflective or refractive surfaces. Off by default. |
| **Navigation Resolution** | Choose **Auto** or a fixed fraction between **1/2** and **1/16** while moving. The view refines at full resolution once you stop. |
| **Subdivision Cap** and **Texture Size Cap** | Limit smooth mesh subdivision and the largest dimension of textures Cycles loads for the viewport. |

These settings belong to the Cycles viewport. The Preview window and final
renders have their own controls.

## Related

- [Rendering with Storm (Hydra)](hydra.md#storm-in-the-viewport)
