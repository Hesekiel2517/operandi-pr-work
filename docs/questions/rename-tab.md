# Rename tab: open questions

The rules are RENAME.md (REN-01..14).

- **REN-Q1 Groups.** REN-01 renames item groups too. Clicking a group in our
  Groups panel also selects its items, and the click is remembered after you
  select something else, so the tab can't tell "rename the group" from "rename
  its items". Until that is decided, the tab renames items and Shader Tree
  layers, and a group is renamed in the Groups panel.
- **REN-Q2 Environment layers.** Layers under an Environment are not renamed by
  the tab; double-click them in the Shader Tree.
- **REN-Q3 File paths and vertex maps.** `type:filePath` and `type:vertexMap`
  are refused with a message. What they do is not measured.
