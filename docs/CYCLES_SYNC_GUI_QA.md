# Cycles sync — GUI check

QA build with Cycles (`OPERANDI_CYCLES=1 scripts/bundle-dev.sh`). Use a scene
with a few meshes, a textured material and a light.

1. Open the Preview (GPU on). Wait for it to finish once.
2. Orbit the viewport camera a little. The Preview should restart noticeably
   faster than the first time (no long "preparing" pause).
3. Move one item. The Preview restarts quickly and shows it moved.
4. Change a material colour. Only the colour changes; the rest looks the same.
5. Smooth shading: a cube at 40° Smoothing shows hard edges, a sphere looks
   smooth, and both match the viewport's shading. Set Smoothing to 50 %:
   the render should soften like the viewport does.
6. Clone an item several times (Duplicate tools). The Preview still renders
   them all correctly.
7. Overwrite a texture image file on disk, then nudge the camera. The
   Preview shows the new image.
8. Close and reopen the Preview: it renders normally again.
9. Press F9 for a final render: it matches the Preview's look.

## Cycles in a 3D view

1. Choose **Display > Cycles** in a Perspective view. Look for a coarse
   image followed by progressive refinement.
2. Orbit, pan and zoom. The regular view appears during navigation and the
   next ray-traced picture matches the settled view.
3. Move and undo a polygon with its tool handle. Check that wire, selection,
   handle and readouts remain usable and that the image follows the edit.
4. Switch to **Top**, then back to **Perspective**. Look for the fallback
   message in Top and a fresh preview in Perspective.
5. Choose a regular shading style. Check that the Cycles picture disappears.

## Live viewport quality

- In a Perspective view, choose **Cycles** from **Display**. Turn the
  active mesh's wire off in **Viewport Properties**. Change inactive wire
  colour and opacity, then toggle **Show Wireframe in Item Mode** and
  compare the result with a regular shaded view.
- Press **O** over the viewport and open **Cycles Options**. Switch between **Fast** and
  **Full**, then edit **Samples** and check that the preset reads **Custom**.
  Pick **1/16** for navigation, orbit, and check full resolution returns
  when the camera stops. Reopen the app and check the settings persist.
- Type `operandi.view.cyclesSettings preset:fast shadows:false`, then
  `operandi.view.cyclesSettings` to open the tab and see those values.
