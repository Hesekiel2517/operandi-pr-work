<!-- help-ids: Edge Weight ; template: tool ; since: 0.1.0 -->
# Edge Weight

**Edge Weight** sets how sharp edges stay when the mesh is shown as a subdivision surface.

## How to use

1. Press **2** for Edges and select the edges, or **3** for Polygons and select polygons (their outline edges are weighted). With nothing selected, every edge of the mesh is weighted.
2. Press **Shift+W**, or click **Edge Weight**. Nothing changes yet.
3. Drag left or right anywhere in the view: right raises **Weight**, left lowers it, and the edges follow as you drag. Each drag carries on from the current value. You can also type a **Weight** and click in the view.
4. Press **Q**, or click **Drop Tool**, to keep the result. **Cancel** takes it back.

## Options

- **Weight**: the weight the edges get. Any value is kept, past 100 % or below -100 % too; the surface's sharpness stops changing at ±100 %. The tool starts at the value you used last time.
- **Additive**: adds Weight to each edge's weight from when the tool started, instead of giving every edge the same value.
- **Show Weight**: shows each weighted edge's value in the view.
- **Fine Steps**: drags change Weight in much smaller steps.

In Vertices mode Shift+W tells you Edge Weight works in Edge or Polygon mode.

## Related

- [Edge tab](index.md)
- [Selection: loops and rings](../selection/loops.md)
- [Subdivide](../edit/subdivide.md)
