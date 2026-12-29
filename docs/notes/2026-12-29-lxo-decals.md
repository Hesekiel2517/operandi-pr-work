## What's new

- **Decals in LXO scenes** open at their own size and place. Pictures that
  were set to show once could come in spread over the whole mesh, covering
  the decals under them. The size and place of the group a decal sits in
  now count too.
- **Hidden items in LXO scenes**: an item shown or hidden in the last
  changes before saving opens that way.

## Build log

- #2928: a value set last sits in the file's `edit` action, over an older
  one in `setup`; texture layers, locators and gradients, the eye and the
  records kept for kits read only `setup` and `scene`, so a planar decal
  got its first projection, UV (LTL-141, 146, 160). `texture_import.rs`
  `settled`, `gradients`; `import_extras.rs` `eye`; `kept.rs`. A locator's
  size, turn and place follow the same rule.
- Groups above a locator count when they move, turn or scale (LTL-151,
  152): `moves_nothing` decides which groups the scene's Texture Group may
  stand in for.
- Tests: `saved_decals_keep_their_size_and_place` (two scenes made for it),
  `the_newest_action_decides_a_locators_values`,
  `groups_above_a_locator_move_it`,
  `the_edit_action_wins_over_an_older_setup_value`.
- Not built: a locator that ignores only part of its parents (LTL-153); the
  import report lists it. Not checked: the reporter's own scene.
