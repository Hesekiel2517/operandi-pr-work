# operandi-files

Operandi's one safe file writer. Every save of a scene, image, export or
bake goes through `write_atomic` or `write_atomic_with`: the new contents
go to a uniquely named temporary file beside the destination, are flushed
to disk, then renamed over the old file. A save either fully replaces the
old file or leaves it untouched.

- Also: `read_whole(path, limit)` (read with a size cap) and `size_text`.
- `refuse_next_write_on_this_thread` lets tests simulate a failed save.
- Rule: don't write user files any other way. A new save path should call
  this crate.
- Tests are at the bottom of `src/lib.rs`. `scripts/check-fast.sh` runs
  them when this crate changed.
