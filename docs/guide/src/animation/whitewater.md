<!-- Operandi User Guide: Whitewater. Help ids: operandi.physics.whitewater.add, operandi.physics.whitewater.set. Provisional names and defaults: PHYS-Q27. -->
<!-- requires-feature: physics -->
# Whitewater

**Whitewater** adds spray, foam and bubbles to a simulated liquid. It is made where the liquid traps air, where a wave breaks at its crest, and where the liquid runs fast. Use it to make a splash, a breaking wave or a waterfall look wet and lively instead of like smooth glass.

Whitewater is a mesh item of its own that shows one point per particle. It follows its liquid frame by frame.

- **Spray** is in the air. It flies and falls.
- **Foam** is at the surface. It rides on the liquid and goes after a while.
- **Bubbles** are under the surface. They rise and are carried along by the liquid.

A particle changes kind as it moves: spray that lands becomes foam, and a bubble that reaches the surface becomes foam too.

## Add whitewater

1. Make a [liquid](sand-snow-liquids.md).
2. Select it and click **Add Whitewater** on its Material Body tab, or choose **Animate > Dynamics > Materials > Add Whitewater**.
3. Click **Simulate** on the solver's tab.

A new item named after the liquid (for example "Water Whitewater") appears and is selected. At the solver's start frame there is no whitewater yet.

Whitewater never pushes the liquid. So when you change a setting here, the liquid's frames stay as they are. The timeline's cache bar turns amber, and **Simulate** only makes the whitewater again, which is much faster than simulating the liquid. **Cancel** stops that like any simulation; the frames done keep their new whitewater.

## The Whitewater tab

**Whitewater**
- **Enable**: off makes no whitewater. The liquid is simulated as before.
- **Liquid**: the liquid it is made from.

**Where It Forms**
- **Wave Crest Rate**: how many particles a voxel of liquid makes a second at a wave crest.
- **Crest Sharpness From** and **To**: how sharp a crest has to be. Below **From** it makes nothing, from **To** on it makes its whole rate. 0 is flat water, about 3 is the edge of a thin sheet.
- **Trapped Air Rate**: how many particles a voxel makes a second where the liquid runs into itself.
- **Trapped Air From** and **To**: how hard the liquid has to run into itself, in metres a second.
- **Speed From** and **To**: liquid slower than **From** makes no whitewater at all, liquid at **To** or faster makes all of it.

**Behaviour**
- **Foam Lifetime From** and **To**: how many seconds foam lasts. Foam from slow liquid lasts the shorter time, foam from fast liquid the longer.
- **Buoyancy**: how hard bubbles rise, times gravity.
- **Bubble Drag**: how fast a bubble takes on the liquid's motion. More makes bubbles follow the liquid closely.
- **Spray Drag**: how fast the air slows spray down.

**Amount**
- **Most Particles**: no more whitewater is made while this many particles are there.
- **Seed**: another seed gives another whitewater of the same kind.

When you set a **From** above its **To**, the **To** moves up with it, and the other way round.

Under the rows the tab says how many particles there are at the frame shown, or why the whitewater makes nothing (for example when its liquid is switched off).

## Tips

- Too little whitewater: raise the two rates first, then lower **Speed From** and **Speed To**.
- Whitewater everywhere, even on calm water: raise **Speed From**, or raise **Crest Sharpness From**.
- A finer liquid (a smaller **Resolution**) makes more and finer whitewater, because there are more voxels to make it.
- Each point carries which kind it is, the way a [Particles](particles.md) item's points carry which mesh they show. An [Instancer](../duplicate/index.md) with the Whitewater item as its point source and three meshes shows the first on spray, the second on foam and the third on bubbles.
- A [Particle Surface](particle-surface.md) can wrap whitewater like any other points.
- Bodies of the solver keep whitewater out when the liquid's **Collide** is on: spray that hits a body is gone, foam and bubbles stay in front of it.

## Scripts

`operandi.physics.whitewater.add` (on the selected liquid) and `operandi.physics.whitewater.set attr:<setting> value:<v>` (enable, source, waveCrestRate, trappedAirRate, waveCrestFrom, waveCrestTo, trappedAirFrom, trappedAirTo, speedFrom, speedTo, foamLifetimeFrom, foamLifetimeTo, buoyancy, bubbleDrag, sprayDrag, maxParticles, seed). `operandi.physics.query` lists the whitewaters under `whitewaters`.

## Good to know

- Whitewater is saved in the scene's simulation cache (`.opsim`) with the liquid.
- A moving body doesn't push whitewater yet: what it moves over is gone.
- Whitewater has no size of its own yet, and it can't be shown as one kind only.
- Names, defaults and ranges are Operandi's own and may still change.

## Related

- [Sand, snow, soil and liquids](sand-snow-liquids.md)
- [Particle Surface](particle-surface.md)
