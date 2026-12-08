<!-- help-ids: operandi.view.cycles ; template: concept ; since: 0.1.1 -->
# Cycles in the viewport

Use Cycles to see your scene's materials and lighting while you model in a
**Perspective** view.

1. Open the view header's **Display** menu. Its button shows the current
   shading style.
2. Choose **Cycles** below the shading styles, beside **Storm** when the
   Hydra kit is available.
3. Choose a shading style from the same menu to return to the regular view.

The first picture is coarse. It sharpens as Cycles gathers samples and uses
**Denoise** if it is enabled in **Preview Settings**. Mesh wire, selection
outlines, tool handles and readouts remain available over the picture.

The viewport uses regular shading while you navigate or edit and starts a
fresh picture after the view settles. A final render takes priority and the
viewport preview resumes afterwards.

One view at a time can use Cycles. Orthographic and scene-camera views use
regular shading and show a note. **Cycles** appears in builds that include the
renderer.

## Related

- [Rendering with Storm (Hydra)](hydra.md#storm-in-the-viewport)
