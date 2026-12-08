<!-- help-ids: scene.importReference format:svg ; template: concept ; since: 0.1.0 -->
# SVG files

**File > Import…** and **File > Open…** read SVG drawings (`.svg`, and compressed `.svgz`). Every path and shape in the drawing comes in as a curve, ready to extrude, sweep, fill or freeze like a curve you drew yourself.

## What comes in

- **One item.** The whole drawing becomes one mesh item, named after the file, and it is selected.
- **Paths and shapes as curves.** Paths, rectangles, circles, ellipses, lines, polylines and polygons all come in. Each separate piece of a path (each subpath) is its own curve.
  - A piece made only of straight lines comes in as a straight curve, one point per corner.
  - A piece with any curved part comes in as a **Bezier** curve, with its handles where the drawing had them. Quadratic curves are turned into the same shape as a Bezier.
  - A piece that ends where it started, or that the drawing closes, comes in closed.
- **Names as parts.** When a shape has an `id` in the file, its curves get that name as their part, so you can select them by part.
- **Placement and size.** The drawing lies flat facing the front view: X to the right, Y up. The bottom-left corner of the drawing's page sits at the origin. Sizes are real: SVG measures in pixels at 96 to the inch, so a drawing made in millimetres comes in at that many millimetres. Moves, turns and scales inside the file are applied.
- **Preferences > Up Axis** is respected, the same as for other imports.

## What is left out

The import report lists what didn't come in:

- **Text.** Text in the drawing is left out for now; it will come in as editable text once Operandi has text items. To bring lettering in today, convert the text to paths (outlines) in your drawing program before saving.
- **Images** placed in the drawing.
- **Fill, stroke and colours.** Only the shapes come in.
- **Clip paths and masks.** The shapes they would hide come in whole.
- Hidden shapes.

## Tips

- A very long path (more than about 1,300 curve spans in one piece) is cut into several curves that meet end to end, because one curve holds at most 4,096 points. The import report says when that happened.
- Drawing programs often save shapes inside groups that are moved or scaled; that is fine, the curves land where you saw them.

## Related

- [File menu](../menus/file.md)
- [LWO files](lwo-files.md)
