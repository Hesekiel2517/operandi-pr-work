## What's new

- **Timeline** stays with its layout. Opening it in **Animate** no longer
  leaves it on screen when you go back to **Model**, and each layout
  remembers whether you had it open and how high it was.

## Build log

- UIC-195, UIC-198, UIC-199 (reported by a kit author, 2026-12-30; branch
  layout-timeline). The strip was one app-wide switch that Animate's open
  command turned on. `Live` and `WindowLayout` now hold a `TimelineState`; the
  file only when it differs from what the open command shows.
  Tests: `uic195_…` and `uic199_…timeline` in `layouts_tests.rs`.
