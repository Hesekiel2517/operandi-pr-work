## What's new

- For kits: `operandi.scene_snapshot(transforms=True)` gives the camera,
  lights and meshes where links, constraints and expressions put them, the
  same places as the full snapshot. It gave their places from before the
  rig.

## Build log

- The answer reads `Editor::posed_on` (the rig, no Mesh Stacks) instead of
  the document. #2988, branch snapshot-transforms-rig.
  `command_registry/scene_snapshot.rs`, `meshops/evaluate.rs`. Tests:
  `transforms_follow_*`.
