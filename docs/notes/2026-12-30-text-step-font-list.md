## What's new

- **Pick a font in the Text step.** In the Mesh Stack, **Font** on the Text step is now
  a list of the fonts on your computer, with a filter to find one by name.

## Build log

- Text step (`prim.text.item`) Font field is a Font row like Rich Text's (#2408, branch
  text-step-font-list, UIC-42). It lists the Text tool's fonts, not Rich Text's own
  DejaVu faces, which this step can't draw.
- An empty font name now means the default font instead of an error. A font this
  computer hasn't got stays on the step and in the list. Saved scenes are unchanged.
