## What's new

- Clicking a lit **Work Plane** button now turns it off completely: the plane
  goes back to automatic and its grid is hidden. Before, the grid stayed on
  screen and followed the view. The ground grid is separate and stays. **End** and **Reset / Automatic** do the same.

## Build log

- `set_workplane` showed the grid (and saved Show Work Plane as on) after every
  change, the reset included, so nothing the button did could hide it again.
  Going back to automatic now turns Show Work Plane off; placing the plane
  still turns it on. **Numpad \*** and **Show Work Plane** still show the
  automatic plane's grid.
