# LXO import: Logic, Switch, Random and channel bundles

- **LXL-Q01 (open).** Does a Switch count its inputs from 1? Meanwhile the
  import reads it that way and takes 1 from the Index, since Operandi's
  Switch counts from 0 (`lxo/rig_import_modifiers.rs`, 2026-12-28).
- **LXL-Q02 (open).** What does a Switch give when its Index is below the
  first input or above the last? Meanwhile what Operandi's Switch gives.
- **LXL-Q03 (open).** Which items do a distance node's two ends stand for
  when the file has no link to them? Meanwhile the node stays out and the
  import report counts it.
