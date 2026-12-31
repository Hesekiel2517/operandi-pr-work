# `selections/`: selection UI (app)

The Select tab, Select tab tools' dialogs, lasso selection, the Selection
Set dialog, and viewport picking tests. Core is
[`selections/`](../../../operandi-core/src/selections/README.md); picking
itself is in [`view/`](../view/README.md).

- `select_panel.rs`: the Select tab's drop-downs (the tab is a form).
- `select_tools_ui.rs`, `selection_set_dialog.rs`, `lasso.rs`.
- `convert_ui.rs`: Convert to another mode, and why nothing came out.
- Tests: `selection_ui_tests.rs` (picking, paint and lasso selection),
  `select_tab_tests.rs`, `lasso_ui_tests.rs`, `multi_active_tests.rs`,
  `taz_kits_ui_tests.rs`.
