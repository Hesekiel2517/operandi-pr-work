## What's new

- Spray, foam and bubbles stay inside a glass or any other thin-walled
  container made of a mesh, as the liquid does. Before, they went straight
  through its wall and fell away or lay outside it.

## Build log

- Whitewater asked only whether a particle's new place is inside a body
  (`Solid::holds`); a mesh with no inside holds no point. Now each step's
  way is also cast against the colliders (`Solid::crossing`,
  `WhitewaterWorld::crosses`): spray lands on the wall, foam and bubbles
  slide along it. New particles are made only on the liquid's own side of
  a wall that goes through their voxel (`LiquidField::centre`).
- Test: `a_thin_walled_glass_holds_its_whitewater` (3,123 particles
  outside the glass after 6 frames without the change, none with it).
- Showcase probe "beer": its head bubbles emit from the foam; 41,000 of
  its 60,000 were outside the glass and falling, so the budget ran out.
