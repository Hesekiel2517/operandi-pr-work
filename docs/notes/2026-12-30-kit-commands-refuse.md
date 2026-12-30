## What's new

- **Kits and scripts hear about failed commands**: 46 commands that refused a
  value or a name only said so on the status line, and the script carried on
  as if they had worked. They now raise an error in the script.

## Build log

- Found by running about 500 command lines with bad values from a kit
  (2026-12-30, after a kit author's report on image commands, branch
  clip-ids-for-kits). The handlers set `status`; they now call `refuse`, which
  also marks the line as failed. Other commands read by the same handlers
  are covered too. Test: `a_refused_line_fails_for_the_script_that_ran_it`.
