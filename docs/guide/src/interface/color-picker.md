<!-- help-ids: colour-picker; template: interface; since: 0.1 -->
# The Color Picker

On a Mac or Windows, clicking a color field opens your system's own color
picker (the Mac **Colors** panel, or the Windows color dialog). Operandi's
own Color Picker opens instead on Linux, for colors brighter than white
(values above 1), and when **Use OS Color Picker** is off in
Preferences > Defaults.

Operandi's Color Picker edits its field live, and it closes when your
pointer moves away or you press Esc.

## Use the system color dialog

The big swatch at the bottom right shows the current color.

1. Click the swatch.
2. Your system's own color dialog opens, starting on the current color.
3. Pick a color and confirm. The field takes the new color. Cancel leaves
   it as it was.

On Windows this is the standard color dialog, with its **Custom colors**
slots (kept while Operandi stays open). On a Mac it is the system
**Colors** panel: the field follows it while the panel stays open. Linux
has no system dialog here, so the click does nothing there.

The dialog shows the same display (sRGB) values as Operandi's color
fields. To see the raw linear numbers there instead, turn off **Affect
System Color Dialog** in [Preferences > Rendering](../panels/preferences.md#color-management).

## Save and reuse colors (presets)

Saved colors sit in the **Presets** strip along the bottom of the picker.
They belong to you, not to a scene, so every scene sees the same ones.
A starter set of greys and common hues is always there after your own.

- **Save a color:** right-click the current-color swatch and choose
  **Save as Preset**, or click **Save Preset** on the **Options** tab. It
  is saved as "Color 1", "Color 2" and so on.
- **Use a color:** double-click its swatch, or right-click it and choose
  **Load**. Hover a swatch to see its name.
- **Rename:** right-click your preset, choose **Rename…**, type the name
  and press Enter (Esc cancels).
- **Delete:** right-click your preset and choose **Delete**. This can't be
  undone. The starter set can't be renamed or deleted.

Presets keep the exact color, including values brighter than 1.

Tip: presets are small files in the **Presets/Colors** folder of
Operandi's data folder, so you can copy them to another computer.
