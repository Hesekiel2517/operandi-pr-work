# USD direction: USD-friendly, not USD-native

Agreed by the maintainer, 2026-11-30 (roadmap #224, this note is step 1,
#225). Read this before changing how Operandi reads or writes USD, or before
adding USD data to an item. What USD covers today is in
[USD_STATUS.md](USD_STATUS.md); how the scene is stored is in
[DATA_MODEL.md](DATA_MODEL.md).

## The decision

Operandi's own Rust scene stays the thing you edit, and `.opscene` stays
the native file. There is **no USD stage inside Operandi**, and `.usda` is
**not** going to become the native format.

Why: everything that makes Operandi fast and safe to edit depends on the
Rust scene.

- **Undo** is a snapshot of the whole scene before and after each step,
  with unchanged meshes shared between snapshots (DATA_MODEL.md, "Undo and
  history"). A USD stage has no cheap snapshot like that; undo would need
  its own edit log for every tool.
- **Points are f64.** USD stores points as 32-bit floats. Big scenes and
  precise modelling would lose accuracy on every edit.
- **N-gons with per-polygon tags, parts, selection sets and maps** are
  first-class in the Rust mesh. In USD most of these become primvars and
  GeomSubsets that would have to be rebuilt after every topology change.
- **The Mesh Stack** (procedural steps on a mesh) has no USD equivalent.
- **Drags on 100k+ polygon meshes run in about 16 ms a frame**, because
  tools patch only what changed. Going through USD's attribute API for
  every point every frame would not keep up.

Swapping the scene for a USD stage would mean rewriting the core, for a
result that edits slower and stores less.

## What "USD-friendly" means instead

Operandi works well inside a USD pipeline without being USD inside. This
is the hybrid pattern big DCCs use: their own scene for editing, USD at the
edges.

1. **What we write is clean, standard USD** (step 2, #226): it passes the
   OpenUSD validators, opens in usdview, Houdini, Maya and Blender, every
   model prim has a sensible `kind`, and geometry carries `extent`.
2. **Imported items remember where they came from** (step 3, #227): the
   file, the prim path and the composition arc that brought them in.
3. **A Reference item** (step 4, #228) links a USD file into the scene
   instead of copying it, and is written back out as a reference arc.
4. **Override export** (step 5, #229) saves only what you changed, as a USD
   layer of `over`s on top of the original files.
5. **Variants and payloads stay live** (step 6, #230): a variant picker and
   payload load/unload instead of baking the defaults in at import.
6. **A pure-Rust USD reader** (step 7, #231) so import works on every
   platform without the C++ OpenUSD build.

## An item's USD origin (step 3)

Items imported from USD get one new optional field. Items made in Operandi
don't have it, and behave exactly as today.

```rust
/// Where an imported item came from in USD (Item::usd_origin).
pub struct UsdOrigin {
    /// The file that was opened (the stage's root layer), as an asset
    /// path. Saved relative to the .opscene when it is below the same
    /// folder, so a project folder can move.
    pub file: String,
    /// The prim's path on that composed stage, e.g. "/World/Set/Chair_01".
    pub prim: String,
    /// The arcs that brought the prim in, outermost first. Empty when the
    /// prim is defined in the opened file itself.
    pub arcs: Vec<UsdArc>,
}

pub enum UsdArc {
    /// From a sublayer of the opened file.
    Sublayer { layer: String },
    /// Through a reference or a payload: the file (empty for an internal
    /// reference) and the prim it targets in that file.
    Reference { asset: String, prim: String },
    Payload { asset: String, prim: String },
    /// Under a variant set's selection.
    Variant { set: String, selection: String },
}
```

Only the composition arcs that change where a prim's opinions live are
recorded (sublayer, reference, payload, variant). Inherits and specializes
are left out: they don't move the prim, and steps 4 to 6 don't need them.

The field is saved in the `.opscene` with a new file version (the current
version is **82**, item shear; step 3 takes the next free number) and
written only for scenes that have imported items, so other scenes keep
their lower version and still open in older builds
(DATA_MODEL.md, "Rules of thumb").

What happens to it:

| Action | The origin |
| --- | --- |
| Save and reopen | Kept, exactly. |
| Undo and redo | Kept: it is part of the scene snapshot like any field. |
| Move, rename, reparent, edit the mesh | Kept. The item is still that prim; step 5 writes these changes as overrides. |
| Cut and paste, paste into another scene | Kept: there is still one item standing for the prim. |
| Duplicate, copy and paste in the same scene, Mesh Instance | The copy gets **no** origin. It is a new item, not the same prim, and is written in full. |
| Delete | Goes with the item. The scene keeps a short list of deleted origins so override export can write those prims as deactivated (step 5). Undo puts the item and its origin back. |
| Merge items, or Make Local on a Reference (step 4) | The result is a new item with no origin. |

Users can see an item's origin as a read-only line in Properties, e.g.
"From USD: set.usd, /World/Set/Chair_01 (reference to chair.usd)".

## Prim paths

USD names must be letters, digits and `_`, not starting with a digit.
Operandi names can be anything.

- **Full export (today):** every item is written under `/root` as an
  `Xform`, with its mesh, camera or light as a child prim of the same name.
  Names are made safe (other characters become `_`, an empty name is `_`),
  and when two siblings end up with the same name the later one gets a
  number added (`Box`, `Box2`, `Box3`), in Items list order. The item's real
  name is kept in customData (`operandi:name`) so it comes back on import.
  This stays as it is.
- **Items with an origin** keep their origin prim path in override export
  (step 5): an override has to land on the prim it overrides, so a rename
  in Operandi changes the item's name but not the prim path. The export report says which items were renamed.
- **Stability:** the same scene always exports to the same paths, because
  clashes are settled in list order. Changing the list order or adding a
  same-named sibling can renumber the later ones; anything a pipeline must
  rely on should have a unique name.

## What stays Operandi-only

Some things have no USD counterpart. They are either carried in namespaced
data that other tools ignore, or not written at all:

| Data | In USD |
| --- | --- |
| Map, selection set and blend shape names, edge selection sets, map types and other details import needs to rebuild the scene exactly | customData under `operandi` / `operandi:*` keys, and primvars and GeomSubset families named `operandi:*`. Other tools ignore them; the file stays valid. |
| f64 points | Written as 32-bit floats (USD's `point3f[]`). Exact round trips need the `.opscene`. |
| Mesh Stack recipes, deformers, rigs beyond UsdSkel | Not written: the evaluated mesh is exported. |
| Session ids, undo history, view state | Never written (they aren't in the `.opscene` either). |
| Kits | Skipped and reported, as today. |

Rule: Operandi-only data must never stop another tool from opening the
file. Anything new goes under an `operandi` namespace and is optional on
import.

## Related

- [USD_STATUS.md](USD_STATUS.md): what each USD feature does today, both
  ways, with tests.
- [DATA_MODEL.md](DATA_MODEL.md): the Rust scene and the `.opscene` file.
- [BEHAVIOR-USD-IMPORT.md](BEHAVIOR-USD-IMPORT.md): how import builds a
  scene.
- Roadmap tracker: issue #224.
