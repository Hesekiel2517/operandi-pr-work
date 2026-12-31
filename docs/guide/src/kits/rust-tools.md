<!-- help-ids: ; template: reference ; since: 0.1.1 -->
# Tools in Rust

You can write a kit's modeling tool or Mesh Stack step in Rust. It is one
ordinary function: it gets the mesh and the values in **Tool Properties**,
and gives back what it changed. Operandi does the drags, the handles, undo,
**Apply** and cancel. The `operandi-kit` library does the wiring, so there is
no unsafe code to write.

> **Experimental.** This is the same interface that
> [C and C++ kits](native-tools.md) use, and it may change until it is
> declared stable. Expect to build your kit again for a newer Operandi: a
> kit built for an older version of the interface is turned down with a
> message that says so, and its tools don't run.

You need [Rust](https://rustup.rs) 1.91 or newer and, for the packaging
script, Python 3.

## Try the example

[`rust_demo`](https://github.com/operandi3d/operandi/tree/main/examples/kits/rust_demo)
is a whole kit with three tools: **Lift**, **Poke** and **Pin**, which
[hears clicks](#tools-that-react-to-clicks). Build it from a copy of
Operandi's repository:

```sh
python3 examples/kits/rust_demo/package.py ~/rust_demo
```

That builds the library for the computer you are on and writes the folder to
install. Install it with the command `operandi.kit.install path:{<folder>}`,
turn it on in **System > Kits…**, and pick **Lift (Rust)** from the **Kits**
menu.

## A small tool

A kit is a Rust library plus a `kit.toml`. `Cargo.toml`:

```toml
[package]
name = "my_kit"
version = "1.0.0"
edition = "2024"

[lib]
crate-type = ["cdylib"]

[dependencies]
operandi-kit = { git = "https://github.com/operandi3d/operandi" }
```

The first build downloads Operandi's repository, about 800 MB, once. If you
already have a copy of it, write
`operandi-kit = { path = "<copy>/crates/operandi-kit" }` instead. Building a
kit takes seconds.

`src/lib.rs`:

```rust
use operandi_kit::{Call, Edit, Result};

operandi_kit::export!(lift);

/// Moves the selected polygons up.
fn lift(call: &Call) -> Result<Edit> {
    let mesh = call.mesh();
    let height = call.number("height")?;
    let mut edit = mesh.edit();
    for point in mesh.chosen_points() {
        edit.points_mut()[point as usize][1] += height * mesh.falloff(point);
    }
    Ok(edit)
}
```

`export!` lists every function Operandi may call. The names are the ones
`kit.toml` uses: `evaluate` in a [`[[tool]]`](tools.md), or `callback` in a
[`[[meshop]]`](mesh-operations.md) with `effect = "mesh"`.

```toml
[kit]
id = "my_kit"
name = "My Kit"
version = "1.0.0"
api_version = 4

[runtime.native]
linux-x86_64 = "my_kit.so"
macos-aarch64 = "my_kit.dylib"
windows-x86_64 = "my_kit.dll"

[[tool]]
id = "lift"
label = "Lift"
hint = "Moves the selected polygons up"
takes = "polygons"
layers = ["falloff"]
evaluate = "lift"
meshop = true

[[tool.field]]
key = "height"
kind = "distance"
default = 0.0
haul = "left-y"
```

To pack your own kit, copy `package.py` from the example and change
`rust_demo` to your kit's name. It also writes `runtime.lock`, the list of
files that Operandi checks before it runs a kit.

## Change it and try again

1. In **System > Kits…**, turn on **I Am Developing This Kit** for your kit,
   so Operandi doesn't ask you to approve every build.
2. Change your code and run `package.py` again. Give it the installed kit's
   folder, inside Operandi's Kits folder.
3. Click **Reload** in **System > Kits…**.

You can build while the kit is on, also on Windows: Operandi runs a copy of
the kit, not the files in its folder. How the tool feels in the view (what a
drag changes, which handles it has) is in `kit.toml`, so you can change that
the same way.

## Read the call

| To get | Write |
|---|---|
| The mesh from before the tool | `call.mesh()` |
| A `distance`, `angle`, `percent` or `number` field | `call.number("height")?` |
| A `count`, or the place of a `choice` in its list | `call.integer("sides")?` |
| A `check` or `text` field | `call.check("flip")?`, `call.text("label")?` |
| An `item` or `items` field | `call.item("target")`, `call.items("targets")` |
| A step's linked items, each with its mesh | `call.linked_items()` |
| The scene time, with `time = true` | `call.seconds()` |
| The Action Center or the mirror plane, with that layer | `call.action_center()`, `call.symmetry()` |

Distances are in meters, angles in radians, and 50% is 0.5.

The mesh is always the one from **before** the tool, not the last result.
Work out the whole change every time, from the mesh and the values alone.

## Read the mesh

| To get | Write |
|---|---|
| Positions, `[x, y, z]` in meters | `mesh.points()` |
| Polygons, each a list of point numbers | `mesh.polygons()`, `mesh.polygon(n)` |
| The polygons or points to work on | `mesh.chosen_polygons()`, `mesh.chosen_points()` |
| Exactly what is selected | `mesh.selection()` |
| The falloff at a point, 0 to 1 | `mesh.falloff(point)` |
| Materials and parts | `mesh.materials()`, `mesh.parts()`, `mesh.name(number)` |
| Whether a polygon is a surface or a curve | `mesh.is_surface(n)`, `mesh.kind(n)` |
| UV, weight, color and morph maps | `mesh.uv_maps()`, `mesh.weight_maps()`, `mesh.color_maps()`, `mesh.morph_maps()` |
| Edge weights | `mesh.edge_weights()` |
| Anything else in the [mesh bytes](native-tools.md#the-mesh) | `mesh.stream(kind)` |

With nothing selected, `chosen_polygons` and `chosen_points` give the whole
mesh, as Operandi's own tools do. These arrays aren't copies, so reading a
big mesh costs nothing extra.

## Change the mesh

`mesh.edit()` starts from "everything as it was". What you leave alone stays,
maps and materials included. Give it back unchanged to leave the mesh as it
is.

| To do this | Write |
|---|---|
| Move points | `edit.points_mut()[n] = [x, y, z]` |
| Add a point | `let n = edit.add_point([x, y, z]);` |
| Delete or reorder points | `edit.set_points(...)`, each with the input point it was |
| Replace the polygons | `edit.set_polygons(polygons)` |
| Set materials or parts | `edit.set_materials(...)`, with numbers from `edit.name("Red")` |
| Add or replace a map | `edit.set_uv_map(...)`, `edit.set_weight_map(...)` and so on |
| Remove a map | `edit.remove_map(stream::MAP_UV, "Texture")` |
| Choose what a tool leaves selected | `edit.select_polygons(...)` and its siblings |

When you build new polygons, say which old one each came from. The new
polygon then takes over its material, part, UVs and other maps:

```rust
let mut polygons = Polygons::new();
polygons.push(&[0, 1, middle], Some(old)); // made from polygon `old`
polygons.push(&[4, 5, 6], None);           // new
edit.set_polygons(polygons);
```

**Poke** in the example does this for a whole mesh.

## Tools that react to clicks

A pen or a placer needs the clicks themselves. Such a tool names a function
with `events` in place of `evaluate`, and Operandi calls it for every press,
drag, release and key.
[Tools that react to clicks](click-tools.md) explains the table in
`kit.toml`, what the tool hears and what it answers. In Rust the function
looks like this:

```rust
use operandi_kit::{Answer, Call, Event, EventKind, NewItem, Plan, Result};

operandi_kit::export!(events: pin);

/// Puts a locator where you click.
fn pin(event: &Event, call: &Call, pins: &mut Vec<[f64; 3]>) -> Result<Answer> {
    match event.kind {
        EventKind::Press => pins.extend(event.position),
        EventKind::Drag => {
            if let (Some(pin), Some(position)) = (pins.last_mut(), event.position) {
                *pin = position;
            }
        }
        _ => return Ok(Answer::new()), // Nothing changes.
    }
    let mut plan = Plan::new();
    for (n, &position) in pins.iter().enumerate() {
        plan.item(&format!("pin{n}"), NewItem::new("locator").position(position));
    }
    Ok(Answer::new().plan(plan))
}
```

A kit with both kinds of tool lists them as
`export!(lift, poke; events: pin)`.

- The third argument is the tool's **state**: what it remembers between two
  events. Change it and Operandi keeps it. Undo hands you the older one, so
  never keep such a thing in a `static`. It starts as the type's default. A
  type of your own needs `#[derive(Default, Serialize, Deserialize)]` and
  `serde = { version = "1", features = ["derive"] }` in `Cargo.toml`.
- The plan is **everything** the tool made since it was picked. To take
  something away, leave it out.
- One press, with its drag and release, is one undo step while the tool is
  on, as for a Python kit. After **Drop**, the whole use is one step.

| To do this | Write |
|---|---|
| Add an item | `plan.item("key", NewItem::new("mesh").name("Studs"))` |
| Fill that item's mesh | `plan.mesh_of("shape", "key", mesh)`, with a mesh from `Edit::new()` |
| Change the active mesh, with `mesh = true` | `plan.mesh("key", edit)`, with an edit from `call.mesh().edit()` |
| Set a value of an item | `plan.channel("key", item, "pos.Y", 1.5)` |
| Select | `plan.select_polygons("key", polygons)` and its siblings |
| Leave a part of the last plan as it was | `plan.keep("key")` |
| Draw marks | `Answer::new().draw([Mark::point(position).handle(0)])` |
| Change one of the tool's values | `Answer::new().value("size", 0.2)` |

Event positions are in the world, in meters. `event.to_item(point)` takes
one to the active mesh's own space, and `event.to_world(point)` back.

## When something goes wrong

- To refuse, return a sentence for the person using the tool:
  `return Err("Select at least one polygon".into());`. The mesh stays as it
  was.
- A panic in your code shows as a message with the file and line, and the kit
  keeps running. This needs Rust's normal panic setting, so don't set
  `panic = "abort"`.
- Don't use `println!`. In a kit's program, standard output is the line to
  Operandi, and stray text on it stops the kit. `eprintln!` does no harm, but
  nobody sees it.

## Not there yet

- Falloffs, item drawings and channel drivers. Those
  need a Python kit.
- Operandi's own tools, such as **Bevel**, can't be called from a kit's tool.

An importer or a renderer works another way: it is a program of its own. For
one in Rust, start from
[`off_import`](https://github.com/operandi3d/operandi/tree/main/examples/kits/off_import)
or
[`snapshot_preview`](https://github.com/operandi3d/operandi/tree/main/examples/kits/snapshot_preview).
