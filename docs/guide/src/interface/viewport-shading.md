<!-- help-ids: view3d.shadingStyle, view3d.showGnzShadows, operandi.view3d.advancedAmbientOcclusion, operandi.view3d.advancedAnisotropic, operandi.view3d.advancedAoBlurRadius, operandi.view3d.advancedAoIntensity, operandi.view3d.advancedAoRadius, operandi.view3d.advancedBumpMaps, operandi.view3d.advancedDetail, operandi.view3d.advancedDisplay, operandi.view3d.advancedDither, operandi.view3d.advancedEnvironmentReflections, operandi.view3d.advancedLighting, operandi.view3d.advancedNormalMaps, operandi.view3d.advancedPreset, operandi.view3d.advancedScreenSpaceReflections, operandi.view3d.advancedShadowFilter, operandi.view3d.advancedShadowResolution, operandi.view3d.advancedTextures ; template: panel ; since: 0.1.0 -->
# Advanced viewport shading

Advanced shading shows materials and lighting as you work in a 3D view.

1. Choose **Advanced** from the view header's **Display** menu.
2. Press **O** over the view to open **Viewport Properties**.
3. Open the **Advanced Options** tab and look under **Advanced**.

You can also choose **Advanced** for **Inactive Meshes** to give unselected
meshes the same shading. Each viewport keeps its choices in its layout.

| Setting | What it does |
| --- | --- |
| **Materials** | **Simple** shows base colour with flat shading. **Basic** adds diffuse and specular lighting, environment lighting and shadows. **Full** evaluates the viewport's material layers. The view header has buttons for these same three choices when there is room. |
| **Use Textures** | Switches material textures on or off in Advanced shading. |
| **Use Normal Maps**, **Use Bump Maps** | Control each kind of surface detail independently in Basic and Full. |
| **Lighting Source** | **Default Viewport** combines the built-in light, a scene light and the environment. **Scene** uses a scene light. **Environment** uses the environment. **Scene + Environment** combines those two sources. **Default + Environment** combines the built-in light with the environment. The scene contribution uses the first eligible light. |
| **Roughness-Aware Reflections** | In Basic and Full, rough materials show softer environment reflections and smooth materials show sharper reflections. Off by default. When graphics memory runs low, the viewport returns to its standard reflection blur. |
| **Screen-Space Reflections** | **Off** by default. **Fast** adds sharp reflections of opaque scene surfaces in Basic and Full. **Blurry** softens them according to the reflecting material’s roughness. |
| **Show Shadows** | Draws shadows from the direct light in Basic and Full. |
| **Shadow Resolution**, **Filter Shadows** | Low, Mid and High use shadow maps up to 1024, 2048 and 4096 pixels square. Higher resolutions use more graphics memory. Filtering smooths the edges. |
| **Ambient Occlusion** | **Off** by default. Choose **Hybrid** to darken contacts and creases on opaque meshes in Advanced shading. |
| **AO Radius**, **AO Intensity**, **AO Blur Radius** | Set how far surfaces affect each other, how dark the effect is, and how much the edges soften. |
| **Dither** | **Ordered** reduces banding across smooth surfaces. |
| **Anisotropic Filtering** | **GPU Max** keeps textures sharper at shallow viewing angles, where supported by the GPU. |
| **Display Override** | **Without Wireframe** hides mesh wires. **Without Wireframe and Widgets** also hides grids and scene overlays. The view header remains available for changing settings. |

Choose **Quality** from **Presets** for Full materials, filtered High shadows
and both kinds of surface detail. Choose **Simplified Modelling** for Basic
materials with shadows, normal maps and bump maps switched off.

### Compare environment reflections

These captures use the same camera, lighting and materials. The left sphere
has low roughness and the right sphere has high roughness.

| Standard reflections | Roughness-Aware Reflections |
| --- | --- |
| ![Both spheres reflect the same soft-edged light pattern](../images/rough-reflections-before.png) | ![Sharp reflections on the left sphere and a soft glow on the right](../images/rough-reflections-after.png) |

## Ambient occlusion

Hybrid uses surfaces visible in this viewport. The effect can change when you
orbit or when an object moves out of view. It affects only the viewport
picture. Material occlusion layers and final renders have their own settings.
When graphics memory is tight, the viewport can skip the effect to leave room
for meshes.


## Screen-space reflections

In an Advanced view, choose **Fast** or **Blurry** and look at a reflective
surface near another object. Orbit the view to see how the reflection changes.
The viewport can reflect the parts of opaque objects it can see. Where the ray
has no visible surface to reflect, the usual environment reflection takes over.
When graphics memory is tight, the viewport can skip screen-space reflections
to leave room for meshes.

These captures use the same camera, lighting, and rough metal floor.

| Off | Fast | Blurry |
| --- | --- | --- |
| ![Floor with environment reflections](../images/screen-reflections-off.png) | ![Floor with sharp reflections of the red and blue spheres](../images/screen-reflections-fast.png) | ![Floor with softer reflections of the red and blue spheres](../images/screen-reflections-blurry.png) |
