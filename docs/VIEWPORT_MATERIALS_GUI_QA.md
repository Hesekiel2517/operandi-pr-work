# Viewport materials — GUI check

QA app, a scene with a sphere and a cube, viewport style **Advanced**.
Compare each step with a Cycles render (F9) of the same scene.

1. Default material: the dark side and the side facing the view light look
   as before; the highlight is broader than it used to be.
2. Material Roughness 0.1, then 0.8: the highlight gets small and bright,
   then wide and dim.
3. Metallic 100 % with a gold Diffuse Color: no flat diffuse, the gold
   shows in the reflection; Specular Color tints its rim.
4. Clearcoat 100 % with Clearcoat Roughness 0: a second sharp highlight.
5. Luminous Intensity 1 with a red Luminous Color: the surface glows red
   on the dark side too.
6. Image layer on Roughness (any picture): the highlight changes per pixel.
7. Image layer on Bump: the surface looks embossed and the relief moves
   with the light; set Bump Amplitude to 0 and it goes flat.
8. Normal map image (tangent space): the relief matches the render's.
9. Image layer on Stencil: the parts above 50 % disappear.
10. Switch to Default or Texture: everything looks as it did before.

## Viewport material transparency

Use two differently tinted transparent panes angled through each other and
a small solid block in front. In Full materials, open **Viewport Properties**
and switch **Material Transparency** from **Fast** to **Correct**. Orbit
until each pane is in front on one side and behind on the other. The overlap
should follow that order, and the block should hide both panes. Change
**Peeling Depth** to **Shallow** with one layer, turn on **Cull Transparent
Back Faces**, then switch **Material Transparency** to **Off** and check
that the panes draw solid.

## Viewport ambient occlusion

Use a generated scene with a sphere resting on a floor. Switch off **Show
Shadows** and choose **Hybrid** under **Ambient Occlusion**. Check that the
contact darkens while the backdrop and wire overlays retain their appearance.
Change **AO Radius**, **AO Intensity** and **AO Blur Radius**. Switch back to
**Off** and check that the original picture returns. Reopen the layout with
Hybrid enabled and check that the settings survived.

### Advanced curvature (§9)

- [ ] In Advanced, open Viewport Properties with **O**. Confirm **Curvature
  Display** starts **Off** and the mode and intensity remain visible and dim.
- [ ] On a mesh with a rounded ridge and a groove, set Curvature Display to
  **Viewport**. Compare **Fast**, **Screen-Space Geometric** and
  **Screen-Space Normals** at the same intensity. The ridge brightens and
  the groove darkens. Set intensity to zero and compare against **Off**.
- [ ] Choose **Material** with a Curvature Occlusion layer on one mesh. Only
  that mesh responds. Choose **Simplified Modelling** and confirm viewport-wide
  Screen-Space Normals. Check that leaving Advanced drops the effect.

## Viewport lighting and shadows

Use a floor with one box close to the camera and one further away.
Add two lights of different colours. In **Basic** and **Full**, choose
**Scene** and switch either light’s **Render** setting off. Check that the
other colour stays. In **Simple**, check that the light settings leave the
picture unchanged.

With a directional light, turn on **Show Shadows** and switch **Shadow
Cascades** from **Off** to **x2**. Orbit from the near box toward the far
one and check that their shadows stay on the floor. Set the light’s
**Shadow Type** to **None** and check that its direct light stays.

With an area light over two shiny spheres, give one sphere low
roughness and the other high roughness. Compare their highlights, then
increase **Area Light Samples** and check that the highlights smooth out.

## Screen-space reflections

Use a generated scene with brightly colored opaque shapes above a metallic floor.

1. Open **Viewport Properties** with **O**, then open **Advanced Options**.
   In **Basic** and **Full**, switch **Screen-Space Reflections** from **Off**
   to **Fast**. The floor picks up the shapes visible to the camera.
2. Choose **Blurry**. Raise the floor material’s roughness and check that the
   reflected colors soften. Switch to **Fast** to see the sharp hits again.
3. Orbit until a shape leaves the view. Check that its reflection fades or
   disappears and the environment continues to shade the corresponding area.
4. Switch to **Simple** to check that the dropdown is greyed, then reopen a
   saved layout and check that each Advanced view keeps its chosen mode.
