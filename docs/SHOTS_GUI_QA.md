# Shots panel GUI checklist

Guide: docs/guide/src/rendering/shots.md. Use the QA app with its own data
folder. Start with a box, a second camera, and a pass group "Material"
moving the box (passes Oak and Walnut) plus one "Lighting" (Studio,
Daylight).

1. Render › Shots opens the panel. "No shots yet" shows until Add Shot.
2. Add Shot twice: rows SH010 and SH020; the second sits below the
   selected row. Cmd+Z removes one row per press.
3. Show Pass Group › Material adds a Material column. Right-click its
   title › Hide Column removes it; the group stays in Render Passes.
4. On SH010 type Frames `10-20`, pick the second camera and tick Walnut.
   Press ▶: the box moves to Walnut's place, the render camera is the
   second camera, the timeline shows 10 to 20. ● leaves: range and render
   camera come back, the box stays at Walnut.
5. Enter SH010, move the box with the Move tool while Walnut is active,
   enter SH020 with Walnut ticked: the box is at the new place (the shot
   stored nothing).
6. Tick Oak and Walnut in Material and Studio and Daylight in Lighting on
   SH020: Renders shows 4. Names `{code}-{Material}-{Lighting}`. Render
   Marked renders four pictures named SH020-Oak-Studio_0001.png ...;
   afterwards no shot is entered and Cmd+Z history has no new step.
7. Names `{name}` with two shots without names: Render Marked shows "Two
   renders would be called ..." and renders nothing.
8. CSV › Export CSV…, open it in a spreadsheet: one row per shot, `Oak|Walnut`
   in one cell. Change a status, save, CSV › Import CSV…: the panel shows
   "Added 0 shots, updated 2" before anything changes; Import applies it,
   Cmd+Z takes it back in one step.
9. Export CSV for German Spreadsheet… opens with columns split in a
   spreadsheet set to German.
10. Select a row: Move Up / Move Down, Duplicate (code "SH010 (2)"),
    Delete, and the Note field (commits when it loses focus).
11. Save, quit, reopen: rows, columns, notes and the entered shot are back.
