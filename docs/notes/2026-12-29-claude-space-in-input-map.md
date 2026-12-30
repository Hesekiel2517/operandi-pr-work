## What's new

- The **Space Bar** menu in Preferences is gone: **Edit > Input Map…** is now
  the only place that says what **Space** does. If you had chosen **Drop Tool
  and Change Mode**, your keys are switched over for you and a note says what
  moved.
- **Use Space for Modes** now puts **Mini Properties** on **Q**. If you use
  **Q** for something else, your key stays and **Mini Properties** goes to
  **Ctrl+Shift+Space**.
- Holding **Space** opens the Dynamic Toolbox also when **Mini Properties**
  is on another key.

## Build log

- UIC-66 changed (the maintainer, 2026-12-29). The menu changed the Mini
  Properties key rather than Space, so moving Mini Properties to Q made Q
  drop tools.
- `space_mode_keys.rs`: `keys_with_space_for_modes` (the swap),
  `retire_space_tap` (the switch at launch; the old `space_tap` preference is
  still read, and left out of the file afterwards), the note. People who took
  the old offer keep their keys.
- `space_hold.rs`: the hold is on Space, with Mini Properties, Select Next
  Mode or nothing there. Any other command on Space acts on the press. Mini
  Properties on another key acts on the press and has no hold any more.
- Tips: the tap and hold tip names Space for the hold, and a tip about an
  action with no key set is left out (`without_unset_keys`).
- After the swap Drop has no key, so holding Q to pause a tool
  (`drop_hold.rs`) is gone for those who take it, until they give Drop a key.
- Tests: `space_mode_keys.rs`, `space_tap_tests.rs`, `space_hold_tests.rs`.
  Clicked through with a real keyboard on Linux; not on a Mac.
