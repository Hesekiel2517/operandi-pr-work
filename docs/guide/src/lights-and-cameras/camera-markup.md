<!-- help-ids: Markup ; template: tool ; since: 0.1.0 -->
# Camera Markup

Markup lets you draw notes over the view through a camera, frame by frame, and save each frame's drawing as a picture.

Use it to mark what should change in a shot ("move this lamp", "softer edge here") for yourself, a colleague or an agent working through the test bridge. The drawings belong to the camera and are saved with the scene. Each stroke can be undone.

## How to use

1. Select a camera and open **Camera View** > **Images** in the Properties panel.
2. Click **Assign Markup**. The Markup gets the camera's render resolution and a save path next to the scene file (or in the data folder for a scene that hasn't been saved yet).
3. Make a view look through the camera.
4. Click **Draw Markup**, pick a **Brush** size and a **Colour**, then drag inside the camera frame. Each drag is one stroke on the current frame.
5. Move to another frame and draw again. **Previous Image** and **Next Image** jump between frames that have a drawing.
6. Click **Save** to write one PNG per drawn frame.

Navigation still works while you draw: the usual navigation clicks and drags move the view instead of drawing.

## Writing text

1. Turn on **Draw Markup**, then **Text**.
2. Click in the camera frame where the text should start (its top left).
3. Type, then press Enter. Escape drops the text; clicking somewhere else places it and starts a new one.

The text's size follows **Brush**: eight times the brush size in pixels of the saved picture, so 16, 32, 64 or 128. Saved pictures letter it in the same font the view shows.

## Erasing

- Turn on **Eraser** and click a stroke or a text to remove it.
- **Shift**-click with the Eraser, or click **Erase Image**, to clear the whole frame.
- Ctrl+Z undoes a stroke or an erase like any other edit.

## Properties

| Name | What it does | Default |
| --- | --- | --- |
| **Markup** | The size of the saved pictures, in pixels. | The camera's render size |
| **Save To** | Where **Save** writes. A run of `#` is replaced by the frame number, so `shot_####.png` saves frame 12 as `shot_0012.png`. | Next to the scene |
| **Draw Markup** | Drag in the camera frame to draw. | Off |
| **Eraser** | Click a stroke or a text to remove it. | Off |
| **Text** | Click in the camera frame and type to place a text. | Off |
| **Brush** | Stroke width, in pixels of the saved picture. | 4 |
| **Colour** | Stroke colour: a preset swatch or your own colour. | Red |
| **Frame Hold** | A drawing stays visible on every later frame until the next drawing. | Off |
| **Hold** | Without **Frame Hold**, how many frames a drawing stays visible, counting its own. | 1 |
| **Remove Markup** | Removes the Markup and all its drawings from the camera. | |

## Tips

- Strokes are stored as lines, not pixels, so you can change the save path or resolution later and save again.
- Agents read the drawings through the test bridge (`markup_get`), which can also write a frame's drawing as a PNG.

## Related

- [Render passes](../rendering/render-passes.md)
