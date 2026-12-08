# operandi-preset-convert

A small command-line tool: a texture-set folder (optionally with an
exported node graph JSON) becomes a material `.oppreset`. The conversion
itself is `operandi_core::preset::convert`; this crate is the command
line and Library pack helpers.

```text
operandi-preset-convert <folder> --out <file.oppreset> [--graph <graph.json>] ...
```

- `src/main.rs`: arguments (the header lists them all). `src/pack.rs`:
  building Library packs.
- Used by `scripts/build-library-pack.sh` and
  `scripts/build-starter-pack.sh`.
- Tests: `tests/`.
