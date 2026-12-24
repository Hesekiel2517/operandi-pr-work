<!-- help-ids: ; template: concept ; since: 0.1.0 -->
# Mesh operations from a kit

A kit (API 2) can add operations to the **Mesh Stack**. The person adds
one with **Add Operator**, changes its values in **Properties**, reorders
it, and turns it off again, like the ones Operandi comes with. [Tutorial
3](mesh-operation-tutorial.md) builds two; this page is the reference.

## The `[[meshop]]` table

```toml
[kit]
id = "cables"
name = "Cables"
version = "1.0.0"
api_version = 2
licence = "MIT"

[python]

[[meshop]]
name = "cable"
label = "Cable"
folder = "Create"
selection = false
time = false

[[meshop.field]]
key = "radius"
label = "Radius"
kind = "distance"
default = 0.01
hint = "Half the cable's thickness."
```

| Field | Required | What it does |
|---|---|---|
| `name` | yes | Letters and digits, starting lower case. The operation's type is `<kit id>.<name>.item`. |
| `label` | yes | Its name in **Add Operator** and the Mesh Stack. |
| `folder` | no | Its folder in **Add Operator**; `/` makes subfolders. Default `Kits`. |
| `function` | no | The Python function, if it isn't named like `name`. |
| `selection` | no | `true` gives it a **Selection** input for polygons. |
| `time` | no | `true` when the result depends on the scene time. |
| `[[meshop.field]]` | no | Its values, one table each. See [field kinds](manifest.md#field-kinds). |

The kit needs a `[python]` table. A script adds the operation with
`meshop.create type:cables.cable.item`.

## The function

```python
def cable(mesh, values, time):
    return {"points": mesh["points"], "polygons": mesh["polygons"]}
```

| Argument | Holds |
|---|---|
| `mesh["points"]` | `(x, y, z)` per point, in meters, in the item's own space, Y up. |
| `mesh["polygons"]` | A list of point numbers per polygon, counting from 0. |
| `mesh["selection"]` | The picked polygons, or `None` when nothing limits it. |
| `mesh["links"]` | One entry per item picked in an `item` or `items` field: `item`, `name`, `points`, `polygons`. The points are already in this item's space. |
| `values` | The fields, by key. Angles are in radians, percentages are fractions (50% is 0.5), a choice is its place in the list from 0. |
| `time` | The scene time in seconds. |

Return a dictionary with `points` and `polygons`.

## Rules

- The function gets data and returns data. It must not call `operandi`:
  Operandi may run it in the background, at any moment.
- The same input must give the same result. For randomness, use
  `random.Random(seed)` with a **Seed** field.
- It runs again when its input, a value or a linked item changes, and
  with `time = true` when the time does.

## What is kept and what is lost

| In the mesh | After a kit operation |
|---|---|
| Points and polygons | What the function returns |
| Materials | Every polygon gets the first material of the mesh that came in |
| Parts | Lost |
| UV, weight, color, morph and other vertex maps | Lost |

Put a kit operation before the ones that add UVs and materials.

An [API 4 worker kit](api4-contract.md#run-a-mesh-stack-callback) can
offer an operation that only moves points and keeps everything else. It
also supports falloffs, which this kind doesn't.

## When it fails

If the function raises an error, returns something that isn't a mesh, or
the kit is off, the mesh passes through unchanged and the operation shows
the reason. A scene that uses the operation opens without the kit, keeps
the values, and works again once the kit is on.
