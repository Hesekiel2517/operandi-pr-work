<!-- help-ids: operandi.view3d.panZoom2d operandi.view3d.resetPanZoom2d ; template: concept ; since: 0.1.1 -->
# Zoom into a camera view

**2D Pan/Zoom** works like a magnifying glass over a Camera view. You get
closer to the picture, and the camera doesn't move.

It helps when you line a model up with a photo behind it, or check a corner of
the frame. The model and the camera's Background Image grow together, so they
stay lined up.

## Turn it on

1. Look through a camera: open the view menu at the top of the view, then
   **Camera**, and pick one.
2. Open the same **Camera** menu again and click **2D Pan/Zoom**.
3. Zoom with the wheel, and pan as you do in any view.

A label at the top of the view, such as **2D 400%**, says how close you are.
100% is the whole picture, and 6400% is as close as it gets.

## What it changes

Only what you see in that view. The camera, the render, **Undo** and the scene
file stay as they are, so it also works on a locked camera.

- **Orbiting:** a drag that would turn the camera pans the picture instead.
  Turn **2D Pan/Zoom** off to move the camera again.
- **Tools:** selecting, snapping and every tool work as usual, on what is under
  the pointer.
- **Playing an animation:** the zoom stays while the camera moves.
- **Playblasts:** they record the whole picture. Your zoom comes back when they
  finish.

To make the render itself zoom in, change the camera's **Focal Length**. That
can be animated.

## Go back to the whole picture

- Click **Reset 2D Pan/Zoom** in the **Camera** menu, or press A. The camera
  stays put. Press A again to frame your model, which moves the camera.
- Or click **2D Pan/Zoom** to turn it off. Turn it on again and you're back at
  the same spot.

Picking another camera shows its whole picture. The zoom belongs to one view
and isn't saved with the scene.

## Related

- [Commands](../reference/commands.md): `operandi.view3d.panZoom2d` and
  `operandi.view3d.resetPanZoom2d`, if you want shortcuts for them.
