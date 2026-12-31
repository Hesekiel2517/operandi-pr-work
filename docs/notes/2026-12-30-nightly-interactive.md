## Build log

- The Mac's 5 AM huge-scene nightly timed the picture fills about 30%
  slower than the same test started by hand (scene b first_picture 5.4 to
  6.5 s against 4.4 to 4.9 s), at any hour. Cause: its launchd job had
  `ProcessType` `Standard`, which is launchd's default and holds a job
  back (the test ran at priority 20, by hand 31). The installer
  (`scripts/huge-scene-nightly-install.sh`) now writes `Interactive`.
  Takes effect when the installer is run again on the Mac (needs Jason's
  OK). Not yet confirmed with a run under the new setting.
  `scripts/nightly-install.sh` and `scripts/tester-install.sh` also use
  `Standard`; untouched here, they don't check timings against limits.
