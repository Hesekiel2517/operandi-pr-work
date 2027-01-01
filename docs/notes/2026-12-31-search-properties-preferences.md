## What's new

- **Properties** and **Preferences** have a search field at the top. Type a
  word or two, and the matching settings from every tab or page show in one
  list, ready to change. Click a tab's name in the list to go there.

## Build log

- Search in Properties and Preferences (UIC-335, asked on the bug report
  channel; the maintainer's go and layout, 2026-12-31, branch
  search-properties-preferences). `form/find_rows.rs` draws every page unseen
  and moves the matching rows into the results; `window_layout/search_field.rs` is
  the field. Lists, pictures and notes that aren't rows (the vertex map
  list, tags, a kit's row of buttons) aren't found. The magnifying glass is
  drawn in code, like the viewport header's Zoom. Tests:
  `property_search_tests.rs`. Not hand-checked on a Mac.
