## What's new

- **Bend++** is a Mesh Stack step too (**Add Operator > Deformers > Bend++**): the mesh stays as it was and you can change or animate the bend later. Pick the step and the tool's handles show in the view, rings and all.

## Build log

- Bend++ as a Mesh Stack deformer (Jason, 2026-12-30: "this tool will also
  need to be a mesh stack item"), on #2976. `meshops/meshop_bend_box.rs`
  (`deform.bendBox.item`, Operandi's own id) runs the tool's own placer in the
  mesh's space and fits its box to what the steps below give. The rings are one
  saved value; the ring rows show the current one (`rings_follow`), and each
  ring's numbers are channels under its own id (`op3.ring2Turn`), so keys stay
  with their ring. A new op type needs no scene feature: an older Operandi
  keeps the step as a placeholder.
- The handles are one piece of code for both: `viewport/bend_box_home.rs` says
  whose bend shows and where its values go. A drag on a step is one undo step.
  Off the handles the step's drags come from the drag table (MSH-11).
- Left out: the ring shading and click-to-start, which are the live tool's.
- Tests: `tests/bend_box_step.rs`, `deformers/bend_box_step_tests.rs`.
