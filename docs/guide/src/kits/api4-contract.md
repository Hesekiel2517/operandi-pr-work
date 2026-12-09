<!-- help-ids: operandi.kit.edit ; template: concept ; since: 0.1.0 -->
# API 4 contract preview

The API 4 SDK defines the types and capability checks shared by kit authors
and the host. You can exercise the contract with a native library or a
recorded fixture. The app currently enables kits using API 1, 2 and 3.

## Check a worker manifest

Use `operandi_core::kits::kit_contract::KitContract::parse` to check the
preview manifest. The ordinary `[kit]` identity, release and licence fields
apply. Add capability lists after those fields.

```toml
[kit]
id = "loom"
name = "Loom contract fixture"
version = "1.0.0"
api_version = 4
licence = "GPL-3.0-or-later"
required_capabilities = ["fixture.echo@1"]
optional_capabilities = ["scene.raycast@1"]
```

The lists default to empty. Each entry has a dot-qualified lower-case
name and a positive decimal major without leading zeroes. Components begin
with a letter and
may contain digits and underscores. Repeated entries are errors.
A host catalog describes implemented versions. Negotiation uses the
exact capability major and returns its minor version and named limits.
A missing required major rejects the entire set. A missing optional
major is absent from the result. Check again on reload, using the new
generation's catalog. `fixture.echo` is a test capability.

## Use the native bootstrap

Include `operandi_kit_v4.h` from `crates/operandi-kit-api/include`. For
C++, `operandi_kit_v4.hpp` adds a checked capability-slot accessor.
The worker and kit communicate within the same process at this boundary.

- The host calls `op_kit_open` with an initialized table header on each
  side and zeroed kit callback slots. A header carries byte size and
  major and minor versions. Check the major, the minor that introduced
  the slot, the size through the slot and the function pointer.
- Keep published offsets and signatures. Append new slots within the
  major and only write into the prefix supplied by the caller. The kit
  returns the initialized prefix size and its minor. `OpKitV4` at minor
  zero contains only the header.
- `OpText` is counted UTF-8 in bytes. An empty span may use a null pointer.
  A tagged value carries a Boolean
  encoded as 0 or 1, a signed 64-bit integer, a double, text, or a scene
  item ID. Check the tag before reading the payload.
- The capability query fills a caller-owned result and limits array.
  `OP_UNAVAILABLE` means the exact major is missing.
  `OP_BUFFER_TOO_SMALL` reports the required count and leaves the array
  intact. Limit names remain valid for the open kit generation.

Run `scripts/check-kit-api-native.sh` from the repository on macOS,
Linux or a MinGW shell to compile the C/C++ examples and load the
independently built fixture. On Windows with MSVC, use a Developer
Command Prompt and the following commands from a scratch directory with
the indicated paths set.

```bat
cl /nologo /std:c11 /LD "%sdk_fixture%\old_kit.c" /Fe:old_kit.dll
cl /nologo /std:c11 /I"%sdk_include%" /c "%sdk_fixture%\native_layout.c"
cl /nologo /std:c++17 /EHsc /I"%sdk_include%" "%sdk_fixture%\native_host.cpp" /Fe:native_host.exe
native_host.exe "%CD%\old_kit.dll"
```

Set `sdk_fixture` to the repository's `fixtures/kit-api/v1` directory and
`sdk_include` to `crates/operandi-kit-api/include`. The frozen source and header
let you reproduce the original table layout on each target.

## Read a recording

The [fixture directory](https://github.com/operandi3d/operandi/tree/main/fixtures/kit-api/v1)
contains a manifest and a schema 1 recording of an echo, a tool pick
and a widget input. Use `operandi_kit_api::fixture::Recording` in Rust
or run `python3 fixtures/kit-api/v1/check.py` to check the example's
structure with Python. The JSON recording is test data for bindings and
mock replies.

| Field | Contract |
|---|---|
| `schema` | Integer `1`. Readers reject unsupported versions. |
| `exchanges` | Ordered request and reply pairs. |
| `request.stamp`, `reply.stamp` | Kit generation, document token and input sequence. A reply echoes the initiating stamp. |
| `request.basis` | Document, snapshot and revision identifying the read. |
| `request.target` | Tagged echo, tool or widget target. Tool sessions and widget instances are scoped to the indicated view and kit generation. |
| `request.modifiers`, `request.input` | Modifier snapshot and tagged input. Pointer coordinates are logical points from the view's top left. Wheel deltas carry a unit. |
| `reply.body` | Tagged echo, tool or widget reply. Tool replies can carry a pick, and tool and widget replies can carry drawing primitives and a proposed channel edit. Widget replies can also carry form controls. |

IDs are unsigned 64-bit integers with meaning supplied by their field
and scope. Keep a scene item ID in links to that scene and request a fresh
snapshot after a new read. A hit's element carries its item, surface,
topology generation, kind and index. A generated hit may lack an editable
source. World positions and distances use metres. Draw lists name their
space, theme role and depth mode. Use zero for the unused Z coordinate
of a logical-point primitive. Widget hit bounds are `[x, y, width, height]`
in logical points. A channel edit names an item, a qualified channel key
and a tagged value, with the snapshot basis it was prepared against.

## Try a document edit

The editor host can replay a resolved edit on a scene with no kit running.
For example, create a Point Light with **Items > Add Item** and use its ID
in the following bridge call. The example uses item 1.

```json
{
  "command": "operandi.kit.edit",
  "args": {
    "plan": {
      "operations": [
        {
          "kind": "attach",
          "item": 1,
          "package": "loom.profile",
          "record": {
            "version": 1,
            "data": {"gain": 0.5, "profile_hint": {"shape": "round"}}
          }
        }
      ]
    }
  }
}
```

Pass this object to `command_run`. Open the light's **Properties > Display**
tab to see the saved package under **Kit Behavior**. You can undo or redo
the whole plan in one step. Save and reopen the scene to see the same
package and light. Use `item.channel` with `name:loom.profile.gain` and
`value:?` to read the saved or sampled gain. Opening the scene preserves
unknown settings such as
`profile_hint` and leaves the light's built-in controls available.

Each operation names an explicit item ID. A failed operation leaves the
entire plan unapplied. The host records the complete plan so replay and
redo work on a matching scene with the kit disabled. Attachments and
driver setup use native scene version 113 when present.

### Integrate with the editor host

- `editor::kit_request::EditRequest` captures an immutable snapshot. Pass
  its stamp and basis to a tool or widget callback. Use the current
  generation's `EditGrant` to resolve and apply the reply. Drop or cancel
  a preview to leave the authored scene and undo stack as they were.
- `editor::kit_edit::list` and `describe` read scalar channels at the
  snapshot's time. Resolved plans can set supported values or keys.
  Use exact scene ticks for key times. Use metres, radians and
  fractions for the matching built-in units.
- `editor::kit_events` delivers batches after publication with read
  access to the corresponding scene. On resync, refresh from the
  supplied scene. Close subscriptions on disable, and post edits only
  from a later user action.
- Driver records retain named inputs and ordered outputs with their
  blend or override modes. A scheduler can read a stack and call
  `editor::kit_edit::combine` with one result vector per driver. Skipping an
  unavailable driver leaves the incoming sampled values in place.

These entry points are available to the Rust host. Runtime activation,
worker calls and driver scheduling are separate integrations.

## Schematic driver preview

The headless driver preview takes named, typed ports and links each output
to a channel. For example, a Split node can send its Straight output to
Ones and its Double output to Tens on a downstream node. The downstream
node reads both channels in the same sample. It reads the final value
of each channel after its driver stack has run.

- A driver runs once for all of its outputs at a given sample.
- A wire that closes a dependency cycle is refused. The diagnostic names
  the channels involved.
- An unavailable driver or an invalid reply leaves the preceding value
  of each channel in place. That value comes from an earlier driver,
  the keys, or the rest value.

Run `cargo test --locked --workspace -- eval_drivers::` from the
source checkout to try the headless fixture with a local callback.
