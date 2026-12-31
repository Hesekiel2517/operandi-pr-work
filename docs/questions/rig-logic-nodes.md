# Rig: Logic, Math Multi, Measure Distance and Random nodes

- **RLN-Q01 (answered, measured, 2026-12-31).** When are two numbers equal
  for Logic? When they differ by no more than the larger of `1e-10` and
  `2.97619e-7` times the value (`value_nodes.rs` `holds`), for all six
  comparisons. And and Or take anything but exactly 0 as true.
- **RLN-Q02 (answered for channels, Sylvain, 2026-12-29).** What does a
  disabled modifier give what it feeds? No value: every channel goes back to
  its own value (NG-24), and so it does for a division by zero. The inputs
  of other modifiers follow the same rule (*provisional*). Where there is no own value: Math Multi leaves that input out, a Switch
  that picks it gives no value either, an Expression reads 0.
- **RLN-Q03 (answered, measured, 2026-12-31).** Does a driven Visible of
  Yes show an item whose eye is off? Yes, and so does Default: only the
  driven value counts. Under a parent driven to No (Hide Children) a child
  whose Visible is Yes is still drawn. An undriven No (Hide Children) hides
  every child, as before.
- **RLN-Q04 (answered, 2026-12-31).** Random's numbers are Operandi's own
  (SplitMix64 of the seed): a scene from another program gets the same
  range, not the same numbers. Min and Max are sorted first.
