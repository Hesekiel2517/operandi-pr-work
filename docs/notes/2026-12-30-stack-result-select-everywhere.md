## What's new

- **Selecting on what a Mesh Stack made** now works in more ways: double-clicking a point selects its whole piece, double-clicking one of several picked polygons expands them all, and **Lasso Within Selection**, **Coplanar Polygons** and selection sets use the elements you picked on the result.

## Build log

- GitHub #47 leftovers (MSS-30/31, branch stack-result-select-everywhere). These paths read `Scene::selection`, which numbers the Base Mesh; they now ask `Editor::picked_components` / `picked_count` (`meshops/mesh_stack_selection.rs`), and `stack_select` also takes Use Selection Set, polygon sets and Select Polygon Islands (not by UV map). Conditional commands count picks on the result. Tests: `tests/meshop_select_on_stack.rs`, `items/mesh_stack_tests.rs`. Not hand-checked. Not built: the Statistics panel on a result (docs/questions/statistics-mesh-stack.md).
