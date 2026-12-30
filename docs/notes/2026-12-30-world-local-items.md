## What's new

- **World** and **Local** in the Setup and Animation tool sets work on whole items as they should. **World** used to turn and scale everything around the middle of the scene; now it turns around the item you picked last, with the world's directions. Scale changes only the item's own size. Clicking the lit button turns it off.

## Build log

- World and Local buttons in Items mode (Jason, 2026-12-30: "lets get those
  going"), from WORLD-LOCAL.md (WLT-01..24). World is a new centre,
  `CenterMode::LastItem` with the Origin axes; its Scale goes into each item's
  own channels (`ItemEdit::AboutScaleOwn`). Local already was what the file
  measured. In component modes both are as before.
- `operandi.transform.axes world|local` switches a button on or off;
  `action center world axis` always turns World on (presets use it).
- The Action Center menu and its Item World and Item Local rows are unchanged.
- Open: `docs/questions/world-local.md`.
- Tests: `tests/world_local_items.rs` (the measured numbers), the toolbox tests.
