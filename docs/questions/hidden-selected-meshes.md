# Hidden meshes shown while selected

Issue #2764. A selected mesh that is hidden is drawn, picked and edited in
Vertices, Edges, Polygons and Materials mode; in Items mode it isn't drawn
but edits change it (`scene_items/hidden_selected.rs`). What wasn't
measured keeps working as it did before:

- **HSM-Q01 (open).** Do the Parts and Selection Sets modes show it too?
  Until measured they don't.
- **HSM-Q02 (open).** Does an instance of a mesh show while selected? Until
  measured it stays hidden.
- **HSM-Q03 (open).** Does a mesh without polygons (only curves or points)
  show? Until measured it stays hidden.
- **HSM-Q04 (open).** Does new geometry (a primitive, a Unit shape, Pen,
  Create Vertex, a paste) go into a selected hidden mesh? Until measured
  the mesh refuses it in every mode, as before.
- **HSM-Q05 (open).** Do the UV view and UV commands treat it as one of
  several active meshes? Until measured only the first selected mesh takes
  them while hidden.
- **HSM-Q06 (open).** Is it rendered or baked while selected? Until
  measured renders, exports and baking follow the eye alone.
- **HSM-Q07 (open).** Do other tools snap to its points? Until measured
  they don't.
