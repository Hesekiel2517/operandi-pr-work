## Build log

- A Photometric light keeps the same full path however its IES file was
  asked for (follow-up to #2704, branch photometry-path-one-place).
  `Command::LoadPhotometry` in `editor/dispatch_items.rs` makes the path
  absolute; `light.photometryFile` no longer does it separately. Windows
  also works out the ".." parts of a path, which failed
  `photometry_chosen_loads_the_file` and
  `a_command_loads_a_photometry_file` in the nightly Windows run; the tests
  now expect `std::path::absolute`. Test:
  `a_relative_photometry_path_is_made_absolute`, now also for the command
  dispatched directly.
