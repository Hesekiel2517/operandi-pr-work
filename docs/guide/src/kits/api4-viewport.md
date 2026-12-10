<!-- help-ids: ; template: concept ; since: 0.1.0 -->
# API 4 recorded viewport tool

The Loom recording exercises the viewport's face picking and overlay drawing
with a saved tool reply. Run it from a source checkout.

```sh
cargo test --locked --workspace -- loom_
```

The test creates two blocks and sends a viewport press to the adapter. Operandi
finds the first anchor using the same cached surface as its built-in polygon
picker. The recording supplies a world-space point with handle ID `9`. The
host builds its depth-tested mark and resolves the next press on it to that ID.
The scene is unchanged. The installed-kit loader continues to enable API 1–3.

## Coordinates and lifetime

- Pointer coordinates are logical points measured from the top left of the
  captured view. Scene positions and distances are in metres. World rays use
  a unit direction and a finite distance interval.
- The viewport queries its cached displayed face triangles. A warming surface
  returns a pending result. A headless caller can query the polygon cages of
  a supplied scene snapshot without opening a window. Supply the host's
  hidden-face mask for items with hidden elements.
- A hit includes a world position and unit normal. A source polygon address
  is available when the host can verify a direct mapping, including an
  ordinary mesh instance with the same mesh stamp. Check the document
  revision and source basis before staging an edit. Copy the position or normal
  if you need them after the snapshot expires.
- Drawing uses one list of lines, rings, points and labels. World lines, rings
  and points can use the viewport's depth-tested pass. Labels and logical-point
  guides use the overlay pass. Use declared handle IDs for pickable primitives.
  The host checks the whole list before publishing it.
- The viewport adapter keeps one request in flight. It replaces queued motion
  with newer motion and preserves press and release order. It clears capture
  and drawing on cancel, capture loss, a scope change or an expired release.

## Decisions I made

The first slice handles faces and supplies transient overlay and input data.
It treats a changed mesh stamp as a stale source, including a position-only
change. It withholds source addresses for smooth surfaces and generated
geometry without a proven mapping. The fixture's channel edit is a proposal
for the document adapter. The worker and document adapters are needed for kit
activation, live edits, Apply, Drop and history.
