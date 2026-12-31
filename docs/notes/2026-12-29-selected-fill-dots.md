## What's new

- **Selected polygons keep their picture.** In every display style and in the UV view, a selected polygon is now covered by a fine pattern of dots instead of a solid colour, so its image, pattern and shading stay visible. **Selection Fill Opacity** sets how strong the dots are.

## Build log

- #2832, SFT-01 to SFT-08 (SFT-07 left out), branch selected-fill-dots.
  Polygons keep their colour, pattern and material program when selected;
  their corners carry a mark in the vertex-map alpha and the world shader
  puts the dots on (`graphics/gpu/selection_dots.rs`). Select All goes
  through the item's placement (`WorldDraw::whole_dots`). Advanced uses the
  plain chess board (SFT-05). See-through materials now stay see-through
  while selected. Wireframe draws the same pixels as before.
- Not measured, our choice: Gooch, Cel, Reflection, Vertex Map
  (docs/questions/selected-fill-dots.md). Unchanged: Item mode's fill, the
  rollover, the tint over Storm and Cycles pictures, and the fallback
  without a graphics card.
- A test that expected a selected polygon to drop its picture now expects it
  to stay. Not hand-checked.
