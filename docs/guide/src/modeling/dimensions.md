<!-- help-ids: Dimensions ; template: tool ; since: 0.1.0 -->
# Dimensions

**Dimensions** shows how big the selection is along X, Y and Z.

![The size of a 2 m cube shown along its edges, with Dimensions' Tool Properties](../images/dimensions.png)

## How to use

1. Make sure the mesh you want to work on is selected in the **Items list**.
2. Click **Dimensions** in the **Measure** section of the **Create** tool tab.
3. Select what you want to measure. The sizes appear along its edges in
   the view, and in **Tool Properties**. A flat selection has two sizes, not
   three.
4. Keep working. **Dimensions** stays on beside your other tools, and the
   sizes follow as you move, scale or bevel.
5. To turn it off, click **Dimensions** again, or press **Esc** over the
   view. If another tool is on, the first **Esc** drops that tool and the
   next one turns **Dimensions** off. **Q** drops only the other tool.

**Ruler**, **Protractor** and **Dimensions** share one place: starting one
turns the others off.

The lines use the **Guide** color and the numbers the **Handle** color, both
under **Handles** in the color preferences.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Orient to Selection** | Measures along the selection's own directions instead of the world's X, Y and Z. | Off |

## Related

- [Interface](../interface/window.md): the **Toolbox** and **Tool Properties**
- [Ruler](ruler.md), [Protractor](protractor.md)
