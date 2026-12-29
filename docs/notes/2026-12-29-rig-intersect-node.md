## What's new

- **Schematic:** a new Value node, **Intersect**: where a ray meets a mesh,
  with the distance, the point and the surface's normal there.

## Build log

- Intersect (`rig_intersect.rs`) has several outputs
  (`ValueNode::more_outputs`, each a channel of its piece) and takes its
  mesh as `Mesh=<item>:world`. The mesh's search tree is kept by content
  stamp, so moving the item or the ray doesn't rebuild it.
- The Mesh input waits for whatever moves the mesh, its parents or its aim
  target (`channel_graph::placed_by`), wherever that comes in the list.
- Saved scenes: `intersect_node.feature`. Tests: `rig_intersect.rs`. Open:
  RIN-Q01 and RIN-Q02.
