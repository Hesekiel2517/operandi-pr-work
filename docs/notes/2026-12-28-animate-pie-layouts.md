## What's new

- **Animate pie:** a new **Layouts** slot takes you to your other layouts, so
  **Option+Space** (**Alt+Space**) gets you back out of the **Animate**
  layout. It replaces the greyed-out **Camera View** slot.

## Build log

- #2240, PIE-14: `assets/forms/pie.animate.json`, slot SW opens `pie.layouts`
  as a sub-pie (UIC-310). Animate keeps its own pie on Alt+Space, as in the
  spec. Test: `the_animate_pie_leads_back_to_the_other_layouts`. Someone who
  changed the Animate pie keeps their copy. Not hand-checked.
