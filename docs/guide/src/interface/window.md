<!-- help-ids: operandi.workPlane.alignToScreen, operandi.workPlane.tool, operandi.workPlane.addBookmark, operandi.workPlane.useBookmark, operandi.workPlane.renameBookmark, operandi.workPlane.removeBookmark, Interface, 3D View, operandi.help.whatsThis, viewport.split, viewport.maximize, viewport.detach, operandi.viewport.close, operandi.workPlane.alignToGeometry, operandi.workPlane.alignToSelection, operandi.workPlane.alignToView, operandi.workPlane.offsetToSurface, operandi.workPlane.reset, operandi.workPlane.walk, operandi.workPlane.rotate, operandi.workPlane.offset, operandi.workPlane.edit, operandi.workPlane.matchPosition, operandi.workPlane.matchRotation, operandi.workPlane.matchItemPosition, operandi.workPlane.matchItemRotation, operandi.workPlane.matchCenterPosition, operandi.workPlane.matchCenterRotation, operandi.workPlane.matchPivotPosition, operandi.workPlane.matchPivotRotation ; template: panel ; since: 0.1.0 -->
# Interface

The Operandi window has the same parts every time you open it: tools on
the left, your scene in the middle, lists and settings on the right, and a
bar of modes along the bottom.

![The Operandi window with numbered parts](../images/window.png)

This is the window on a Mac, with the default **Model** tool set, a new
scene, no tool active and nothing selected. **Show Work Plane** is set
to **Always** in **Viewport Properties** and **Work Plane Opacity** raised to 60% so the work plane shows. The
numbers match the list below.

## Parts of the window

The window's title names the build you are running, as the version and a
short code in brackets, then the scene's file. Quote that code when you
report a problem.

1. **Zone buttons**: at the right end of the **Mode bar**, one button each
   for the left, lower and right zones around the views. They are always
   there, so a hidden zone comes back with one click. See
   [Windows pie](windows-pie.md).
2. **Tool sets**: the set buttons at the left end of the **Mode bar**,
   right above the **Toolbox**, one small picture each: a cube for
   **Model**, an unfolded cube for **UV**, a brush for **Brush**, a bone
   for **Setup**, a stopwatch for **Animation**, a wrench for
   **Workbench** and a game controller for **Game**. Hover a button to
   see its set's name; the current set's button is highlighted. Click one
   to fill the **Tool Tabs** with that kind of work's tools. The rest of
   the window stays as it is. When the toolbox column is too narrow for
   every set, the ones that don't fit move into a **▾** button at the end
   of the sets: click it to pick one. To switch to the next set at once, press **Option+Tab**
   on a Mac or **Control+Page Down** on Windows and Linux. For the
   previous set, press **Option+Shift+Tab** or **Control+Page Up**. Both
   wrap round at the ends.
   The **Setup** tab in the **Setup** set also has **Locator** (adds a Locator,
   **L**; the **Animation** set has it too), the **Match** buttons and a
   **Work Plane** row. For **Match**, **Position**, **Rotation** and
   **Scale**, select the items to change, then the item to match last:
   the others take its world position, rotation and scale (or just the
   one you clicked), in one undo step. **Align to Selection** and
   **Reset** in the **Work Plane** row do what the same buttons in the
   work plane settings do.
3. **Tool Tabs**: a strip of tabs (**Create**, **Select**, **Deform**, …)
   beside the **Toolbox**, on the side facing the views. It shows while
   the pointer is over the tool bar, floating over the edge of the view,
   and hides again a moment after you move away; a thin line marks the
   edge while it is hidden. Click a tab to fill the **Toolbox** with that
   family of tools. From the keyboard, **Control+Tab** opens the next tab
   down and **Control+Shift+Tab** the one above; at the end they wrap
   round to the other end. The tab opens as soon as you press the keys,
   even while the strip is hidden, and the tool you are using stays
   active. See [The tool bar](tool-bar.md).
4. **Panel-group tabs**: click a tab (**Items**, **Shader Tree**,
   **Groups**, **Mesh Stack**) to choose which list fills this panel; the
   **+** adds another one. From the keyboard, hold **Control+Shift** with
   the pointer over a panel: **Page Up** opens its next tab, **Page Down**
   the one before, **Home** the first and **End** the last. A 3D or UV view
   docked with others as tabs works the same way.
5. **Transform tools**: **Transform**, **Move**, **Rotate** and **Scale**,
   the tools you use most. Their keys are **Y**, **W**, **E** and **R**,
   and they work in every tool bar mode, though this row shows only in
   **Open**.
   Every tool set shares this one row; the **Setup** and **Animation** sets
   add **World** and **Local** (where the tools pivot) just below it.
6. **View dot**: drag it to move this view or tear it off into its own
   window. Right-click it for the view's frame menu.
7. **View header**: pick the view's camera (**Perspective**, **Top**,
   **Front**, …), its look, and what it shows. **Camera** looks through
   a camera as it renders, turned the same way: a camera rotated about
   its own aim shows the view tilted to match. Its sub-menu picks the
   camera: **(Current Selection)** follows the selected camera,
   **(Render Camera)** follows the scene's render camera even when
   another camera becomes it, and below them every camera is listed by
   name. **Light** looks through a light the same way.
8. **Navigation buttons**: drag these to pan, turn and zoom the view, fill
   the window with it, or open its settings (the gear). The settings,
   **Viewport Properties**, also open with **O** over a view: the panel
   then opens centred on the pointer, as tall as its tab needs, up to
   nearly the window's height. The active tab has an accent-coloured name
   and a thin accent line on its right edge.
9. **Toolbox**: click a tool to start using it. The buttons at the top
   (**Mesh Cleanup...**, **New Mesh**) are always there. **New Mesh** adds
   an empty mesh item to the **Items list** and selects it, ready to model
   into: just above the selected item, or at the bottom of the list when
   nothing is selected. Press **N** anywhere to do the same; a tool in use
   is dropped first, keeping what it did.
10. **Items list**: every item in your scene. Click one to select it; click
    the eye to hide or show it. A new scene starts with a **Mesh**, a
    **Camera** and a **Directional Light**. Right-click an item for more:
    **Duplicate** opens a submenu with **Duplicate** (a copy in the same
    place), **Duplicate Hierarchy** (a copy with all its children) and
    **Instance** (a copy that shares the original's geometry). The copy
    goes right under the original in the list, after its children.
11. **3D view**: where you see and shape your model. Drag in empty space
    to use the active tool.
12. **Properties**: settings for the selected item. With an item selected,
    tabs down the right side (**Mesh**, **Surface**, **Display**, …) switch
    pages.
13. **Tool Properties**: the active tool's settings. Type exact values
    here. With no tool active it says so.
14. **Grid**: a lattice through the world origin. It lies on the ground
    in **Perspective** and in free **Orthographic** views. In **Top**,
    **Bottom**, **Front**, **Back**, **Left** and **Right**, it faces the
    view. Colored lines mark the ground axes in angled views. **Grid**
    in the **Readout** gives the size of one square. Models hide the grid
    where they are in front of it, including the work plane's grid.
15. **Work Plane**: the plane that new shapes are drawn and placed on.
    Unless you fix it, Operandi turns it to face the view; here it is the
    upright **XY** plane. The **Work Plane** button in the **Mode bar**
    is grey while the plane is automatic and lit while it is fixed.
    Click it while it's grey to lay the plane on what you have selected:
    it moves onto the selection and turns to face it, even when the
    selection is slanted, and stays there while you orbit. One polygon
    puts the plane on that polygon, with its lines along the polygon's
    longest side; points, edges and items work too, and with nothing
    selected it lies on the visible mesh. Click it while it's lit to turn
    it off: the plane goes back to automatic and its grid is hidden. The
    ground grid stays either way: **Show Grid** in **Viewport Properties**
    is its own switch.
    **End** and **Reset Work Plane** do the same. Each edit gives you one
    **Work Plane** undo step. A fixed plane is saved with the scene.

    Option-click or right-click **Work Plane**, or press **Shift+End**, to
    open **Work Plane Settings**. The panel closes when you click outside
    it. Click the circle at its top right to pin it: it then stays open
    while you navigate and use tools, moves when you drag its top strip,
    and comes back the next time you start Operandi. Click the circle
    again to close it.
    **Work Plane Opacity**, at the bottom of the panel, sets how strongly
    the work plane's grid draws, from 0% to 100% (50% to start with).
    It is also in **Preferences > Display**. To work with the plane on but
    its grid hidden in one view, set **Show Work Plane** to **Never** in
    that view's **Viewport Properties > Visibility**, or press **Numpad \***.

    The three buttons that end in "…" open a small window. The plane moves
    when you click **OK**; **Cancel** leaves it where it was. The panel hides
    while the window is open, unless you pinned it.

    From the top, the panel has:

    | Row | What it does |
    | --- | --- |
    | **Reset Work Plane** | Back to the automatic plane. |
    | **Align Work Plane to Selection** | Lays the plane on the selection, as the button does. |
    | **Rotate Work Plane…** | Asks for one of the plane's own axes and an **Angle**, and turns the plane about its centre. The angle counts the opposite way to **Rotation** in **Edit Work Plane**. |
    | **Offset Work Plane…** | Asks for one of the plane's own axes and an **Offset**, and moves the plane that far. |
    | **Edit Work Plane…** | The centre and rotation in world coordinates. The angles apply in Y, X, Z order. Set all six fields to zero to return to Automatic. |
    | **Work Plane Tool** | Places the plane with handles in the view: see [below](#work-plane-tool). |
    | **Align to Screen** | For drawing freely in space: while the plane is automatic, points you click with the Pen, the curve tools and similar land on a plane facing you, through the plane's centre. The grid doesn't turn. The **Work Plane** button shows a star while it's on. |
    | **Draw Axes** | Draws the plane's own axes. |
    | **Assign Bookmark…** | Names the selected polygons, or the whole mesh with none selected, so you can bring the plane back to them later. **Mode** can also **Remove** a name or **Rename** it. The plane doesn't move. |
    | **Use Bookmark** | Pick a name to select its polygons and align the plane to where they are now. |
    | **Grid and Work Plane Settings** | Opens [that page of Preferences](../panels/preferences.md#grid-and-work-plane). |
    | **Work Plane Opacity** | How strongly the work plane's grid draws. |

    The ground grid's switches are in **Viewport Properties > Visibility**,
    one set for each view: **Show Grid**, **Ground X/Z Axes** (its two axis
    lines) and **Actual Plane Badge** (the **Axis marker**, part 16). To keep
    the plane on **XZ**, **XY** or **YZ** while you orbit, pick it as
    **Preferred Plane** in **Grid and Work Plane Settings** and turn on
    **Lock Preferred Plane**.

    | Key | Work Plane action |
    | --- | --- |
    | Home | Align the plane to the surface under the pointer. |
    | Shift+Home | Align the plane to the selection, or fit the visible polygons when nothing is selected. |
    | Control+Home | Align the plane to the view through the camera target. |
    | End | Reset to Automatic. |
    | Page Up / Page Down | Walk out / in by one grid step along the plane's normal. |
    | Shift+Page Up / Shift+Page Down | Rotate 90° about the plane's X / Z axis. |
    | Alt+O | Move the centre to the surface under the pointer and keep the orientation. |

    New shapes and **Create** points lie along the work plane once you fix
    it, moved or tilted: **Position**, size and **Axis** count along the
    plane's own X, Y and Z, from its centre. Only the points are turned, so
    the item keeps its own rotation. With Automatic they are world values.
    **Curve**, **B-Spline**, **Bezier**, **Pen** and **Sketch** draw on the
    plane too: each click lands on it, and the point fields count along it
    from its centre. The grid follows the full tilt.
16. **Axis marker**: shows which way X, Y and Z point. The line under it
    names the work plane (here **XY**, picked automatically). Turn it off
    with **Actual Plane Badge** in **Viewport Properties > Visibility**.
17. **Readout**: what is selected, how much the screen is drawing (**GL**),
    and the size of one grid square.
18. **Command entry**: type a command and press **Return** to run it, the
    same way scripts do.
19. **Message line**: short messages from Operandi, such as what just
    happened.
20. **Mode bar**: the bar along the top of the window. The tool sets
    (part 2) sit at its left end, over the **Toolbox**, and the timeline
    button and zone buttons (part 1) at its right end. Parts 21 to 23 are
    centred in the window between them; in a narrower window they come no
    further left than the **Toolbox**'s edge. Drag its grip to
    dock it at the bottom of the window instead; the tool sets and zone
    buttons go with it. You can also right-click an empty stretch of the
    bar and choose **Dock at Top** or **Dock at Bottom**; a right-click on
    one of its buttons opens only that button's own options. When the window
    is too narrow for the whole bar, the buttons that don't fit move into
    a **»** button at its end: click it for a menu with the rest, one
    button per line, which work just as they do in the bar.
21. **Selection modes**: choose what you click on in the 3D view: points
    (**Vertices**, key **1**), **Edges** (**2**) or **Polygons** (**3**).
    The dot, line and face on the cube show which part you can select.
    The plain cube selects whole **Items** (**5**). The tag beside it
    lets you select by **Material** (circle), **Part** (square),
    **Smoothing Group** (waves) or **Selection Set** (four dots).
    The next button selects item frames. It shows
    **Center** or **Pivot**, whichever you used last. Right-click it, hold
    it down or click its **▾** to switch between them. See
    [Centers and Pivots](../modeling/center-pivot.md).
22. **Modeling aids**: settings that change how every tool behaves: where
    it pivots (**Action Center**), how its effect fades (**Falloff**),
    mirroring (**Symmetry**), sticking to a surface (**Mesh Constraint**),
    **Snapping**, the **Work Plane**, and what happens when you drop a
    tool (**Drop Action**). **Action Center** and **Falloff** show one
    word for the choice in use (for example **Border** or **Radial**) and
    their own name when off. These buttons keep one width whatever they
    read, so the bar never shifts. A button that is on (**Action Center**,
    **Falloff**, **Symmetry**, **Mesh Constraint**, **Snapping**, a fixed
    **Work Plane**, a **Drop Action** other than None, or **Preview** while its
    window is open) is lit in the
    accent colour with dark text. Click **Symmetry** or **Mesh
    Constraint** to turn it on or off (**Symmetry** comes back on with
    its last axis, **X** the first time). Hold **Option**: they read
    **Options**, and a click opens their options (right-click does too).
    **Symmetry**'s options open as a panel under the button: choose the
    **Axis**, its **Offset** and the rest there, or run a command such as
    **Symmetrize Positive**. On a moved or tilted work plane, see
    [where the mirror plane is](action-centers.md#where-the-mirror-plane-is).
    A click outside closes the panel. To keep it
    open, click the circle at its top right; it then comes back in the
    same place the next time you start Operandi.
23. **Render and Preview**: make a finished picture of your scene
    (**F9**), or open a live preview of it (**F8**). **Shift+F9** renders
    only the selected meshes and Instancers, hidden ones too: the other
    meshes are left out, with their shadows and reflections, while the
    lights and the environment stay. **Cmd+F9** renders everything visible,
    as **F9** does.

## Work Plane Tool

Use it to try out a place for the work plane before you commit to it.

1. Option-click **Work Plane** in the mode bar and click **Work Plane Tool**.
2. Click in the 3D view. The plane's center goes to the point of the current
   plane under the pointer, and the handles appear there. Click or drag again
   to move it.
3. Drag the red or blue square to turn the plane, or the green arrow to raise
   or lower it. You can also type **Center** and **Rotation** in
   [Tool Properties](../panels/tool-properties.md).
4. Untick **Preview**. The work plane goes there and its grid shows.

While **Preview** is ticked nothing in your scene changes, so dropping the
tool (**Q**) leaves nothing behind. Clicking again ticks it again; the plane
you set stays until you untick it once more. While the tool is on, **Undo**
first takes back setting the plane, then your last click. The tool remembers
its last numbers.

## Place a locator on the work plane

1. Select an edge loop in the 3D view.
2. In **Setup**, click **Work Plane > Align to Selection**.
3. Switch to **Items**.
4. Select the locator.
5. In **Setup > Set > Work Plane**, click **To Work Plane Position** to put
   its origin at the loop's center.
6. Click **To Work Plane Rotation** to line up its axes with the plane.
7. Press **End** to return the work plane to **Automatic**.

Each button changes one part of the transform and gives you one undo step.
With several subjects selected, each matches the same plane. In a component
mode, the buttons match the whole item that owns the selected components.
In [Center or Pivot mode](../modeling/center-pivot.md), the buttons match
the selected frame. With the plane in **Automatic**, the buttons use the
world origin and axes.

The Input Map also offers `operandi.workPlane.matchItemPosition` and
`operandi.workPlane.matchItemRotation` to act on the item selection in any
mode. The `matchCenterPosition` and `matchCenterRotation` commands keep the
points of an independent base mesh in place while moving or turning its
origin. The `matchPivotPosition` and `matchPivotRotation` commands change
the pivot while holding the item in place. Use the `operandi.workPlane.`
prefix when typing these commands.

## Windows and Linux

On Windows and Linux, a row at the top of the window holds the **menu
bar**, which a Mac keeps elsewhere:

- **Menu bar**: every command in Operandi lives somewhere in these menus.
  On Windows and Linux, click a title to open its menu, then click an item.
  You can also press and hold a title, drag to an item, and release to
  choose it. Move over a submenu to open it or over another title to
  switch menus. Click the open title or outside the menu to close it.
  Use the scroll wheel to reach more commands when a menu is taller
  than the space below the menu bar.
  On a Mac they are in the macOS menu bar at the top of the screen.
- **Save, Undo and Redo** are in the menus on every system: **File >
  Save**, **Edit > Undo** and **Edit > Redo**, or their keys. **Undo**
  names the change it will take back. The undo history holds a limited
  amount of memory: after a very large change, the oldest steps are
  dropped, and the message line says how many.

When a tool is active, two more parts appear: the **Tool handles** in the
3D view (drag an arrow, ring or square to change the selection) and the
**Tool hint** above the message line, which tells you how to finish or
leave the tool. [Bevel (polygons)](../modeling/polygon-bevel.md) shows
both.

**Rotate** and **Transform** show a closed ring for each axis. The half of
each ring nearer to you is drawn thicker and brighter, and the half
behind is thin and faint, so you can tell which way a ring is tilted in a
perspective view. While you drag one ring, the other rings turn with it,
and a short thick piece of the dragged ring travels round with the turn,
so the handle shows how far you have turned as it happens; when you let
go, the rings line up with the axes again, ready for the next drag.

On **Move** and **Transform**, the small circles that move the selection
along a plane (between two arrows) sit at the corner of the square each
ring fills, outside the rings, so they are easy to grab without catching
a ring.

A tool stays on while you use the rest of the window. Change a value in
**Properties**, click a button in the **Items** list or the **Mesh
Stack**, or press **N** for a new mesh: if the tool has already changed
something, that change is kept as its own undo step, the new command runs,
and the tool starts again on what is selected now. The Render,
environment, camera, light and backdrop settings work this way too, and so
do an item's transform fields, parenting, **Tab**, and the Smoothing and
Subdivision settings, the UV tab's buttons, the UV map lists and the
**Symmetry** panel's Symmetrize buttons. Clicks in the 3D view
still don't select while a tool is on: select first, then pick the tool.

## Common tasks

### Pick from a drop-down list

Click a drop-down to open its list, then click the entry you want. Or do it
in one go: press the drop-down, slide onto the entry and let go. Letting go
anywhere off the list closes it without changing anything.

### Check a camera’s framing

Choose a camera from the 3D view header’s **Camera** menu. The render frame
shows what the camera captures. Adjust **Film Offset X** and **Film Offset Y**
on the camera’s **Camera View** tab to shift the frame horizontally and
vertically.

### Move a panel or bar

1. Rest the pointer in the panel's top-left corner until its **grip** fades
   in. (In a 3D view, use the **View dot** instead.)
2. Drag the grip to a new place, or out of the window to float it.

A floating window (a floated panel, a torn-off view, **Preview**, **Render**)
stays in front of Operandi's main window, so clicking the main window never
hides it. Switch to another app and that app can cover it.

### Float one tab of a panel

A panel with several tabs (**Items**, **Shader Tree**, **Groups**, …) can
give up one tab to a window of its own, at any time:

- Drag the tab out of its panel and let go. It opens as a floating window
  where you let go; the panel's other tabs stay where they are. While you
  drag, a guide shows over the panels: let go on one of its arrows to dock
  the tab there instead. Dragging sideways along the tab row only reorders
  the tabs, and **Esc** cancels.
- Or right-click the tab and choose **Float Tab**. **Float Panel**, above
  it, floats the whole panel with all its tabs. **Float Tab** is greyed on
  a panel's only tab: **Float Panel** does the same thing there.

A floated tab has one header, with its name and a **×**. Drag another tab
onto the floating window and it joins it: the window then shows a tab row
instead, and you can drag tabs along it, out of it, or right-click one for
**Float Tab** and **Close Tab**.

The same goes for a whole panel floated with **Float Panel**: drag a tab
over its window and the window lights up; let go on its tab row to put the
tab at that place, or anywhere else on the window to add it at the end. A
panel's only tab stays where it is.

A tab docked on its own (let go on a guide arrow) has the same header, and
you can drag it by that header again at any time: out to float it, onto
another arrow to dock it somewhere else, or onto a tab row.

To put a floated tab back, drag it by its header (or, in a floating window
with several, by its tab) onto the tab row it came from, onto any other tab
row, or onto a guide arrow. You can also right-click its header and choose
one of the **Dock at** entries, or close its window: it docks at the right
of the main window.

### Dock a panel

1. Drag the panel's grip over the edge of another frame. A line shows
   where it will land.
2. Let go to dock it, or press **Esc** to cancel.

### Use a bottom panel row

Dock panels (for example **Schematic** or **Preset
Browser**) along the bottom edge of the views to make a bottom row. It
works like the side columns: its tabs' **+** adds more panels, you drag
its top edge to make it taller or shorter, and a double-click on that
edge folds the row down to a thin line at the bottom of the window.
Double-click the line, or drag it up, to bring the row back at its old
height. Opening a panel that lives in the row brings the row back too.

### Put the layout back

**Layout > Reset Layout…** puts the layout back the way Operandi ships it.
A floated **Toolbox**, **Items** or **Properties** window docks back into
its column. Other floating windows stay open. Switching to another layout
doesn't dock anything: floating windows go with you.

### Pop out a panel

1. Hold **Control+3**. The **Panels** pie opens round the pointer.
2. Point at **Graph Editor**, **Items**, **Properties**, **Timeline** or
   **Toolbox** and let go. That panel, on its own, pops up next to the
   pointer. The docked panels stay where they are, and both copies work:
   a change in one shows in the other.
3. Make your change, then click outside the popover to close it.

To keep it open while you click elsewhere, click the circle at the right
of its title strip, or drag
it by the strip. Click the circle again to close it. A tick in the pie marks
the panel that is open. To pop out other panels, or to put these in your own
pies, use the **Form Editor** (see [Pie menus](pie-menus.md)).

### Split the 3D view

1. Choose **View > Split View**.

**View > Tear Off View** puts the view under the pointer in its own window,
and **View > Close View** removes it. Press **Numpad 0** (or **Alt+0**) to
fill the window with the view under the pointer, and again to go back.

### Open a very big scene

A big model file (an OBJ, STL, PLY, FBX and so on of 32 MB or more)
imports behind a small window with a progress bar, which says what it is
doing (reading the file, reading points and polygons, building the
meshes) and how long it has taken. **Cancel** (or **Esc**) stops it and
leaves your scene as it was. Smaller files import at once.

A scene with thousands of items fills in over a few moments instead of
holding the window still until every item is ready. Items that are not
drawn yet show as boxes, and a line in the 3D view says **Loading: 40% ·
N items still to draw**, with a thin bar under it. The percentage counts
polygons, so one huge part weighs more than many small ones. You can
orbit, select and work while it counts down. The mesh you are editing is
always drawn first.

When meshes exceed the graphics card's memory budget, **Preferences > Display >
Items Over Card Memory** controls how they appear. **Show as Boxes** draws
each item's bounding box in the view's wireframe colour. **Don't Show** hides
those items from the viewport. A note such as **39 items hidden: not enough
card memory** stays until they return. An unloaded mesh shows a red box in place of its eye
in the [Items list](../panels/items-list.md). It still appears in final
renders, Cycles Preview, and rendered viewports. Click the red box to
request the mesh again if it fits.

Operandi gives up off-screen meshes first, followed by meshes hidden behind
surfaces in every view, then small meshes on screen. Within each group the
heaviest go first. The mesh you are editing stays available. Turning the view
gives newly visible parts priority. When memory becomes available, the view
brings meshes back automatically, even with the pointer still.

CPU renders and renders on another card keep your loaded viewport meshes in place.
Operandi keeps the meshes loaded while Cycles checks its device and loads its
render kernels. Once a final render is ready to use the viewport’s card, it uses the space
available below 85% of the card budget. If its estimated peak needs more room,
each 3D view holds its last picture while Operandi releases enough mesh buffers
to cover the shortfall. A later high reading can also pause the view. Meshes
that stay on the card are ready to draw as soon as the render ends.
Orbit, pan and zoom set the camera you’ll see when drawing resumes. Picking
and dragging tools in the view wait. You can still edit values in panels and
undo those edits. The render uses the scene and camera it started with.

When the render finishes, fails or is cancelled, the mesh you’re editing and
the parts visible from the current views have priority. Among equally visible
parts, nearer ones return first. You can leave the result window open. The
viewport restores meshes in batches and gives the driver time to account for
each upload. It aims to fill up to 92% of the effective limit when it can measure
mesh memory. Eviction of resident meshes starts above 97%. Preview keeps the viewport live.

**Limit Card Memory** defaults to **Auto**. Auto leaves the larger of
1.5 GB or 20% of the GPU's memory allowance free for renders and other apps,
up to half the allowance on small GPUs. It uses the lower of the remaining
space and the driver's budget. For a discrete Vulkan or DirectX 12 GPU,
the allowance is its dedicated memory. Metal uses the recommended working
set, including on Macs with unified memory. Other shared-memory GPUs use
the driver's budget as the allowance. If the allowance is unavailable,
Operandi uses the driver budget as before. Metal, Vulkan with memory budget
support and DirectX 12 report a budget. OpenGL provides no budget reading.

To set your own cap, go to **Preferences > Display > Advanced**, choose
**Manual** under **Limit Card Memory**, and enter a **Card Memory Limit**
such as **12 GB**. Use **0 GB** to use the driver's budget. Raising the cap
immediately rechecks which boxed meshes fit. If you also set
`OPERANDI_GPU_BUDGET_MB`, the lower cap applies. Hover over **Limit Card Memory**
to see the Auto limit in GB when available.

Usage is the memory the driver reports for Operandi on that card,
including viewport buffers, textures and in-process rendering allocations.
On Apple silicon, ordinary scene data and undo history also use system RAM.
Only GPU allocations count toward the card limit. Meshes outside the edit
can use a compact wireframe representation that draws the same edges.

With **Fade Wireframe on Small Polygons** on (Preferences > Display),
wireframe edges only a few points long on screen fade out, so a dense mesh
doesn't turn solid with lines. The fade is gradual and works edge by edge:
paving keeps its lines near you and loses them toward the horizon, also
where you look along a surface and its lines close up. Sharp edges and open
borders stay, so a dense mesh keeps its outline, unless many of them stand
close together, as on cobblestones or brickwork: those fade too. The wire
boxes and shaded copies of Instancers fade the same way (boxes down to a
faint grey). A smooth mesh too small on screen to show its wireframe draws
none at all.

**Wireframe Opacity** (Viewport Properties, the **Active Meshes** and
**Inactive Meshes** tabs) sets how strongly the wire shows over the
surface, in every selection mode, **Item** mode included. In Item mode
the wire draws only while **Show Wireframe in Item Mode** is on.

See [Advanced viewport shading](viewport-shading.md) for per-view lighting,
material detail and shadow controls.

### Get help on anything

1. Press **F1**, or choose **Help > What's This?**. The pointer turns into
   a question mark.
2. Click a button, a menu entry, a panel or the 3D view. Its page in this
   guide opens in your web browser, and the click does nothing else.

Press **Esc** or right-click to stop without opening anything.
**Help > User Guide** opens the start of this guide. Rest the pointer on
a button to see its tooltip first: often that is all you need.

## Related

- [Getting started](../getting-started.md): moving around the 3D view.
- [Bevel (polygons)](../modeling/polygon-bevel.md): a tool page, with
  **Tool Properties** and handles in use.
