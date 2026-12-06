<!-- help-ids: operandi.physics.makeDynamic, operandi.physics.makeKinematic, operandi.physics.makeCollider, operandi.physics.remove, operandi.physics.set, operandi.physics.solver.add, operandi.physics.solver.set, operandi.physics.simulate, operandi.physics.clearCache, operandi.physics.bake, operandi.physics.query ; template: concept ; since: 0.1.0 -->
# Rigid-body physics

Physics drops, stacks and knocks over meshes and locators for you. A **Dynamics Solver** works out how they move frame by frame, and the timeline plays the result back like any other animation.

**Preview:** physics is only in builds made with it switched on, and its names and defaults may still change.

## Make bodies

1. Select the meshes or locators that should fall or be pushed.
2. Choose **Animate > Dynamics > Make Dynamic**.
3. Select the floor and anything else that should stay put, and choose **Make Collider**.
4. Select anything you animate yourself that should push the others, and choose **Make Kinematic**.

The first body you make also adds a **Dynamics Solver** item to the scene. A body has a **Physics** tab in **Properties** with its settings; **Remove Physics** there (or in the menu) makes it an ordinary item again, and the tab goes.

| Type | What moves it |
|---|---|
| **Dynamic** | The solver. It falls, collides and bounces. |
| **Kinematic** | Its own keys. It pushes dynamic bodies, and nothing pushes it. |
| **Collider** | Nothing. Dynamic bodies hit it. |

## Play and simulate

Press play on the timeline: the solver works out each new frame as playback reaches it. Dragging the current time only shows frames that are already worked out.

To work out the whole range at once, select the **Dynamics Solver** and click **Simulate**. The frames count up as they're done; **Cancel** stops and keeps them.

A thin bar under the timeline's ruler shows the cache: green frames are simulated, amber frames were simulated before your last change and are out of date, and an empty stretch has nothing yet.

The item's own position and rotation are where it starts. Physics never changes them, so moving a body at the first frame sets up the next run.

## Body settings

| Row | What it does |
|---|---|
| **Type** | Dynamic, Kinematic or Collider. |
| **Collision Shape** | The shape the solver uses. **Automatic** picks a box or sphere when the mesh is one, otherwise its convex hull. **Mesh** follows every polygon, and only works for bodies that never fall. **Convex Decomposition** follows a hollow mesh, such as a cup, with convex pieces. |
| **Mass Mode**, **Density**, **Mass** | Weigh the body by its density and size, or give its mass. |
| **Friction** | 0 slides freely; 1 grips. |
| **Bounce** | 0 stops dead; 1 bounces back fully. |
| **Start Velocity**, **Start Spin** | How fast it moves and turns at the first frame. |
| **Allow Sleep** | A body at rest stops being worked out until something touches it, which saves time. |
| **Collider Size** | A locator body's size. A mesh's shape comes from its points. |
| **Solver** | Which Dynamics Solver moves it, when the scene has more than one. |

The item's scale is part of its shape: a box scaled up twice is twice as big to the solver.

## Solver settings

| Row | What it does |
|---|---|
| **Enable** | A disabled solver moves nothing. |
| **Method** | How the solver works out contacts. **Rapier**, the default, suits most scenes. **AVBD** keeps tall stacks and a heavy body on a light one steady; it ignores **Bounce** for now. Switching makes the cache out of date. |
| **Start Frame**, **End Frame** | The frames it covers. **Scene Range** follows the scene's time range. |
| **Substeps** | Steps per frame. Raise it for fast or small bodies that pass through each other. |
| **Iterations** | Contact passes per step. Raise it when tall stacks wobble. |
| **Gravity** | In m/s². |
| **Checkpoint Every** | How often the solver keeps its full state, so a change late in the range doesn't start over from the first frame. |

With several solvers, each frame is worked out solver by solver in the order they are in the Items list.

## Keep the result

- **Saving** the scene also writes its cache next to it, as a file with the same name ending in `.opsim`. Opening the scene reads it back. Keep the two files together; to share a result, share both.
- **Bake to Keys** turns the simulated motion of every dynamic body into position and rotation keys, as one undo step. The baked bodies become Kinematic, so they follow their keys and still push the others.
- **Clear Cache** throws away every simulated frame.

Changing a body or the solver makes the cache out of date. Changing a kinematic body's keys only makes the frames from the first changed one on out of date.

## Related

- [Time settings](time-settings.md)
- [Channel panel](channel-panel.md)
