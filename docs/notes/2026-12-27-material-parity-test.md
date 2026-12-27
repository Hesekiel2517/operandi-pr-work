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
- `material_start_time_tests` (ignored: run by name) measures how long a
  material of 0 to 40 picture layers takes to a first picture in Storm and in
  Cycles. On Linux Storm, drawn in software: 6, 9, 11, 20 and 194 s for 0, 5,
  10, 20 and 40 layers; the flat form stays near 6 s. OpenUSD follows every
  wire of the network again for each reader, and each blended layer reads
  the one below twice.
