## What's new

- The **Merge Meshes** step can merge a whole group: add the group under **Source** and turn on **Merge Hierarchy**. Meshes you add to the group later join by themselves.
- **Mesh Layer** in **Merge Meshes** merges a mesh as it is after one step of its own Mesh Stack, or its **Base Mesh**, instead of the finished result.
- The **Source** list of **Merge Meshes** reads from the bottom up, with the numbers **Index** uses. A mesh you add comes in first.

## Build log

- GitHub #3034, measured rules MMS-01..71 (MERGE-SOURCES.md). `meshops/merge_sources.rs`: which meshes the links stand for, their order, each mesh once, and the Mesh Layer; `OpDef::links_of` tells an op whose stack it's on, `StackRuntime::resolve` takes the layer. Changed on the way: children now come right after their parent (they came level by level), a mesh linked twice counts once in **Index**, and a child of the source that is the target itself is left out instead of making a loop.
- Ours, not the reference's: MMS-24 (a target in its own group is skipped), MMS-25 (a new child joins at once), MMS-48 (import keeps the layer). Group Locators stay allowed as sources, as before (the reference refuses them, MMS-02).
- Mesh Layer is saved in the value `filterIdent`, which was always there, as `<item id>:<step id>`; no scene version. An older Operandi keeps it but merges the finished mesh. LXO import doesn't read mesh operations yet, so MMS-60/61 aren't built. Open: `docs/questions/merge-meshes-sources.md`.
- Known limit: File > Import doesn't bring item groups along (older gap), so a group link in an imported scene adds nothing.
- Tests: `tests/merge_sources.rs`, `merge_meshes_offers_groups_and_layers`. Not hand-checked.
