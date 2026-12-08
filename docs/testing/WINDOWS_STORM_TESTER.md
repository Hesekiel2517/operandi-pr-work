# Testing Storm on Windows

Thank you for helping. Storm is a fast renderer that now comes with
Operandi. It can draw the 3D view live, with real materials and lights,
and it can also make a render (F9). We build on a computer without a real
graphics card, so we need someone with a real one to tell us whether it
works.

This takes about 10 minutes.

## What you need

- Windows 10 or Windows 11, 64-bit.
- A graphics card from NVIDIA, AMD or Intel, with a recent driver from
  the maker's website (not just the one Windows installed). Storm needs
  OpenGL 4.5 or Vulkan, which every card from about 2015 on has.
- About 1 GB of free disk space.

A virtual machine without graphics drivers can't run Storm, so please use
a real PC.

## 1. Download and unzip

1. Download **Operandi-Test-Windows-x64.zip** from the link you were sent.
2. Right-click the zip and choose **Extract All…**. Put it anywhere, for
   example your Desktop. Don't run it from inside the zip.
3. Open the new folder. You'll see **Operandi.exe** and a folder called
   **kits**. Storm lives in kits. Leave it there.
4. Double-click **Operandi.exe**. The build isn't signed, so Windows may
   show "Windows protected your PC". Click **More info**, then **Run
   anyway**.

## 2. Make a test scene

A new scene already has a mesh, a camera and a light.

1. In the menu bar, choose **Item > Primitive > Teapot in New Mesh**.
   A teapot appears in the 3D view.
2. To check that colours come through, select the teapot in the **Items**
   list on the right. Open its **Surface** tab in the Properties panel
   and change its base colour to something bright, such as red.

## 3. Storm in the 3D view

1. At the top of the 3D view there is a button that names the shading
   style. It usually says "Shaded" or similar. Click it to open the
   **Display** menu.
2. Pick **Storm**, under the shading styles.
3. Wait. The lower-left corner of the view says "Storm: Starting Storm…"
   and counts the seconds. The first start can take 10 to 30 seconds.
4. Tumble the view (hold Alt and drag with the left mouse button) and
   move the teapot. Storm should keep up smoothly.

**What good looks like:** the teapot is drawn in its colour (red if you
changed it) and lit by the light. The grid and the selection outline
still draw on top. The corner just says **Storm**.

**If the corner says "Storm stopped":** hover your mouse over those words.
A note appears with the reason. Take a screenshot while the note is
showing. Then click **Restart** once to see whether it comes back.

**If Storm isn't in the Display menu:** take a screenshot of the menu and
tell us. That means Operandi didn't find the kits folder, or decided
this PC can't run Storm.

## 4. A render with Storm (F9)

1. In the **Items** list, select the **Render** item.
2. In its **Settings** tab, set **Renderer** to **Storm (Hydra)**.
3. Press **F9**.

**What good looks like:** a Render window opens with a picture of the
teapot, in its colour, within a few seconds.

**If it fails:** the Render window or the status line shows an error.
Take a screenshot of it.

## 5. What to send back

Please send us:

1. **Screenshots**: the 3D view in Storm, and the F9 render (or the error
   instead of either).
2. **Your graphics card and driver version.** Press Windows+R, type
   `dxdiag` and press Enter. Open the **Display** tab and copy the
   **Name** and **Driver Version** lines. Or click **Save All
   Information…** and send us that file.
3. **Your Windows version.** Windows+R, `winver`, Enter.
4. **Did it work?** For the 3D view and for F9, did it work, fail, or
   work but look wrong? Tell us what looked wrong.

### If Storm failed: the helper's log

Storm runs as its own program, `operandi-hydra.exe`. Its log is deleted
when Operandi closes it, so you need to ask Operandi to keep it:

1. Close Operandi.
2. Open the folder with Operandi.exe. Click in the address bar, type
   `cmd` and press Enter. A black Command Prompt window opens in that
   folder.
3. Type these two lines, pressing Enter after each:

   ```
   set OPERANDI_KEEP_RENDER_SNAPSHOT=1
   Operandi.exe
   ```

4. Do steps 2 to 4 above again until Storm fails, then close Operandi.
5. Press Windows+R, type `%TEMP%` and press Enter. Open the newest
   folders whose names start with `operandi-live-` (the 3D view) or
   `operandi-render-` (F9). Send us any **stderr.txt** inside them, and
   any file ending in `.stderr.txt`.

These folders only hold your test scene. Delete them when you're done.
