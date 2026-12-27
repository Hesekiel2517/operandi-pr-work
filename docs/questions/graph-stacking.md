# How layers and graphs stack

- **GST-Q01 (open, maintainer's decision).** What should a layer above a
  graph do? Proposed: cover it, as it covers any other layer, and a Diffuse
  Color texture above the graph changes only the graph's diffuse color. The
  rules are in [GRAPH_STACKING.md](../GRAPH_STACKING.md). It changes how
  scenes with layers above a graph look. Until it's answered, layers above a
  graph do nothing to it.
