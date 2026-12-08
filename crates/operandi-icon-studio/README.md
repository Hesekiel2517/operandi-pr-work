# operandi-icon-studio

A developer tool, not part of the app: renders Operandi's UI icons from
small 3D scenes with Cycles, so every icon shares one camera, light rig
and set of materials. The app ships only the finished PNGs
(`crates/operandi-app/assets/rendered-icons`).

- Read `tools/icon-studio/README.md` first. Icon scenes live in
  `tools/icon-studio/icons/<slug>.opscene`.
- `src/studio.rs`: the studio scene, materials and code-built `Sample`
  icons. `src/main.rs`: the command line.
- Render and install: `scripts/render-icons.sh --install` (needs Cycles,
  so it runs on the maintainer's Mac). It writes a contact sheet to show
  the maintainer; new artwork needs their approval.
- Test: `tests/studio.rs`.
- Change the shared look (camera, lights, materials) only with the
  maintainer's OK.
