# The pure-Rust USD reader

Step 7 of the USD-friendly roadmap (#224, issue #231). Import can read USD
files through the [`openusd`](https://crates.io/crates/openusd) crate
instead of the C++ OpenUSD bridge, so it works on every platform without
building OpenUSD.

## How it fits in

- `crates/operandi-usd/src/read_rs.rs` is a port of the C++ reader
  (`bridge/operandi_usd_read.cpp`). It writes the same description
  (`StageData`: JSON plus numbered buffers), so `import.rs` builds the
  scene the same way from either reader.
- Feature `usd-reader-rs` turns it on; the app always does, so the
  workspace tests (and cloud CI) run its tests. In a build without `usd`
  (the C++ bridge), it is the import path. In a build with both, the C++ reader
  stays the default and `OPERANDI_USD_READER=rust` picks the Rust one.
- Export still goes through the C++ bridge (`usd` feature, Mac).
- Dependencies: `openusd` and `openusd-schemas` 0.9.0 (MIT), plus 25
  small permissively licensed crates (docs/DEPENDENCIES.md). Open a
  stage with `Stage::builder().schema_registry(openusd_schemas::schema_registry())`,
  or transforms read as identity.

## How it compares (2026-12-01)

On the Mac, both readers read 5,001 public sample files (usd-wg assets,
Kitchen Set, Apple's USDZ samples, ALab 2.3) and the descriptions were
compared field by field:

- 4,790 identical, 211 different, none failed in either reader.
- Reading all of them: C++ 43.7 s, Rust 68.7 s (about 1.6× slower).
  Importing the whole ALab scene: C++ 21.8 s, Rust 24.7 s, the same 8,586
  meshes in the same places.
- The fixtures agree exactly (`the_two_readers_agree_on_the_fixtures`).

What the differences were, and what happened to them:

| Difference | Who is right | Status |
| --- | --- | --- |
| Translate/rotate/scale breakdown present in Rust, absent or zero in C++ (double-precision rotate and scale ops) | Rust: C++'s XformCommonAPI read returns zero angles there; import checks the breakdown against the matrix and falls back to it | No change needed |
| MaterialX graph inputs and the terminal that are only a connection | C++ | Fixed |
| `payload = None` counted as a payload | C++ | Fixed |
| Picture paths through a symlinked folder | C++ (keeps the folder as opened) | Fixed |
| `upAxis = "X"` read as Y | C++ (passes the token on) | Fixed |
| A layer authoring typeName `__AnyType__` (34 ALab assembly files) hides the real type, so the prim is skipped | C++ | Open: needs a fix in the `openusd` crate |
| References to `.mtlx` files (OpenChessSet, 3 test assets): Rust can't open MaterialX files as layers, so those materials are missing | C++ (usdMtlx plugin) | Open: needs a MaterialX file-format layer |
| `ParticleField3DGaussianSplat` prims skipped (4 ALab files) | C++ knows the schema; neither imports splats from USD | Open, low value |

## Decision

The app turns `usd-reader-rs` on in every build (Jason, 2026-12-01), so
Windows and Linux import USD with it. The Mac's `usd` build keeps the C++
reader as the default until the two open gaps above are closed; then the
Rust reader can become the only one for import. Export stays on the C++
bridge.

The roadmap's later steps (origins, Reference item, override export, live
variants) are written against `StageData`, so they work with either reader;
both readers fill in each prim's composition arcs.
