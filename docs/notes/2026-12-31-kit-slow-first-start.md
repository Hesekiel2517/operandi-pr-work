## What's new

- A **kit** that is slow to start the first time, for example right after an
  update, now gets the time it needs instead of being turned off.

## Build log

- A kit with a program of its own had 5 seconds to start (`STARTUP` in
  `operandi-kit-host/src/workers.rs`); now 90. On the Mac, two kit tests ran
  out of time on the first start of a fresh app copy in the dec31-d merge
  check, then passed in about a second. Nothing waits for the limit, and a kit
  that quits is still noticed at once. Test:
  `a_kit_that_starts_slowly_still_runs_with_the_app_program`
  (`scripts/kit-compat.sh`). Not rerun on a cold Mac.
- The tests with the app program stop at once, with the reason, when a kit
  fails to start. Before, they waited a minute and said only "Starting".
