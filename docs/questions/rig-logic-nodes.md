# Rig: Logic, Math Multi, Measure Distance, Random and Intersect nodes

- **RLN-Q01 (open).** When are two numbers equal for Logic? Until it's
  specified: when they differ by no more than one part in a billion
  (`value_nodes.rs` `holds`, 2026-12-27), so 0.1 + 0.2 equals 0.3.
- **RLN-Q02 (open).** What does a disabled modifier give the ones it feeds?
  Meanwhile 0, as an input wired to nothing gave before inputs had their
  own values.
- **RLN-Q03 (open).** Does a driven Visible of Yes show an item whose eye is
  off? Meanwhile it does, and Default leaves the eye alone.
- **RLN-Q04 (open).** Random's numbers are Operandi's own (SplitMix64 of
  the seed). A scene from another program gets the same range, not the same
  numbers.
- **RLN-Q05 (open).** Which surface does Intersect's ray meet? Meanwhile the
  item's modelled mesh with its subdivision, both sides and hidden polygons
  included, without its mesh operations and deformers. The item stands where
  its own channels place it (driven ones too), before constraints.
- **RLN-Q06 (open).** What do Intersect's other outputs give when the ray
  meets nothing? Meanwhile 0, like Out.
