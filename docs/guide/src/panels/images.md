<!-- help-ids: Images, operandi.clip.rename, operandi.clip.delete, operandi.clip.replace ; template: panel ; since: 0.1.2 -->
# Images

The **Images** list shows every picture the scene uses: the images behind
Image Map layers, Backdrops and camera backgrounds. Open it from the small
content icons at the top of the right side panel (**Cmd+Numpad 6** opens
that panel), or add it to a panel group with **+** > **Data Lists** >
**Images**.

## Parts

| Part | What it does |
|---|---|
| **Load Image…** | Adds a picture file to the scene's images without putting it on a layer. |
| **Name** | The image's name. A new image is named after its file, without the extension. Double-click the name, or choose **Rename…**, to change it. |
| **Size** | The picture's width and height in pixels. |
| **Format** | The file's type, from its extension (PNG, JPG, EXR…). |

Hold the pointer over a row to see the file's full path. Double-click a
row to show the picture in the Image Viewer.

## The row menu

Right-click an image:

| Item | What it does |
|---|---|
| **Rename…** | Renames the image. Layers still named after the image follow the new name; layers you renamed keep their names. Two images can't share a name. |
| **Delete** | Removes the image from the scene. If a layer, Backdrop or camera background shows it, you are asked first. Those keep their settings and show no image. |
| **Reload** | Reads the file from disk again, after you changed it in a paint program. |
| **Replace…** | Picks another file for the image. Every layer, Backdrop and camera background that showed the old picture shows the new one, with its settings kept. |
| **Open Image Folder** | Shows the file in Finder (Explorer on Windows). |

Each change is one undo step.

## Command lines

- `operandi.clip.rename image:<name> name:<new name>`
- `operandi.clip.delete image:<name>`
- `operandi.clip.replace image:<name> filename:<path>`
- `clip.addStill filename:<path>` (Load Image…) and `clip.reload <name>`
  (Reload)
