## What's new

- **Masks, roughness and other number maps look right in the 3D view.** The
  view read their grays too dark, so a half-gray **Layer Mask** let through
  about a fifth of its layer and rough surfaces looked shinier than in a
  render. **Normal** maps no longer lean the whole surface. The 3D view now
  reads pictures the way renders do, and follows an image's **Colorspace**.

## Build log

- The viewport follows image Colorspace (RP-02, `render/image_colorspace.rs`;
  BMC-Q08 in SPECIFICATION_QUESTIONS.md, branch viewport-number-pictures). It
  decoded every picture from sRGB; now a number effect, a mask or a normal
  map reads the stored numbers, as `operandi-cycles` does. Changes how
  existing scenes look in the 3D view, not how they render.
- `shader_eval/map.rs` `Surface::with_image_ids` tells number reads from
  colour reads; `gpu_scene/picture_reads.rs` has the rule. A picture read
  both ways takes two texture slots, from one copy of its pixels. Tests:
  `gpu_scene/picture_reads_tests.rs`.
- EXR, HDR and PFM pictures on colour effects are read as linear too. The
  view still keeps 8 bits a channel, so values above 1 are cut off.
- Graph layers' own pictures were right already and are untouched.
