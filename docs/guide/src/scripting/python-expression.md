<!-- help-ids: operandi.rig.pythonAdd, operandi.rig.pythonSet ; template: tool ; since: 0.1.0 -->
# Python Expression

A Python Expression is a rig modifier whose output a short Python script
works out from its inputs and the time. Use it when a formula isn't
enough: a channel that springs behind its parent, lags, settles, or
follows rules with `if` and loops.

It works like the **Expression** modifier: inputs are wired from other
items' channels, and its output drives one channel. The script can also
look back over earlier frames and keep values from one frame to the
next.

## How to use

1. Open the **Schematic**.
2. Click **Add ▾** and choose **Script > Python Expression**. The script
   window opens.
3. Write the script (see below) and click **Apply Script**. The script
   runs, and the inputs it declares appear as ports on the node.
4. Drag from an item's channel to an input port, and from the node's
   **out** port to the channel it should drive.
5. Play the timeline.

**Apply Script** is one undo step and approves the script for this
computer. To change it later, right-click the node and choose
**Edit Script…**.

## Writing a script

A script defines one function, `run(inputs)`, and returns the output's
value:

```python
# inputs: drive, gain

def run(inputs):
    return inputs["drive"] * inputs["gain"]
```

- `# inputs:` lists the input ports, separated by commas. An input that
  isn't wired reads 0.
- `inputs["name"]` is an input's value now: radians for rotations,
  metres for positions.
- Return a number. Return `None` to leave the channel as it is.

The script also sees:

| Name | What it is |
| --- | --- |
| `scene_time` | The time, in seconds. |
| `frame` | The frame (fractional between frames). |
| `fps` | Frames a second. |
| `remap(value, to_min, to_max, from_min, from_max, clamp=False, invert=False)` | `value` moved from one range to another; `invert` flips it in the new range and `clamp` keeps it inside. |
| `history`, `state`, `state_reset` | Looking back and carrying values on (below). |
| `math` | Python's math module. Other modules from the allow list can be imported. |

`print()` output shows in the script window under the result.

## Springs and lag: state

`state` is a dict: whatever the script leaves in it is there again on
the next frame. `state_reset` is `True` when it starts empty. This one
springs behind its input, for an antenna on a moving car:

```python
# inputs: x

def run(inputs):
    x = inputs["x"]
    if state_reset:
        state["p"] = x
        state["v"] = 0.0
    dt = 1.0 / fps
    pull = 200.0 * (x - state["p"]) - 8.0 * state["v"]
    state["v"] += pull * dt
    state["p"] += state["v"] * dt
    return state["p"] - x     # how far it trails, as a bend
```

Playing from the start builds the motion up, and going back to a frame
you've played gives exactly the same result. Jumping to a frame whose
previous frame hasn't been played starts empty. The state is kept in
memory only; it starts over when the script, its inputs or its output
change. It holds numbers, text, `True`/`False`, `None`, lists, tuples,
dicts and numpy arrays.

## Looking back: history

A header asks for earlier frames, as for a
[Python Mesh Op](python-mesh-op.md#looking-back-history):

```python
# history: 0.5
# watch:
#   base: item = "Base"

def run(inputs):
    vx, vy, vz = history.velocity("base")
    return -0.05 * vx
```

- `history.times`: the times in seconds, oldest first; the last is now.
- `history.self`: where the driven item was at each time, as poses.
- `history["base"]`: a watched item's poses, or a watched channel's
  values.

When another step looks back at the scene (a muscle's jiggle, another
script's history), the Python Expression runs there with now alone and
reads its state without changing it.

## Approving scripts

A script runs only once it is approved on this computer. **Apply
Script** approves what you wrote. A scene from someone else opens with
its scripts waiting: the driven channel keeps its own value and the
script window says *Not approved* until you read it and click **Apply
Script**. Any change to the script needs approving again.

A script runs in the same sandbox as a Python Mesh Op: no files,
processes or network, and each run stops after 10 seconds.

## Commands

- `operandi.rig.pythonAdd output:<item>:<channel> inputs:<name>=<item>:<channel>,...`
  adds one (not approved).
- `operandi.rig.pythonSet piece:<id> code:{...}` changes its script,
  output or inputs; new code isn't approved until you apply it in the
  script window.
- `operandi.rig.query` lists it, with its last value or error.

For assistants, the bridge's `pyexpress_set` writes, approves and runs a
script in one step, and `pyexpress_list` shows every Python Expression
with its last run.

## Related

- [Python Mesh Op](python-mesh-op.md)
- [Python scripting](python.md)
