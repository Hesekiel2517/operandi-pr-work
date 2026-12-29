# Rig: Logic, Math Multi, Measure Distance and Random nodes

- **RLN-Q01 (open).** When are two numbers equal for Logic? Until it's
  specified: when they differ by no more than one part in a billion
  (`value_nodes.rs` `holds`, 2026-12-27), so 0.1 + 0.2 equals 0.3.
- **RLN-Q02 (answered for channels, Sylvain, 2026-12-29).** What does a
  disabled modifier give what it feeds? No value: every channel goes back to
  its own value (NG-24), and so it does for a division by zero. The inputs
  of other modifiers follow the same rule (*provisional*). Where there is no own value: Math Multi leaves that input out, a Switch
  that picks it gives no value either, an Expression reads 0.
- **RLN-Q03 (open).** Does a driven Visible of Yes show an item whose eye is
  off? Meanwhile it does, and Default leaves the eye alone.
- **RLN-Q04 (open).** Random's numbers are Operandi's own (SplitMix64 of
  the seed). A scene from another program gets the same range, not the same
  numbers.
