# `menus/`: menu bar, pie menus and pop-up menus (app)

The menu bar (drawn from `menu.*` forms), native macOS menus, the Help
menu, the Cmd+click modeling pop-up, and pie menus (eight commands around
the pointer on a held key, also defined as forms).

## Start here

- `menu_forms.rs`: the whole menu bar as forms, live lists, `{title}`
  placeholders.
- `app_menu.rs`: platform menu descriptions and routing.
- `native_menu.rs` (+ `native_menu_titles.rs`, `menu_shortcut_text.rs`):
  the AppKit adapter; compiled out on Windows and Linux.
- `pie_menu.rs`: the pie widget and gesture. `pie_forms.rs`: pies from
  forms and `operandi.pie.*`.
- `modeling_menu.rs`, `help_menu.rs`.
- `menu_snapshots/`: text snapshots of each menu, checked by the tests.

Menu and pie definitions live in `assets/forms/menu.*.json` and
`pie.*.json`.

## Testing

`menu_forms_tests.rs` (including the snapshots), `pie_menu_tests.rs`,
`pie_engine_tests.rs`, `handle_style_menu_tests.rs`. The User Guide's
menu pages are checked against the menu model too
(`commands/guide_menus_tests.rs`).

## Gotchas

- Menu and pie JSON order is what users see. Never sort it.
- A menu change usually needs a snapshot update and a guide page update in
  the same branch.
- Both Help links send the build's Cargo features to the Guide. Add new
  feature names used by Guide page markers in `help_menu.rs`.
