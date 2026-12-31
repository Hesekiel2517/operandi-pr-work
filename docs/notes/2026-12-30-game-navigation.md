## What's new

- **Game Navigation**, in the Game tools: walk through the scene with W, A, S and D and look round with the mouse. Fly, collision and speed are one key each, and in a Camera view you walk with the camera.

## Build log

- Game Navigation (Jason, 2026-12-30: "lets get those going"), from
  GAME-NAVIGATION.md (GNV-01..22): `operandi.view.gameNavigation`,
  `view/game_navigation.rs`.
- Keys, wheel and pointer are taken from the raw input while it is on, before
  any shortcut or control sees them. The Mac locks the pointer; elsewhere it goes
  back to the middle of the view after every move.
- A Camera view waits with writing the camera until you leave
  (`navigation_settled`).
- Ours: the mouse looks from the start, tool or not (GNV-16); the rest in
  `docs/questions/game-navigation.md`.
- Tests: `game_navigation_tests.rs`. The pointer lock needs a try by hand on each
  system.
- Its own rendered icon, `game-navigation`.
