<!-- help-ids: Vertex Maps ; template: panel ; since: 0.1.1 -->
# Vertex Maps

The **Vertex Maps** panel lists every vertex map of the selected meshes,
grouped by kind: **Weight Maps**, **UV Maps**, **Morph Maps**, **Color
Maps**, **Normal Maps** and **Other Maps**. Add it to a panel group with
**+** > **Data Lists** > **Vertex Maps**.

## Parts

| Part | What it does |
|---|---|
| Kind rows | One row per kind. Click the triangle to close or open the kind. **Normal Maps** and **Other Maps** show only when a mesh has some. |
| Map rows | The maps of that kind, in their list order. The selected weight map, the current UV map, the picked color map and the picked morphs are highlighted. |
| **(new map)** | The last row of a kind. Click it to open **New Map…** with that kind chosen. |
| **New Map…** | Adds a weight map, a UV map, a relative or absolute morph map, or an RGB or RGBA color map to the selected meshes. |

## Several meshes at once

With more than one mesh selected, the list shows the maps of all of them
together. A name that several meshes share appears once.

- A new map goes on every selected mesh. If one of them already has a map
  of that kind by that name, the new one gets a number on all of them:
  **Weight (2)**, **Weight (3)** and so on. A morph and a weight map can
  share a name.
- Picking a map picks it on every selected mesh that has it. **Rename**,
  **Delete**, **Clear** and **Set Value…** change it on all of those, and
  leave meshes without it alone.
- To drag a map to another place, the mesh you selected last must have it.

A map you rename is no longer picked; click it to pick it again. Deleting
a picked map leaves nothing of its kind picked, except that the first UV
map left takes over from a deleted one.

## Common tasks

- **Select a weight map**: click it. Vertex Map falloffs and the weight
  tools use it. You can also pick it without this panel: open the mode
  bar's **Falloff** menu and choose a map under **Weight Map** at the
  bottom.
  **Control**-click (**Cmd**-click on a Mac) the selected one to unselect
  it.
- **Set weights by dragging**: with a weight map selected, press
  **Shift+W** and drag sideways. See
  [Edge Weight](../edge/edge-weight.md#on-a-weight-map).
- **Paint or erase weights with a brush**: select the weight map, click
  **Paint**, **Erase** or **Set Value** under **Paint Weights** in the
  **Setup** toolbox, then click a point or drag over several. With points,
  edges or polygons selected, the brush changes only those. With nothing
  selected, it changes any point it touches.
- **See painted weights on the surface**: select a weight map, then choose
  **Vertex Map** from the 3D viewport’s **Display** menu. This shading
  style colours the surface from the weights and updates as you paint or
  select another map. You can also use **Show Weight Maps** as an overlay
  with other shading styles.
- **Pick the UV map to work on**: click it, as in the **UV Maps** panel.
  Double-click it to open the **UV Editor** on it.
- **Unpick a map**: click its row beside the name, or **Control**-click it
  (**Cmd**-click on a Mac). For a UV map you can also right-click it and
  choose **Unpick**, or choose **(none)** in the UV view's map menu. See
  [With no UV map picked](#with-no-uv-map-picked).
- **Pick several maps**: **Shift**-click or **Control**-click (**Cmd**-click
  on a Mac) more maps.
- **Add a map**: click **New Map…**, choose a **Type**, type a **Name**
  and click **OK**. With **Init Value** on, a weight map starts with a
  **Value**, a color map with a **Color** and an absolute morph with each
  point's position. They go on
  [the selection](#start-a-map-from-the-selection), or on every point with
  nothing selected.
- **Change all of a weight map's values**: right-click it and open **Edit
  Values**. See [Edit weight map values](#edit-weight-map-values).
- **Empty a map**: right-click it and choose **Clear**. With points, edges
  or polygons selected, only their values go; with nothing selected, all of
  them do. See [Clear part of a map](#clear-part-of-a-map).
- **Rename a map**: click it, pause, and click it again, or right-click it
  and choose **Rename…**. One **Undo** takes it back.
- **Delete a map**: right-click it and choose **Delete**. The mesh's
  points stay; only the map goes.
- **Change the order of maps**: drag a map up or down within its kind, or
  right-click it and choose **Move Up** or **Move Down**. One **Undo**
  takes a move back. The order is saved with the scene and used when you
  export.

### Start a map from the selection

1. Select points, edges or polygons.
2. Click **New Map…**, choose a weight, color or absolute morph map and
   leave **Init Value** on.
3. Click **OK**.

The selected points, or the points of the selected edges or polygons,
start with the value. The other points have no value at all, which isn't
the same as 0. Only the current mode's selection counts.

- With nothing selected, and in **Items** mode, every point gets the
  value. In the point, edge and polygon modes, points that only hidden or
  locked polygons use are left out.
- With several meshes selected, a selection on any of them counts for all:
  a mesh where nothing is selected gets the map without values.
- Relative morphs and UV maps don't follow the selection.

## Clear part of a map

Select points, edges or polygons, right-click the map and choose **Clear**.
What you cleared has no value afterwards, which isn't the same as 0. The map
itself stays, and one **Undo** brings the values back.

- **Weight and morph maps** lose the values of the selected points, or of
  the selected edges' and polygons' points.
- **UV maps** lose them corner by corner. Selected polygons lose their own
  UVs, and their neighbors keep theirs. Selected points lose their UVs on
  every polygon around them, and selected edges on the polygons that have
  the edge.
- **Color maps** work like weight maps, and with polygons or edges selected
  the neighbors keep the color they had.

Only the current mode's selection counts: points you selected before
switching to **Polygon** mode don't. In **Item** mode, or with nothing
selected, the whole map is emptied, except at points where every polygon is
hidden. With several meshes selected and a selection on only some of them,
the others keep everything.

## Tangent basis maps

A tangent basis map stores which way a normal map's red and green point at
each polygon corner. Operandi works it out with MikkTSpace, the method most
game engines and bakers share.

1. Right-click a UV map and choose **Create Tangent Basis**. If several UV
   maps are picked, each gets one.
2. The new map has the UV map's name and is listed under **Other Maps**.

- The map doesn't follow later edits. After you change the mesh or its UVs,
  run **Create Tangent Basis** again; it replaces the old map.
- Only triangles and quads get values. Polygons with 5 or more sides don't.
- **Bevel** and some other tools refuse a mesh with this map, so make it
  last, or delete it and make it again.
- glTF, FBX and LXO files don't carry this map yet.

## Edit weight map values

Right-click a weight map and open **Edit Values** to change the whole map
at once. Each command opens a small form; click **OK** to run it. The map
you right-clicked becomes the selected weight map.

With points selected, only those points change. With nothing selected,
every point does. Selected edges and polygons stand for their points.
Points with no value stay empty, except in **Smooth**. One **Undo** takes
a command back.

Some settings change nothing, such as a **Cutoff** of 1 when every weight
is 1 already. The form then stays open and says why under **OK**. Change a
setting and click **OK** again.

| Command | What it does |
|---|---|
| **Clamp…** | Lowers every value above **Cutoff** to **Cutoff**. Lower values stay. |
| **Quantize…** | Rounds every value to the nearest multiple of **Amount**, so a smooth fade becomes steps. |
| **Jitter…** | Adds a random offset to every value, up to **Amount** either way. Each run is different. |
| **Cull…** | Removes every value below **Cutoff**. **Hollow Area** keeps a ring, one point wide, of low values around the ones that stay. |
| **Normalize…** | Spreads the values so the lowest becomes **Min** and the highest **Max**. If they are all the same, they all become **Max**. |
| **Smooth…** | Blends each value with the points next to it. **Amount** is how strongly, **Count** how many times. Empty points get a value. |
| **Math…** | Combines two maps and writes the result into this one. See below. |
| **Falloff Weight…** | Fills the map from the selected points outwards. See below. |

### Combine maps with Math

1. Right-click the weight map to write into, and choose **Edit Values** >
   **Math…**.
2. Choose an **Operation**: **Add**, **Multiply**, **Average**,
   **Subtract** (A minus B) or **Divide** (A by B).
3. Set **Amount**: 100 % replaces the old values with the result, 50 %
   goes halfway.
4. Choose **Source A** and **Source B**: weight maps or relative morph
   maps. For a morph, **Mode** picks the number to use: one of its
   components, its length (**Magnitude**), or its largest or smallest
   component.
5. Set each source's **Scale** and **Offset**. The offset is added to the
   value first, then the scale is applied.
6. Click **OK**.

Only points where a source has a value are written; the others keep what
they had. A source with no value on a point counts as 0 there. A point
where **Divide** would divide by 0 also keeps what it had.

### Fade out from a selection

1. Select the points, edges or polygons to start from.
2. Right-click the weight map to fill, and choose **Edit Values** >
   **Falloff Weight…**.
3. Set **Radius**: the weight is 100 % at the selection and falls evenly
   to 0 at this distance.
4. Leave **Use Connectivity** on to measure along the mesh's edges, so the
   weight stays on the connected part. Turn it off to measure in a straight
   line, across gaps too.
5. Click **OK**.

This replaces everything in the map: points out of reach end up with no
value. With nothing selected, every point gets 100 %.

### Mirror a weight map

Turn **Symmetry** on, right-click a weight map and open **Mirror…**.

- With **Destination** empty, the + side's values are copied to the − side.
  A value that exists on one side only is copied to the other.
- Type another weight map's name, or a new one, to write a flipped copy of
  the whole map into it. The map you right-clicked doesn't change, and the
  other values in the destination stay.
- With points selected, only the selected points copy across.

A weight map imported with different values per polygon at the same point
can't be changed by these commands yet. Operandi says so and leaves the
map alone.

## Morph maps

A morph map is a second shape for the same mesh: a smile on a face, a
door half open. A **relative** morph stores how far each point moves from
the mesh's own shape, so it follows along when you edit the mesh. An
**absolute** morph stores where each point is, and starts with the
selected points, or every point with nothing selected, where they are now.

### Shape a morph

1. Click **New Map…**, choose **Relative Morph Map** or **Absolute Morph
   Map**, name it and click **OK**. The new morph is picked.
   For an absolute morph, turn **Init Value** off to start with no
   stored points. A relative morph always starts empty.
2. Move, rotate, scale, sculpt or deform points as usual. The 3D views
   show the mesh in its morphed shape, and every change goes into the
   morph. The mesh's own shape doesn't move. Typed edits work the same
   way: **Set Position**, **Absolute Scale**, **Center**, **Align** and
   **Relax Mesh** start from the morphed points and write the morph.
3. To edit the mesh's own shape again, **Control**-click the morph (or
   right-click it and choose **Unpick**).

Points you never move keep no value in a relative morph, so they stay
with the mesh. Tools that add or remove geometry, such as **Bevel** or
adding a point, change the mesh's own shape even while a morph is picked.

### Pick morphs

- Click a morph to pick it. The views draw it and edits go to it.
- **Control**-click (**Cmd**-click on a Mac) adds another morph to the
  pick, or takes a picked one out. Edits go to the first morph you
  picked; the others stay as they are.
- The pick follows the name: select another mesh with a morph of the same
  name and that one is drawn and edited.

### Apply a morph

Right-click a morph and open **Apply Morph…**. **Amount** is how much of
it to add: 100 % adds all of it, 50 % half, -100 % the opposite.

- With no morph picked, it moves the mesh's own points.
- With a morph picked, it adds into that morph instead.
- Applying an absolute morph into a picked absolute morph moves each
  point Amount of the way toward the applied morph's position.

The morph you apply doesn't change.

### Mirror a morph

Turn **Symmetry** on, right-click a morph and open **Mirror…**. Each point
copies its morph value to its mirror partner across the symmetry plane:
a relative morph's move is flipped across the plane, an absolute morph's
position is reflected.

- With points selected, only the selected points copy across.
- With nothing selected, points on the + side copy to the − side, and a
  value that exists on one side only is copied to the other.
- **Destination** is the map to write into. Leave it empty to write into
  the same morph; type another morph's name to write into it (its other
  values stay), or a new name to make a new morph holding just the copies.

### Type a value

With a morph picked and points selected, right-click the picked morph and
open **Set Value…**. Choose a **Component** (**X**, **Y** or **Z**) and a
**Value**, then click **OK**. In a relative morph the other two
components become 0 on points that had no value; in an absolute morph
they keep the position they had.

### Push a morph outward

With a morph picked, right-click it and open **Morph Push…**. Type a
**Distance** and click **Apply**: every point of the morph moves out along the
mesh's surface by that much. A negative distance moves it in. The menu stays
open, so you can apply it again. With points, edges or polygons selected, only
those points move.

- **Absolute** replaces the move a point already has instead of adding to it.
- **Push Existing Directions** pushes a point farther along the move it
  already has. A point that doesn't have one still goes outward.
- **Angle Correction** pushes corners and folds farther than flat parts, so a
  pushed box keeps the same gap to every side.

To push by eye, click **Drag in View** instead: drag right in the view to push the
morph out, left to pull it in. A second drag goes on from the first, and
**Distance** in Tool Properties shows how far you are. **Q** ends it.

### Compare a morph with the mesh

A view can show the mesh without the morph and the morphed mesh over it. Open
**Viewport Properties** (**O**), go to **Active Meshes > Morph Cage** and set
**Drawing Style** to **Cage**. While a morph is picked, the mesh's own shape
stays solid, and three switches draw the morphed one over it:

- **Shade** fills it, see-through.
- **Wireframe** draws its edges.
- **Vector** draws a line from each moved point's old place to its new one.

Each switch has its own color and opacity. The solid mesh is only a picture:
clicking, selecting and dragging work on the morphed mesh. A mesh with
deformers or a Mesh Stack draws as usual.

Renders always show the mesh's own shape: a picked morph is a view for
editing.

### Morphs and modeling tools

Morphs stay with the mesh when you model:

- **Bevel** and **Extrude**: each new point copies its source point's
  values.
- **Subdivide**, **Join Averaged** and **Merge**: a new or welded point
  takes the average of its parent points. A parent with no value counts as
  not moved. A point whose average doesn't move it gets no value.
- **Join** (not averaged): the joined point keeps the last picked point's
  values.
- **Delete**, **Reduction**: the points that stay keep their values.
- **Spike**: the tip point gets no value in any morph.
- **Symmetry** (a tool run on both sides): each side's new points copy
  their own source points' values; nothing is mirrored across.
- **Symmetrize** and other mirrored copies: each new point gets its
  source's morph mirrored, so a move to the right becomes a move to the
  left. With **Topology** on, Symmetrize only moves points, and the morphs
  keep their values.

## Morphs in FBX and glTF files

Exporting to FBX writes each morph map as a blend shape, and exporting to
glTF writes each one as a morph target, in the list's order. Only the
points that move are written, and an absolute morph goes out as the
distance each point moves. Opening those files brings every blend shape
or morph target back as a relative morph map. A blend shape with
in-between shapes keeps only its full shape, and the import report names
it.

Each blend shape or morph target also carries its map's **Morph
Influence** strength at the current frame: 0 when the map has none, the
last one in the **Mesh Stack** when it has several, and 0 when that one
is turned off. Keys on a strength aren't written, and the export report
says so. Opening an FBX file gives every blend shape a Morph Influence
named after the mesh and the blend shape, at the file's strength, with
its animation as keys. A glTF file's weights come in the same way.

## Color maps

A color map stores a color on each point. An **RGB** map holds red, green
and blue; an **RGBA** map also holds alpha.

1. Click **New Map…**, choose **RGB Map** or **RGBA Map**, name it and
   click **OK**. The new map is picked. **Init Value** gives the
   selected points, or every point with nothing selected, the **Color**
   below it, light gray to start with; turn it off for an empty map.
2. To see it, choose **Vertex Map** from the 3D viewport's **Display**
   menu. The view shows the map you picked last, color or weight.
   Points with no color are black.
3. To type a value, select points, edges or polygons (with nothing
   selected, every point gets it), right-click the picked map and open
   **Set Value…**. Choose a **Component** (**R**, **G**, **B**, or **A**
   on an RGBA map) and a **Value**, then click **OK**. The other
   components become 0 on points that had no color. Where a polygon has
   its own color at one of the points, that color gets the value too.

To color a mesh, use the **Vertex Color** tool:

1. Pick the color map in the **Vertex Maps** list.
2. Select points, edges or polygons, or nothing for the whole mesh.
3. Choose **Vertex Color** in the **Game** tab's **Vertex Maps** section.
4. Set **Color**, then click in the 3D view, on the mesh or not. The
   selection takes the color, and follows each setting you change after
   that.
5. Turn on **Use Alpha** to write **Alpha** too. This needs an RGBA map;
   otherwise the map gets full alpha.
6. In **Polygon** mode, turn on **Discontinuous** to color only the
   selected polygons, so the color stops at their edges instead of
   blending into their neighbors.

With a falloff on, the color fades into what was there, black where a
point had no color.

To change the whole map at once, right-click the picked map and open
**Edit Values**. The numbers are for each component: red, green, blue, and
alpha on an RGBA map.

| Command | What it does |
|---|---|
| **Clamp…** | Lowers every component above **Cutoff** to **Cutoff**. |
| **Quantize…** | Rounds every component to the nearest multiple of **Amount**, so a smooth blend becomes flat steps. |
| **Jitter…** | Adds a random offset to every component, up to **Amount** either way. Each run is different. |
| **Smooth…** | Blends each point's color with the points next to it. **Amount** is how strongly, **Count** how many times. RGB maps only. |
| **Unify…** | Where a polygon has its own color at a point and it is within **Cutoff** of the point's color, removes the polygon's color, so the point's color shows there. |

With nothing selected they change the whole map. With polygons selected,
**Clamp**, **Quantize** and **Jitter** change the colors of the polygons'
points and the polygons' own colors; with points or edges selected, only
the points' colors. **Smooth** gives each point one color, so polygons lose
their own colors at the points it changes. **Unify** needs polygons
selected, or nothing.

Click a color map to pick it. **Control**-click (**Cmd**-click on a Mac)
adds a map to the pick or takes it out. With several picked, only the one
you picked first is shown and changed.

## With no UV map picked

Your UV maps stay on the mesh, and the 3D view keeps showing textures as
before. The mesh stays this way when you select another one, and when you
save and reopen the scene.

- The UV view shows an empty grid, and its map button says **(none)**.
- Commands that change, copy or export UVs, such as **Fit UVs** and
  **Pack UVs**, ask you to pick a map first.
- Commands that make UVs still work. **Unwrap** fills **Texture** and
  leaves it unpicked. **Project** fills **Texture** and picks it, and so
  does adding a new shape to the mesh.

## Map order

Maps keep the order a file gave them. A mesh imported from an FBX, LXO
or LWO file lists its maps as the file did, and saving, reopening
and exporting to FBX, LXO or LWO keep that order. A mesh with no order of
its own lists its maps by name; new maps go after the ones already in
order.

When a mesh has UV maps and you never picked one, **Texture** is picked if
the mesh has one, otherwise the first UV map in the list. A texture with no UV map set uses
the first UV map in the list.
- **Copy UVs from one map to another**: in the **UV Maps** panel,
  right-click a map and choose **Copy**, then right-click the other map
  and choose **Paste**. Copy always takes the whole map. Paste writes it
  all when nothing is selected; with polygons, points or edges selected
  it writes only theirs (a point gets every copy it has on both sides of
  a seam). Where a selected polygon shares a UV with an unselected
  neighbour, the neighbour's corner moves with it, so the neighbour
  stretches. Spots the copied map has no UVs for keep what they had. One
  **Undo** takes a Paste back.

## Find the other side of a UV seam

1. Open the **UV Editor** and switch to **Vertex** or **Edge** mode.
2. Click a lavender point or edge along a seam. The copy you click takes
   the selection color. The matching copy on the other island brightens.

You can change **UV Discontinuity** and **Seam Partner** under
**Preferences > Display > Colors > UV View**.

## Related

- [Properties panel](properties.md)
- [Items list](items-list.md)
