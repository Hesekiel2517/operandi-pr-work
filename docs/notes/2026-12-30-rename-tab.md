## What's new

- **Rename tab** in the Setup set: rename many items at once. Give them one name, search and replace, add numbers, add text to the start or end, cut characters off, change capitals or take out spaces. Each click is one undo step, and selected Shader Tree layers go along.

## Build log

- Rename tab (Jason, 2026-12-30: "lets get those going"), from RENAME.md
  (REN-01..14). Core `scene_items/rename_tools.rs`: `Command::RenameTool`, one
  undo step for the picked items and the listed Shader Tree layers. Commands
  `rename.*` have the reference's names, arguments and order. App
  `items/rename_tab.rs`: the fields (the `rename.fields` widget) and the
  handlers, which add the picked layers.
- Two items trading names no longer lose a joint's weights: names are given in
  two rounds when a new name is another renamed item's old one
  (`Scene::give_names`, which `rename_items` uses now).
- Ours: items and layers are renamed together (REN-02); clashes follow the
  Items list's rename (REN-12); left-out arguments take the fields' first
  values; prefix or suffix left out means suffix, start or end left out means
  end.
- Open: `docs/questions/rename-tab.md`.
- Tests: `tests/rename_tools.rs`, `rename_tab_tests.rs`.
