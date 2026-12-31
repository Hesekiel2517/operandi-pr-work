## What's new

- You can now unpick a UV map. In the **Vertex Maps** list, click beside its name, Ctrl-click it (Cmd-click on a Mac), or right-click it and choose **Unpick**. The UV view's map menu has **(none)**.
- A click beside the name also unpicks weight, morph and color maps.

## Build log

- No UV map selected (CUM-20..35, Greg 12-29): `UvMapEdit::LetGo`, stored as an empty `current_uv_map`; `uv_maps.rs` `selected_map` is what lists and the UV view show, `current_map` still falls back to Texture for what makes UVs or draws in 3D. Tests: `uv_map_let_go.rs`, `the_selected_uv_map_can_be_let_go_of`.
- Differences: a click on the name never lets go, it keeps UIC-39's rename (CUM-21); the right-click menu has Unpick, as for morphs (CUM-25). The UV buttons (Fit and the rest) aren't greyed, they say to click a map (CUM-30). Not built: a new shape's UVs still go to Texture when another UV map is picked (CUM-34). Open questions: `docs/questions/uv-map-unpick.md`.
