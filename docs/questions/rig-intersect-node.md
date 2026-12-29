# Rig: the Intersect node

- **RIN-Q01 (open).** Which surface does Intersect's ray meet, and which
  port feeds it? Meanwhile it is the item's modelled mesh with its
  subdivision, both sides and hidden polygons included, without its mesh
  operations and deformers, and Mesh takes the item's World. A `mesh` port
  (NG-21a) carries the Mesh Stack's result (NG-465), so taking that would
  mean meeting the mesh after its stack. The item stands where its own
  channels place it (driven ones too), before constraints.
- **RIN-Q02 (open).** What do Intersect's other outputs give when the ray
  meets nothing? Meanwhile 0, like Out.
