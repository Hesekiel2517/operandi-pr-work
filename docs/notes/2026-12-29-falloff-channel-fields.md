## What's new

- **Start Y** and **Start Z** of a Mesh Stack's Linear falloff can be
  edited, and changing **End Y** or **End Z** no longer changes them
  too. The same goes for **Center** and **Size** of the Radial and Cylinder
  falloffs.

## Build log

- The falloff tab's repeated "Y" and "Z" rows shared one text field; each is
  now keyed by its channel (#2939, branch falloff-channel-fields).
  `items/mesh_stack_falloff_ui.rs` `falloff_layer_rows`. Test:
  `each_falloff_vector_field_edits_only_its_own_channel`. Not hand-checked.
