## Build log

- Two tests that failed now and then beside other tests, and made the bug
  fixer drop good fixes (#3074, #3077; branch steady-two-tests). Tests only,
  the app does the same as before.
  `lights_sharing_a_file_share_one_table_after_the_records` used a light file
  that another test loads again, which makes a new table; it now has its own
  copy. `python_run_is_refused_when_its_wait_is_over` was refused when any
  other test's script was running, since one process has one Python; a script
  started in a test build now waits its turn (`commands/python_ui.rs`
  `start_script`). Not covered: a kit's job queued by `start_next_job` still
  gives up when another test's script runs.
