## Build log

- `layouts.rs` `apply_layout_doc` split, no behaviour change: reading each
  view's camera and look is `view_states`, the open command and the toolbox
  tab are `open_layout_tools`. Off the function-size allowlist.
