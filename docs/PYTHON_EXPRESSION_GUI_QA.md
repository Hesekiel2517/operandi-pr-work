# Python Expression: GUI check (branch pyexpress)

Use a QA build with Python (`scripts/bundle-dev.sh`) and its own data
folder (`OPERANDI_DEV_DATA`).

1. New scene. Add two meshes, rename them **Base** and **Antenna**. Key
   Base's Position X: 0 at frame 0, 2 at frame 12.
2. Open the **Schematic**, **Add ▾ > Script > Python Expression**. The
   node lands mid-view and the script window opens with the default
   script; it says *Not approved*.
3. Paste the spring script from the guide page (Springs and lag), click
   **Apply Script**. The *Not approved* line goes away; the node shows an
   input port **x**.
4. Drag Base's **pos.X** onto **x**, and the node's **out** onto
   Antenna's **rot.Z**. Play: Antenna tilts while Base moves and wobbles
   after it stops.
5. Scrub back to frame 8 and forward again: the same tilt each time.
6. Put `1 / 0` in the script and apply: the window shows the traceback
   with its line, and Antenna stops tilting (keeps its own value).
7. Undo twice: the working script is back. Save, reopen: it still runs
   (approved on this computer).
8. Right-click the node: **Edit Script…** opens the window with the
   script.
