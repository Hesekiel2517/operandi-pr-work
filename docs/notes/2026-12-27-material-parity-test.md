## Build log

- `material_parity_tests` (operandi-cycles) sends over 900 small materials to
  Cycles and to Hydra, one difference at a time, and fails when a difference
  Cycles is sent doesn't reach Hydra: every layer type, pattern, blend mode,
  projection, effect and setting, from the tree's own lists. It compares what
  is sent, so it needs no renderer and runs in cloud CI. It finds losses,
  not wrong looks: a value sent upside down passes.
- `known_missing.txt` beside it lists what Hydra doesn't get yet, by reason.
  Fixing one fails the test until its line is taken out.
- Found with it: a picture's own Color Space is ignored in the standard
  MaterialX form, so in Hydra and in USD and `.mtlx` export.
