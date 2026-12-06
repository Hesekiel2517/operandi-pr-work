# Physics GUI checklist (stages 0 and 1, branch physics-core)

For Jason or Codex (Claude can't click in Operandi). QA build:
`OPERANDI_PHYSICS=1 OPERANDI_USD=0 OPERANDI_HYDRA=0 scripts/bundle-dev.sh`
(physics is off by default).

1. New scene, Add a Cube, move it to Y 3 m. Add a second cube, scale it to
   10 × 0.2 × 10 at Y 0. Properties of the first: no **Physics** tab.
   Animate > Dynamics > Make Dynamic: the **Physics** tab appears with its
   rows and a **Dynamics Solver** item appears in Items. Make the floor a
   Collider. In a build without physics, Animate has no Dynamics menu.
2. Press play: the cube falls and lands on the floor; the cache bar under
   the ruler turns green as frames are reached. Stop, drag the time back
   and forth: the cube follows the cache, its Position fields still say
   3 m.
3. Select the Dynamics Solver: its tab has the solver rows and Simulate,
   Clear Cache, Bake to Keys. Simulate: frames count up; Cancel halfway
   keeps the green part. Simulate again finishes it.
4. Change the cube's Bounce to 0.8: the bar turns amber; play or Simulate
   again: it bounces.
5. Ctrl+Z the Bounce change: the old fall shows again without moving the
   time.
6. Save the scene: an `.opsim` file appears beside it; the title has no
   `*` after Simulate alone. Close, reopen: scrubbing shows the fall
   without simulating.
7. Bake to Keys on the solver: the cube gets position and rotation keys
   (timeline track), its Type turns Kinematic; one Ctrl+Z undoes it all.
8. Animate a third cube's Position X from frame 50 to 60 and Make Kinematic;
   Simulate; change its key at frame 60: the bar stays green before about
   frame 50 and turns amber after.
9. Physics tab on a Locator: Collider Size is available; on a mesh it is
   greyed. Start Velocity is greyed unless Type is Dynamic.
10. Add Dynamics Solver (solver tab), set the second cube's Solver to it:
    both solvers simulate; the timeline shows two bars on top of each other.
11. Solver Method AVBD: the cache turns amber; Simulate drops the cubes as
    with Rapier, a stack of eight cubes stands, and undo puts Rapier back.
12. Constraints (stage 2). Two dynamic cubes side by side at 3 m and a
    collider ceiling just above them. Select the left cube, then the right
    one, Animate > Dynamics > Add Hinge Constraint: a Constraint item sits
    between them with an axis cross, a long red X axis and dotted lines to
    both cubes; the Dynamics Constraint tab shows Body A Left, Body B Right.
    Ctrl+Z removes it.
13. Select one cube, Add Ball Constraint, move the constraint 1 m to the
    side: Simulate, the cube swings about it and the constraint rides with
    it. Switch the solver Method to AVBD: it swings the same way.
14. Select both cubes and the ceiling, Glue Touching Bodies: three Glue
    items; Simulate: the cubes hang. Turn Break Force on at 5 N on one
    glue: it breaks, the tab says "Broken at this frame", the cube falls.
15. A hinge with Motor on (90 °/s, 1000 N·m) to the world: the cube turns
    about the item's X axis; Limits on at -45° / 45°: it stops there.
    Save, reopen: the constraint and its settings come back.
16. Forces (stage 3). Four dynamic cubes on a collider floor. Animate >
    Dynamics > Add Wind Force: a Force item with an arrow along Y and two
    dotted lines; its Dynamics Force tab shows Type Wind, Strength 2 1/s,
    Speed 5 m/s. Rotate it 90° about Z: Simulate, the cubes slide sideways.
    Ctrl+Z removes the force.
17. Type Vortex: the arrow becomes a ring with a green axis; Simulate: the
    cubes turn around the item. Falloff Sphere, Size X 1 m: a dotted
    sphere; only cubes inside move. Invert: only the ones outside move.
18. All Dynamic Bodies off: the first cube's switch is on, only it moves.
    Type Turbulence, Seed 3: Simulate twice, the same motion both times.
19. Goal: a locator animated from 0 to 3 m on X over 48 frames; a cube's
    Physics tab Goal = that locator: Simulate, the cube follows it and
    bumps into the others. Goal Turns on and the locator rotated: the cube
    turns too. Goal on a Collider body: the Goal rows are greyed.
20. Events: drop a cube from 3 m onto the floor: a light tick appears above
    the cache bar where it lands. A breaking glue (step 14) gives a red
    tick. Save, reopen: force, goal and their settings come back.
