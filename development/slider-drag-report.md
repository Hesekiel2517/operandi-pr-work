# Colour dragging on the 47M-triangle bike

**A colour move took about half a second.** On the first run, all 48 drag steps missed 50 ms. Each warm move rebuilt 62 viewport mesh entries and sent 143 MiB of geometry to Metal. At the end of every move, 529 entries still held an older material.

| Gesture | Median | 95th percentile | Longest step | Release to final colour |
| --- | ---: | ---: | ---: | ---: |
| Diffuse Color swatch | 488 ms | 506 ms | 4,541 ms | 14.63 s |
| Picker Saturation strip | 507 ms | 514 ms | 522 ms | 15.27 s |

Stage 0 huge-scene harness on `6b7f81df1`, release build, M1 Max, Metal, 64 GiB, macOS 27.2.1. The full 47,239,614-triangle scene was framed in the 1440 × 900 test window. I chose the material covering the most geometry. Its 583 meshes contain 22,306,669 triangles, and each mesh has just that one tag. The test held the pointer down for 24 moves per widget, verified a changed scene colour on every move, and timed each event through viewport submission and GPU completion. These headless timings exclude the window compositor and display refresh. A second fresh import with profiling gave medians of 492 and 509 ms. The same gestures on a generated 200,000-triangle scene took about 15 ms each.

## Where a warm move goes

| Exclusive elapsed time on the frame thread, median over moves 2–24 | Swatch | Saturation |
| --- | ---: | ---: |
| Prepare and upload changed GPU mesh buffers | 277 ms | 283 ms |
| Prepare resident meshes, including waits for parallel work | 68 ms | 68 ms |
| Update and compare materials, including GPU material tables | 32 ms | 32 ms |
| Encode and submit the draw | 16 ms | 17 ms |
| Wait for submitted GPU work to finish | 55 ms | 68 ms |
| Other viewport work | 19 ms | 19 ms |
| UI and remaining frame work | 18 ms | 18 ms |
| Apply the edit command | 2 ms | 2 ms |

The upload row includes CPU packing and driver calls. The GPU wait is the remaining wait after submission. Background work can overlap these phases. The warm gestures compiled zero shaders. The first swatch move was a separate hitch. Of its 4.51 s in the profiled run, 4.04 s was inside the edit command and 21 ms was synchronous material shader compilation.

A small camera turn on the settled bike took **97 ms** with zero mesh builds and zero geometry upload. Dragging the unused Base Material took **130 ms** with the same zero counts. In the separate all-materials test, Metal allocation went from **2,665 to 6,679 MiB** and stayed there through the following orbit. The allocation increase is reproducible. Its cause is still open.

## Smallest fix to try

For opaque meshes with one uniform diffuse colour, keep the existing GPU geometry and give each draw a stable reference to its material colour. A colour-only command can then update that colour once and request a redraw. Preserve the compact vertex format and the existing rebuild path for edits that change geometry or how faces are shaded. This targets the measured rebuilds and uploads for both widgets. [Material invalidation](../crates/operandi-app/src/graphics/gpu_scene.rs) · [GPU buffer updates](../crates/operandi-app/src/graphics/gpu.rs)

The 97 ms redraw already exceeds the 50 ms target. Measure the colour update first. If redraw still dominates, the next experiment is to reuse the static view’s depth and shading during a drag and recolour the affected visible pixels. Before merging, repeat both drags on the same bike and machine. Compare p95 against 50 ms, check that the bike shows the current step while held, and compare release time, geometry traffic and settled Metal allocation.

To repeat the baseline from this worktree, set `OPERANDI_HUGE_MATERIALS_FILE` to the local OBJ path and run `development/timing/run-drag.sh slider-repeat`. Its exit code flags a p95 over 50 ms. For the phase timings, apply the [test instrumentation](timing/profile-overlay.patch) first.

Each run writes its per-step trace to `b-1.log` and its summary to `report.md` in the selected local output directory. [Rerun script](timing/run-drag.sh)
