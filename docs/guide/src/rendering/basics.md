<!-- help-ids: Render, Render Window, Open Render Window, Preview, Render Selected, Render Item: Frame Tab, operandi.render.frameRange, Image Viewer: Save Image ; template: tutorial ; since: 0.1.0 -->
# Rendering basics

Rendering makes a finished picture of your scene, with real light, shadows and
reflections.

## Make a picture

1. Click **Perspective** at the top of the view and choose **Camera > (Render
   Camera)**.
2. Orbit, pan and zoom to frame the shot. This moves the camera.
3. Press **F9**. The picture appears, grainy at first.
4. Click **Save Image...**.

The first render on a graphics card starts slowly. Click **Finish** to stop early
and keep the picture, or **Cancel** to drop it.

## See it while you work

Press **F8** for **Preview**, a small render that updates as you change things. You
can also [render in the 3D view](cycles-viewport.md).

Leave **Preview** open when the picture finishes. The next edit that affects
the picture starts a new render automatically, unless you paused **Preview**.

Drag in the picture to turn the camera you are looking through, hold **Shift** to pan,
or scroll to zoom. The camera itself moves, so a 3D view looking through it moves too.
**Undo** puts it back. To frame a shot and then leave it alone, click the padlock.

## Set the size

1. Open the [Shader Tree](../panels/shader-tree.md) and click **Render**.
2. In **Properties**, set **Frame Width** and **Frame Height**.

To change both at once, click the chain button in **Frame Width**. Each click picks the next link:

| Link | What an edit does to the other field |
|---|---|
| Off | Nothing. |
| Same value | Gives it the same number, for a square picture. |
| Scale together | Keeps the proportion: with 1920 by 1080, typing 3840 as the width makes the height 2160. |
| Add together | Adds the same number of pixels. |

To link a single entry, leave the button off and confirm the number with **Ctrl+Enter** (scale together), **Alt+Enter** (add together) or **Ctrl+Alt+Enter** (same value). On a Mac, use **Cmd** for **Ctrl**.

## Fix a grainy picture

Click **Render** in the Shader Tree and open the **Settings** tab. Then:

1. Lower **Noise Threshold**. It starts at 10%.
2. Raise **Maximum Quality**. It starts at 64.

Both make the render slower. [The Settings tab](render-settings.md) has the rest.

## Fix a black picture

Your scene has no light, or the light points away. A new scene has a light and a
sky. If yours lost them, choose **Item > Create Environment**.

## Render an animation

1. Choose **Animate > Render Frame Range…**.
2. Set **First Frame**, **Last Frame** and a **Folder**.
3. Click **OK**.

You get one numbered picture per frame. Join them into a movie in a video editor.

A camera or light moved by a link, a constraint or an expression renders where
that puts it on each frame. The same goes for its other linked settings, such as
**Focal Length** and a light's **Intensity**.

## Render only part of it

- **Some items**: select them and press **Shift+F9**.
- **Part of the picture**: in the Render window, turn on **Region**, drag a box and
  click **Render Region**.

## Save every render

Turn on **Also Save Every Render to Pictures** under **Rendering** in
[Preferences](../panels/preferences.md).

## Related

- [Lights and cameras basics](../lights-cameras/basics.md)
- [Materials basics](../materials/basics.md)
- [Render item: Settings tab](render-settings.md)
- [Shots](shots.md)
- [Render passes](render-passes.md)
- [Bloom and Glare](image-processing.md)
