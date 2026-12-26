# Where a new item goes

- **NI-30 (open).** Where does the Items list's **Add Item** button put an
  item when a child is selected? Until it's measured it goes after the
  selected item, under the same parent (`Command::AddItem`, 2026-12-26).
- **NI-31 (open).** In which order does Create item place the new item among
  the top-level items? Until it's measured it goes after the top-level item
  the selection is in, or last (`editor/script_items.rs`, 2026-12-26).
