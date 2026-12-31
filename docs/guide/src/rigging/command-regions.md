<!-- help-ids: poly.pcrAssign, poly.pcrName, poly.pcrItemToSelect, poly.pcrCommand, poly.pcrColor, poly.pcrAdd, poly.pcrClear, poly.pcrSelect, item.pcrSelect, item.pcrClear, cmdRegions.disable, gesture.enable ; template: panel ; since: 0.1.0 -->
# Command regions

A **command region** turns a patch of a mesh into a button: click a character's
hand and the hand's control is selected with **Rotate** ready to use. The
**Controls** tab makes them. It is in the **Setup** set at the top of the toolbox.

## Make a region

1. Select the polygons of the region in **Polygons** mode.
2. Click **Assign Command Region…**.
3. Give it a **Name**, an **Item To Select**, a **Command**, or both of the last
   two.
4. Click **OK**.

A polygon is in one region only. Assigning it again takes it out of the old one.

## Use a region

In **Items** mode, point at the region: all its polygons light up in its color.
Click it, and its item is selected and its command runs. This works with no tool
on or with **Move** on, which then turns off.

In **Polygons** mode every region is tinted all the time and a click picks a
polygon as usual.

| Button | What it does |
|---|---|
| **Disable Command Regions** | Clicks are ordinary clicks and nothing lights up |
| **Command Region Tool** | On: a click does only what the region does. Off: it selects the mesh as well |

## Change a region

Select one or more of its polygons. **Name**, **Item To Select**, **Command** and
**Color** show the region they are in and change it for all its polygons.

| Button | What it does |
|---|---|
| **Select by Name** | Adds a region's polygons to the selection, from a list |
| **Set** | Selects only the regions the selected polygons are in |
| **Add** | Grows the selection to the whole regions |
| **Remove** | Takes those regions out of the selection |
| **Toggle** | Turns each of their polygons on or off |
| **Add to Command Region** | The other selected polygons join the region |
| **Clear by Name** | Takes a region off all its polygons, from a list |
| **Clear** | Takes the selected polygons out of their region |

## What a region can run

Any [command](../reference/commands.md) that starts a tool, changes the view or
can be undone. A region can't save or open files, run scripts or change
preferences, because a scene can come from someone else.

Regions are saved with the scene and follow their polygons when you edit the mesh.

## Related

- [Deformers](deformers.md)
