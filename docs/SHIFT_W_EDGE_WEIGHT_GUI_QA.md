# Shift+W Edge Weight: GUI check

Spec shift-w-edge-weights 2026-12-22 (SW-01..11). On a SubD (Tab) cube:

1. Edges mode, select two edges, press **Shift+W**. Nothing changes yet;
   the panel reads Edge Weight with Weight, Additive, Show Weight, Fine Steps.
2. Drag right anywhere in the view (not on the cube): both edges sharpen
   while you drag. Drag straight up/down: nothing changes. Drag left: softer.
3. Drag far right: Weight goes past 100 % and keeps going (the surface stops
   getting sharper at 100 %).
4. Turn on **Show Weight**: each weighted edge shows "NN %" near its middle.
   Turning it on changes no edge.
5. **Fine Steps** on: the same drag moves Weight much less.
6. Press **Q**, select another edge, **Shift+W** again: Weight shows the
   last value; the new edge stays as it was until you drag.
7. Polygons mode, one polygon selected, Shift+W + drag: its 4 edges get
   weighted. Nothing selected: every edge.
8. Vertices mode, Shift+W: a message says Edge Weight works in Polygon or
   Edge mode. Items mode, Shift+W: still keys position.
