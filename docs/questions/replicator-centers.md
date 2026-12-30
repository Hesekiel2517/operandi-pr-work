# Instancer copies and their prototype's center

- **REPC-Q01 (answered 2026-12-28, CMC-02 to CMC-06).** When a prototype's
  center moves, its Instancer copies don't stay where they are: a moved
  center shifts each copy by minus (its size × its turn × the move), a
  turned center turns each copy the other way around its own point, and only
  the center as it is now counts. That is the default. Staying put is an
  option of ours, **Keep Copies in Place** on the Instancer, off to start
  with (the maintainer, 2026-12-28). With it on, the Instancer keeps a matrix
  per copied mesh (`duplication/replica_center.rs`); turning it off drops
  them in the same undo step. A mesh whose axes collapse (zero scale) can't
  be undone, so its copies move even with it on.
- **Known gap: Use Source Transforms (CMC-06).** With it on, a center edit
  should move nothing and the copies should follow the source item's own
  move. Operandi takes only the source's turn and scale, so with Keep Copies
  in Place off a moved center still shifts the copies, and moving the source
  item leaves them. Using the whole matrix would make copies in saved scenes
  jump and needs Convert to Instancer to allow for the source's position, so
  it wants its own change.
- **REPC-Q02 (open).** Not measured: a source with a parent, several sources
  in one Instancer, Mesh Paint copies, and dragging the center by hand.
  Nothing here is built on them.
