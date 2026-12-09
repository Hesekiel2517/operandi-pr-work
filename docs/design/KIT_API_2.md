# Kit API phase 2

**Proposed 9 December 2026.** Phase 2 is approved for design. Reserve `api_version = 4` for the new contract. API 2 already names a shipped manifest format.

A kit author should be able to place a cable on a model, drag its radius and attach a keyed profile to an ordinary light. A native kit should be able to run dynamics at built-in speed. **Core stays animation, undo, selection, scene and viewport.** These are host responsibilities across the core and app crates. Kits supply algorithms and data. The host publishes, draws, records and saves the results.

**Performance rule.** Bulk array access only. Never make per-element calls across the kit boundary. Python kits drive fast bulk engines such as NumPy. Heavy math belongs in native kits. Python can ship first, but the native physics benchmark is a condition for accepting the complete API. Physics stays in its present crates.

## Goals and limits

| Shipped contract | What phase 2 builds on |
|---|---|
| API 1 | An importer runs in a helper process using protocol 1. Operandi reads its output with its own reader. Imported items appear visible and the existing selection survives. |
| API 2 | Command-line kits add names to the registry. Python kits start and stop in the embedded interpreter. Their commands and posted jobs run on Operandi's turn, and their Mesh Stack functions take data and return a mesh. Menus, palette panels and view-area panels are declarative. Image views already have pan, wheel zoom, region drags and pick buttons. |
| API 3 | Kit items already have a saved kind, version, fields and optional bounds. They appear in Properties. Materials have a renderer-specific definition and a stand-in appearance. Outside renderers, including the Hydra helper, stay in their own process. Protocol 2 supports frame rendering and live sessions. ORS v1 carries the evaluated render scene as JSON, binary arrays and MaterialX. |
| Shared host | Kit commands have a per-editor headless table and an app registry. The MCP bridge can discover and run headless commands, with an attached-app route for window actions. History owns the before/after states. The evaluation graph describes dependencies per document. Current posing, Mesh Stack and viewport caches still produce the results. |

Keep KIT-1 through KIT-4. New kinds enter the same tables as built-ins, unknown kinds round-trip, consumers share one evaluated scene, outside renderers use published protocols and the host draws forms. Future tools and solvers should register through these same extension points. Renderer transport changes, universal panel docking and a marketplace are outside this proposal.

Current contracts and source entry points are in the [kit guide](../KITS.md), [code map](../CODEMAP.md), [import helper](../../crates/operandi-core/src/kits/kit_import.rs), [live render updates](../../crates/operandi-core/src/kits/live_delta.rs) and [Python kit runtime](../../crates/operandi-python/src/kit_jobs.rs).

## One model for authors

Declare each contribution, its inputs and callback in the manifest. Enable validates names and publishes the registrations together. Reject collisions. Python and C bind the same declared names, receive immutable inputs and return typed replies. The host checks each reply against its callback rights.

| Object | Identity and lifetime | What an author may keep |
|---|---|---|
| Kit and capability set | One installation and enable generation. Reload revokes registrations, queued replies and subscriptions of the old generation. | Qualified names such as `loom.cable` and version requirements. |
| Document and snapshot | A document token distinguishes open tabs and staged copies. A snapshot identifies a read at one revision, time and evaluation purpose. Close or replace invalidates pending work. | Copied values. A later read needs a fresh snapshot. |
| Item and channel | A durable item ID belongs to one scene and is never reassigned. A channel address adds a qualified field key. Lookups may report a missing item. | Item IDs in that scene's saved links and namespaced keys. A runtime document token never goes in a file. |
| Element and hit | A hit refers to a particular item, surface and topology generation. A generated surface can lack an editable source element. | A copied position or normal. Revalidate the source identity before editing. A polygon index alone cannot authorize a later edit. |
| Tool, widget and subscription | A tool session lives from activation to drop or cancel. A widget ID lives within one view instance. A subscription ends on disable or document close. | Kit-local transient state keyed by the instance. Multiple tabs, views and gestures must have independent state. |
| Edit, evaluation and draw replies | Each reply belongs to a single request. A tool may propose a preview, a pure evaluator may return derived data, and a drawing callback may return primitives. | Owned arrays in the worker. The host copies or seals accepted output before publication. |

**Execution.** Supervise one worker process per enabled API 4 kit. Load Python, native libraries and binary wheels inside it. Check the sender, document, generation, input sequence and reply type on every message. A crash drops the outstanding preview. Existing import and render helpers keep their own protocols.

**Commands and history.** Resolve an edit to a plan of deterministic headless commands. Check its source revision, execute through `Editor::dispatch` on a staged editor and publish once if the whole plan succeeds. Admit only document edits. Record targets, scene-unit values, any seed/time and the complete owned payload. Replay and undo must work on a copy with the kit disabled, even after a cache is evicted. Keep this payload separately from the truncated command-history display.

UIC-225 makes edits **undoable**, focus and tool activation **UI**, install/remove **side effects** and queries **quiet**. Record the usual final tool arguments and one grouped undo step (UIC-160–165, 224–227). MCP `command_run`, panels and the command line share the registry. A screen pick needs a live view. Replay uses its resolved hit. [Scene meaning rules](../CODE_REVIEW.md#keep-the-door-open-for-scene-meaning) · [Command registry](../../crates/operandi-core/src/commands/command_runtime.rs) · [Dispatch](../../crates/operandi-core/src/scene_items/identity_editor.rs) · [MCP bridge](../../crates/operandi-mcp/src/bridge.rs)

### C ABI and bulk mesh access

The worker calls `OpStatus op_kit_open(const OpHostV4 *host, OpKitV4 *kit)`. It supplies the host functions and an output table with initialized size/version and zeroed callback slots. Each table starts with byte size and API major/minor. Both sides check major, size through the required slot, capability version and function presence. Fill only the supplied prefix. Within a major, append slots and preserve field offsets and calling convention. Publish layout tests for every target. A new major negotiates a separate table.

Use distinct typed handles, fixed-width scalars, counted UTF-8 strings, spans and tagged values. Each fallible function returns `OpStatus` and fills a typed output. Python maps the same status to a named result or exception. No `void *`, interface casts, shared allocators or C++ exceptions across C. In the sketches, an arrow means a caller-provided output. A `Kit` table entry is a callback into the kit.

| Python operation | Matching C table slot | Data contract |
|---|---|---|
| `mesh.sizes(snapshot, item, region)` | `Mesh.sizes(Snapshot, ItemId, Region → MeshSizes)` | Counts per stream and total bytes. A region may select a local patch. |
| `mesh.read(snapshot, item, region, buffers)` | `Mesh.read(Snapshot, ItemId, Region, MeshBuffers → MeshSizes)` | Bulk copy into caller capacities. Too small returns required sizes without a partial mesh. |
| `edit.mesh_patch(item, basis, buffers)` | `Edit.mesh_patch(EditPlan, ItemId, MeshBasis, MeshBuffers)` | Copy in one patch with its source basis. Validate it before it can enter a command. |

Mesh buffers contain packed XYZ doubles in item-space metres. Unsigned 32-bit face offsets start at zero, have one more entry than faces and end at the corner count. Streams give byte size, domain and count. Carry source-face mapping, material/part tags, smoothing and point/corner maps. A patch preserves untouched streams and accounts for every affected map. Derived faces inherit source tags. Reject overflow, invalid offsets or indices, repeated polygon points and non-finite positions before publication.

Copy into caller-owned buffers for retained data. For the native fast path, `mesh.view` / `Mesh.view` lends call-scoped, read-only views into shared transfer pages. Reuse topology by revision. For output, require OS-enforced sealing against further writes before validation, or copy to host-owned storage. Only offsets cross processes. Python buffers pin immutable pages until every view releases them, charging retained bytes to the kit, or receive owned copies. Internal Rust layout stays private.

Ship hand-written task guides and a reference with units, lifetimes, failures and a runnable example for each operation. Compile the C and header-only C++ examples, run the same fixtures in Python, and load an older released binary on each supported target before every SDK release.

## Eight capabilities and their acceptance tests

Use one original example kit, **Loom**. It places a short cable between picked anchors on a generated two-block scene, with a bend handle, a profile editor and an ordinary light. Each proof uses the public API from the normal host entry point. Run the fixtures against both bindings.

### 1. A tool in the 3D view

Declare `[[tool]]` with a qualified local name, start mode, accepted selection, property fields, handle IDs and callback. The host reserves pointer capture, arbitrates navigation and tool switching, and applies the user's Tool Chain settings. Selection-driven tools start live. A placement tool waits for a click (UIC-76–78). The event includes button, view-local point, modifier snapshot, handle ID and sequence. A property edit uses the same path as a handle drag.

| Python | C kit or host table |
|---|---|
| `def cable_event(session, event, reply)` | `Kit.tool_event(ToolSession, ToolEvent, ToolReply)` |
| `reply.preview(plan)`, `reply.handles(shapes)` | `ToolReply.preview(ToolReply, EditPlan)`, `ToolReply.handles(ToolReply, DrawList)` |

Activate through core’s exclusive modeling task. Down captures the base, drag previews, and up releases capture with the final values. Follow the built-in category for Apply, Drop, Cancel, tool switching and mid-tool undo. A tool awaiting Apply stays adjustable. Drop keeps the accepted result and Cancel restores the still-live edit. On focus loss, disable or worker failure, release capture and cancel that preview. Reject late replies and invalidate a drag whose base another edit has superseded. [Tool sessions](../../crates/operandi-core/src/tools/active_task.rs) · [Live Apply](../../crates/operandi-core/src/tools/live_apply.rs) · [UI conventions](../UI_BIBLE.md)

**Proof.** Place Loom with two clicks, constrain a drag with Shift and edit the same radius numerically. Compare preview, Apply, redo and reopened scene. Check Cancel during drag, drop without a click, empty or unsuitable selection, an intervening edit, and exactly one undo step for an accepted edit. Replay the recorded result on a headless copy.

### 2. Viewport overlays

| Python | C table |
|---|---|
| `draw.submit(lines, handles, shapes, labels)` | `Draw.submit(DrawList, LineSpan, HandleSpan, ShapeSpan, LabelSpan)` |

Build primitives locally and submit one packed list. In Loom, the line joins its two anchors and the radius ring carries the handle ID for the next drag.

World-space guides and screen-space labels declare their coordinate space, stable handle ID if pickable, theme role, and depth mode from a short host list. Operandi clips, hit-tests, orders and draws the validated list in its overlay pass. Cache it until its input changes. It has no access to shaders, textures, command buffers or the scene render pass. Discard a bad list as a unit and expire the preceding list when its session ends. Guides stay out of ORS and exported images.

**Proof.** Loom draws its center line, a ring, two endpoint handles and a length label. Orbit and resize the view, pick the nearer handle, then inject a non-finite coordinate and an oversized label. Check that the viewport still draws, the renderer snapshot is identical and dropping the tool clears every guide.

### 3. Raycasting and picking

| Python | C host table |
|---|---|
| `hit = scene.raycast(snapshot, ray, filter)` | `Scene.raycast(Snapshot, WorldRay, PickFilter → HitResult)` |
| `hit = view.pick(view_sample, point, filter)` | `View.pick(ViewSample, Point2, PickFilter → HitResult)` |

Pass a world-space origin, unit direction and finite distance interval in metres. For screen picks, use logical points from the top left and the camera captured with the event. Return hit, miss or pending. A hit gives world position, unit normal, distance, item/instance ID and optional element kind, index and basis. Identify the source separately for instances and generated faces. Only mapped source elements can be edited. Filter by visibility, selectability and component kind. Break equal-distance ties by item ID then element order.

Share the viewport’s cached surface, bounds tree, cage rules and component tolerances. A headless ray needs only the geometry query. Return pending while the surface warms. Recheck document and topology before editing the hit. [Picking surface](../../crates/operandi-app/src/view/picking.rs) · [Evaluation purposes](../../crates/operandi-core/src/meshops/evaluate.rs)

**Proof.** Cast at a transformed block and an instance, and compare the viewport and world-ray face hits on the same surface. Check normal, hidden geometry, empty space and generated faces. Change topology between down and Apply. Loom must refuse the stale target without moving an anchor.

### 4. Panels and views with input

| Python | C table |
|---|---|
| `def profile_input(widget, event, reply)` | `Kit.widget_event(WidgetId, WidgetEvent, WidgetReply)` |
| `reply.content(form)`, `reply.action(command, args)` | `WidgetReply.content(WidgetReply, Form)`, `WidgetReply.action(WidgetReply, CommandName, Args)` |

Add an interactive region to `[[panel]]` and `[[view]]`. A custom widget combines host-drawn paths, labels, controls and named hit regions. It receives press, motion, release, wheel deltas and units, modifiers, keys, text and focus/capture loss. Declare consumed gestures in advance so routing stays synchronous. The host retains navigation, layout grips and shortcuts outside the captured region. Give controls keyboard focus and accessible names. Use shared forms (UIC-110–116, 125), the panel registry (UIC-157) and layout build mode (UIC-71).

Local pan and zoom live in the view instance. A document-changing gesture uses a registered command, the same preview/commit rules and a query for the displayed value. Bound tree depth, hit regions and payload size. On closure, discard pending events and release capture.

**Proof.** Drag a profile knot in a palette, wheel-zoom the same widget in a docked kit view, and change the knot from the keyboard. Only the knot edit appears in undo. Open two views, tear one off during a drag, then reopen the layout with Loom disabled. Verify independent zoom, released capture and the existing missing-view placeholder.

### 5. Channels and animation drivers

**Animation ownership (maintainer, 2026-12-09).** Core owns time, keys, curves and the Graph Editor. Replacing the whole animation system is an explicit non-goal. Kits can offer another application's animation feel through panels, tools and keymap presets.

| Python | C table |
|---|---|
| `channels.list(snapshot, item)` | `Channels.list(Snapshot, ItemId → ChannelDescriptors)` |
| `channels.get(snapshot, light, "loom.profile.gain")` | `Channels.get(Snapshot, ItemId, ChannelKey → Value)` |
| `edit.set_channel(light, key, value)` | `Edit.set_channel(EditPlan, ItemId, ChannelKey, Value)` |
| `def drive(inputs, values)` | `Kit.drive(DriverInputs, ValueSpan)` |

Kits can enumerate, read, write and key every built-in and kit channel through the same API. Descriptors give the address, type, range and units. Loom’s package adds gain to a light’s Properties with the usual key indicator and unit conversion. Reads sample the evaluated value. Writes set the authored value. Existing key commands edit the curve, with stepped keys for discrete types.

Core evaluates **time → keys → drivers/constraints → deformers → draw**. A registered `[[channel_driver]]` supplies a value for (item, channel, time). Expressions, physics output and motion-capture playback are examples. Each frame, one call per driver takes bulk arrays of declared inputs and targets and returns values for all its channels. Never call across the boundary per channel.

Start from keys, or the rest value when unkeyed. Apply drivers in the channel’s saved order. Each override replaces the accumulated value. A blend interpolates from that value toward the driver output by its weight (0–1). Discrete channels accept overrides only. The channel UI shows the order, modes, weights and any missing drivers.

Schedule whole batches and constraints in dependency order. Reject cycles at setup or reorder and name the channels involved. Cache by document, time, declared inputs, setup and kit generation. Invalidate affected batches and their dependents when any input changes. Driver setup edits, including reorder and removal, are undoable. Save the driver kind, version, settings, channel links, order, mode and weight. On load with a kit missing, preserve its record and skip that entry. With no active drivers, keys or the rest value play directly.

Store an optional package record keyed by qualified ID, with a schema version and plain data payload. Omit empty collections. Advance the required scene version only when first used. Preserve unknown members, key addresses and item links. A missing kit or newer schema makes the record read-only. Bound its envelope on read and preserve the payload on save. [Animation](../../crates/operandi-core/src/anim/animation.rs) · [Kit item persistence](../../crates/operandi-core/src/scene_items/kit_item.rs)

**Proof.** Attach Loom to one of two lights, key its gain and a built-in channel twice, then scrub between keys. Drive both in one call, blend a second driver onto gain, then reorder and undo. Compare Properties with the sampled values. Reject a cycle without disturbing playback. Save, remove Loom, check the keyed fallback, edit the other light and save again. Reinstall and verify the driver order, sampled values and a preserved unknown package field. Undo the attach on a separate run.

### 6. Events after a change

| Python | C table |
|---|---|
| `events.subscribe(doc, kinds, handler)` | `Events.subscribe(Document, EventMask, HandlerId → Subscription)` |
| `def changed(batch, read)`, `events.unsubscribe(sub)` | `Kit.events(HandlerId, EventBatch, ReadContext)`, `Events.unsubscribe(Subscription)` |

Deliver `selection_changed`, `scene_loaded`, `time_changed`, `item_added` and `item_removed` after successful publication. Each batch carries document, sequence, revision, cause and affected IDs. Removed IDs are tombstones. Report the net effect of a grouped edit. Load emits one replacement event when ready. Undoing insertion emits removal. Failed edits and cancelled previews emit nothing. Time changes stay outside undo.

Collect from outer dispatch, history completion, document replacement and the time setter. The stamped item trail narrows comparisons when precise. Coalesce selection and time. Preserve item event order. If a wholesale replacement or queue overflow exceeds the bound, issue a resync marker and fresh snapshot. ORS live deltas remain specific to rendering.

A hook may read the published revision and refresh kit-local UI. Reject edits, command posting, dialogs, saves and recursive dispatch from this context. A later user action can start a command. Expire the read context on return. [Item change trail](../../crates/operandi-core/src/scene_items/stamped_items.rs) · [History completion](../../crates/operandi-core/src/commands/history_completion.rs)

**Proof.** Loom's inspector follows selection and time. Load, add, undo, redo and remove an anchor. Verify ordered notifications, no feedback loop when a hook tries to edit, and a recoverable resync after a deliberately stalled subscriber.

### 7. Behavior on items and packages

| Python | C table |
|---|---|
| `edit.attach(item, "loom.profile")`, `edit.detach(item, kind)` | `Edit.attach(EditPlan, ItemId, KindId)`, `Edit.detach(EditPlan, ItemId, KindId)` |
| `def evaluate(inputs, result)`, `def draw_item(inputs, draw)` | `Kit.evaluate(EvalInputs, EvalResult)`, `Kit.draw_item(DrawInputs, DrawList)` |

Extend API 3’s `[[item]]` for a stand-alone cable, created with `item.create`. A light keeps its original kind and accepts one attachment of each package. Attach and detach are undoable. Detach removes that package’s values and curves together. The host serializes them without calling the kit.

Declare field, linked mesh/transform and time inputs, and the output produced. Return item-local geometry, derived values or bounds. Item drawing reads these results. Each item product has one writer. Channel drivers combine through the ordered stack in section 5. Reject dependency cycles. Failure passes through the underlying item or shows saved bounds with a diagnostic. Final render/export reports any required product it cannot obtain.

Add edges to the per-document graph, which currently describes dependencies. Run computation using the Mesh Stack pattern for input comparison and cancellation. Cache by document and input basis, kit generation, schema, declared values, link revisions, relevant time and purpose. An unrelated edit keeps the result. Display may show the last valid result while recomputing. Final requires a matching result. Viewport, picking and renderers read the evaluated scene. A cable mesh already fits ORS. A light profile must produce a light value its renderer supports.

With the kit off, show the missing-item box or the underlying light, retain every field/curve/link and keep ordinary operations on other items working. Re-enable reads compatible data. A future conversion must be an explicit, undoable migration on a copy. Never convert by opening or saving. [Existing kit kinds](../../crates/operandi-core/src/kits/kit_items.rs) · [Evaluation graph, as built](EVAL-GRAPH-PROPOSAL.md#as-built-2026-11-23) · [ORS writer](../../crates/operandi-core/src/kits/render_snapshot.rs)

**Proof.** Change one linked anchor and count cable evaluations. An unrelated light edit must reuse the result. Compare geometry in the viewport and render snapshot at the same time. Exercise cycles, worker failure, a missing link, missing kit and newer schema. Save again with the kit missing and verify that restoring it reproduces the cable.

### 8. Bundled dependencies

| Python | C host table |
|---|---|
| `runtime.has_dependency("numpy")`, `runtime.target()` | `Runtime.has_dependency(DependencyId → Bool)`, `Runtime.target(→ Target)` |

Use `[runtime]` to select a Python module or target-specific native entry. Bundle a complete dependency lock with exact versions, relative paths, hashes, OS/architecture, interpreter and ABI tags. Select a compatible set offline. Give each kit worker a private import path, no user site and a dependency directory keyed by kit, lock digest and target. Apply the same target and hash checks to native modules. Only Kit Manager installs and removes them.

Inspect without executing kit code. Verify hashes, licence metadata, target tags, expanded sizes and paths, including entries inside wheels. Reject escaping paths, links, install scripts and source builds. Stage and publish atomically. Failed replacement keeps the old generation. Disable revokes callbacks and stops the worker. Uninstall removes its installation and private environment after exit. Preserve user scenes and external folders. Diagnose a missing wheel with the target and required tag before activation.

**Proof.** Run Loom with a bundled numeric wheel on each supported target and a second kit with a different dependency version. Test a wrong target, corrupt wheel, failed replacement, disable during import and repeated uninstall. The other kit's imports, the app interpreter and saved profiles must survive.

## Keeping input, saves and other kits responsive

Keep the UI thread independent of worker calls and locks. Capture the base and selected region once per drag. Reuse topology memos, `BaseMemo` and picking data. Send local position/crease patches and update affected GPU ranges. Put the kit adapter in the built-in drag guard. Measure a 16k grid against the roughly 16 ms frame target, then a small selection on a 100k+ polygon mesh. Count rebuilds, uploads, bytes and calls. [Fast drags](../../AGENTS.md#fast-drags) · [Tool speed guard](../../crates/operandi-app/src/tools/tool_speed_guard_tests.rs)

Proposed starting limits below are host policy. Report the current limits through the capability query so authors can simplify a result.

| Work | Limit and failure behavior |
|---|---|
| Pointer motion, widgets and overlays | Keep one request in flight and one latest motion for each active gesture. Preserve down, up and cancel in order. Expire previews after two display frames. Reuse a matching last reply or draw the base. If the final reply takes over 250 ms, cancel the pending edit and say why. |
| Host frame work | Budget 2 ms total per frame across kits for dispatch and accepting interactive replies. Cap list sizes, text, nesting, dirty bytes and queue lengths before allocation. Validate large buffers off-thread, then swap a validated result at a frame boundary. Defer remaining work fairly. |
| Evaluation, hooks and simulations | Give observers 100 ms per batch. Time them out and require resync on overrun. Give expensive jobs a cancellable frame/range request, bounded memory and a progress deadline (initially 5 s without progress). Also cap total elapsed time by job class. Final/export may wait off the UI thread, show progress, and return a named failure. |
| A stuck or crashed worker | Revoke its leases, reject late replies and release capture. Terminate an unresponsive worker after a short cancellation grace (initially 250 ms). Show kit, operation and reason in Kit Manager. After repeated failures suspend that kit until the user retries. Save, undo and other kits continue. |

**Trust.** Installing stores files. Enabling runs code. Show the provider, executable contents (including binary wheels), declared folders, programs and network endpoints, and ask again on a permission increase. Scenes store data only. Opening one may evaluate a kind the user already enabled. The scene cannot carry code, enable a kit, or request a download. API 2 embedded Python runs with the user's privileges and its permission declarations are promises. For API 4 the worker protects the editor from a crash. A separate process alone still has the OS access of its account. Enforce document access, command rights, quotas and asset handles in the host. Claim filesystem, process or network restrictions only on targets where OS confinement enforces them. An unconfined executable must be identified as trusted local code before enable. A digest checks the installed bytes. Publisher identity requires separate verification.

## Physics as a kit (acceptance walkthrough)

In the acceptance scene, a keyed striker hits a bonded block suspended from a joint. The existing adapter assembles solver inputs, the physics crate steps the world, and the runtime publishes poses and saves frame caches. Shatter creates actual piece and constraint items before simulation. Breaking a bond changes solver state during the run. Those two operations have different undo and save behavior. [Scene adapter](../../crates/operandi-core/src/physics/physics_adapter.rs) · [Shatter](../../crates/operandi-core/src/physics/physics_shatter.rs) · [Bond splitting](../../crates/operandi-physics/src/rapier_bonds.rs) · [Runtime](../../crates/operandi-core/src/physics/physics_runtime.rs)

**Covered** means the proposed public contract specifies the operation. **GAP** means a release still needs a contract decision or measured proof. The host requests simulation frames individually or by range. One physics channel driver per solver supplies the dynamic bodies’ transform channels from each completed frame. Solver state, collision detection, substeps and constraint iteration stay together in the native worker.

| Step | Required public operation and acceptance observation | Status |
|---|---|---|
| 1. Set up | A body package on a mesh holds role, collider, mass and solver link. Kit item kinds describe solvers, forces, goals and constraints with stable endpoint IDs, axes, limits and motors. Register keyable numeric settings, pick both endpoints and edit in Properties. Changing a setting and undoing it restores the value and invalidates affected frames. | Covered by picking, packages, channels and events |
| 2. Read inputs | `scene.inputs` / `Scene.inputs` returns a batch of declared participants, parents, links, selection, instance/prototype IDs and mesh revisions. `scene.sample` / `Scene.sample` takes item/channel arrays and ticks at the document rate. Return pre-simulation mesh views, local/world transform arrays, rotation orders and keyed inputs, including kinematic tracks. Each transform is 16 row-major doubles multiplying a column vector, with translation in metres. Sample without moving the playhead or feeding a solver its own output. Read the striker’s keyed pose before the physics driver runs. Bake scale into colliders and restore it on output. | Covered |
| 3. Fracture | Read indexed mesh streams and per-corner maps once. Use a recorded seed and world impact point, or derive the hit by simulating an isolated snapshot. `scene.weights` / `Scene.weights` samples a recorded falloff over all bond positions in one call. `edit.items` / `Edit.items` accepts one batch to hide the source, create groups, piece meshes, bonds and optional emitters. Plan-local references resolve to host-assigned IDs atomically. Preserve exterior tags, smoothing and UVs and assign the inside material to cut faces. Undo restores the source. | Covered |
| 4. Step and publish | `def advance(job, inputs, frame_range, sink)` / `Kit.advance(Job, SimInputs, FrameRange, FrameSink)` runs with rational frame rate, ordered substeps and an explicit seed. Cache one solver world per document, solver and setup digest. Pure substep forces operate on local arrays. Include their implementation digest in the setup key. Rehang joints when compounds split. `sink.publish` / `FrameSink.publish` returns one sealed batch of world poses, velocities, sleep flags, broken IDs, contacts and instance transforms per completed frame. The physics driver converts world poses to the declared local transform channels in one batch for all bodies. Core applies each channel’s driver stack before deformation and draw. Contacts and break markers remain frame data. | Covered |
| 5. Play, scrub, cancel | Playback requests the next frame. Scrubbing reads valid/stale/missing ranges. A missing frame passes through the underlying animation, and a stale frame can be labelled and shown in Display. Key edits invalidate from the first affected frame, including an earlier interpolation segment, or from the start if uncertain. Undo, tab changes and worker reload supersede old requests. Cancel retains completed frames of the correct generation. Publish frame ranges, progress, impact/break markers and problems through `job.status` / `Job.status`. The host draws cache bars and serves the same data to headless queries. | Covered |
| 6. Save and resume | `cache.put/get` / `Cache.put/get` exchange batches of completed frames and opaque restart checkpoints. Key by document, solver, setup digest, backend/build, schema and frame. Host stores bounded, checksummed chunks and atomically publishes a versioned sidecar generation. Pin the referenced generation during Save As. Preserve unknown chunks on copy/save without calling the kit. Publish chunks before committing the scene reference. On disk-full, save authored data with a visible cache warning. A missing, corrupt or incompatible cache allows a fresh run. Resume only from a compatible checkpoint (including broken bonds and attached joints). | Covered for kit caches. GAP for sharing the existing multi-solver `.opsim` file with kit writers. Prototype a separate host-managed sidecar first. |
| 7. Inspect and bake | Draw collider outlines, contact normals, velocities and joints in one overlay batch. Pick by body/constraint ID. Bake to Keys converts cached world poses against the animated parent, preserves scale and rotation order and thins position/rotation keys. `edit.keys` / `Edit.keys` replaces keys in the specified range and sets the body kinematic and removes its physics driver targets in one undoable plan so the baked keys play directly. Freeze cloth or copies through bulk mesh/instance patches. Record resolved arrays so redo works after cache eviction. | Covered |
| 8. Other simulated outputs | Return point attributes and prototype indices for particles, FLIP and material points, and a position stream over unchanged cloth topology. Use typed volume assets for smoke density, temperature, flame and fuel. The host owns volume import/export paths and the viewport device. | Covered for CPU mesh, point and instance streams. GAP for a portable volume-asset handoff and a measured worker GPU compute path, including fallback and cache provenance. |

A frame sink is append-only for its job and generation. Shared pages hold stream descriptors and arrays. The host maps sealed inputs/results by offset and length and can retain them independently of worker lifetime. Keep topology, colliders and unchanged channels resident across frames. A frame advances all bodies in one call. Bake may read a whole range. None of these paths serializes the scene to ORS or sends vertices in JSON. The background cache is disposable. Authored settings, animation, links and explicitly baked keys belong to the scene. [Frame products](../../crates/operandi-physics/src/results.rs) · [Cache format](../../crates/operandi-physics/src/opsim.rs) · [Bake to Keys](../../crates/operandi-core/src/physics/physics_bake.rs)

**GAP — performance proof.** Build a test-only native adapter linking the same solver as the direct baseline. Run release builds on the same machine, commit, backend, settings and seeds. Use the existing 400-cube box and hull piles (120 frames), a bonded block that breaks while a joint follows a piece, and the 100k-particle stream. Compare displayed transforms, contacts, break frames, baked keys and resumed results first. Then alternate at least five paired runs. Measure cold setup/fracture and cache I/O separately, warm solver-to-visible latency (median and p95), range throughput, peak memory, bytes copied and cross-process calls. Include drawing and host validation in both visible paths. The proposed limit is 5% extra warm median and p95 latency and 5% less range throughput. Preserve the 16 ms interactive target wherever the direct run meets it. If noise obscures the difference, extend the runs. If a workload misses, fix the transfer path before declaring physics portable. [Existing physics probes](../../crates/operandi-physics/src/speed_probe.rs)

## Versioning, migration and Kit reach

Reserve manifest API 4 for opting into the worker, typed callbacks and new data declarations. Keep separate numbers for the C table, each capability, each saved kind and each cache codec. The same capability names and revisions apply in Python and C. For example, declare required `tool.input@1` and optional `scene.raycast@1` under `[kit]`. Query `runtime.capability("scene.raycast", 1)` / `Runtime.capability(Name, Major → Capability)` for availability, minor version and limits. Check at enable before registering anything. Refuse unsupported manifest versions or required capabilities as a unit and identify the missing version. An optional miss leaves a documented fallback, such as manual anchor coordinates. Re-negotiate on reload.

Keep a released major's names, signatures, units, defaults, ordering and saved meaning stable. Add optional slots and fields with safe defaults. Publish a successor, migration example and deprecation notice for at least two stable releases before retiring a surface in a later major. Ship the old adapter alongside its successor. Changes to permission scope require a new grant. Continue using `min_operandi` for minimum application releases and the existing strict manifest checks.

| Existing kit | Compatibility check on every release |
|---|---|
| API 1 importer | Install and run the unchanged importer through helper protocol 1. Check imported geometry and preserved selection. |
| API 2 commands, panels, Python and MeshOps | Keep the existing embedded runtime, Python preference, post/timer semantics and dict-based mesh callback. Exercise an unchanged macro, Python job, view and MeshOp through their existing entry points. Port one kit explicitly with a new manifest and bulk callback. Never load the old and new entry points for the same contribution together. |
| API 3 renderer, material and item | Render the existing snapshot example with protocol 2/ORS v1. Open and save an older scene with a kit missing, then re-enable it. Preserve kind IDs, stored fields, material fallback, renderer selection and Hydra registration. |

**Publish reach with each working feature.** The current tests compare the ordered rows, match every top-level manifest field against a Yes row or housekeeping, and check real file/symbol anchors. Keep those checks. The integration owner updates the table and test in the feature PR. A design reservation can use Planned with an existing code anchor. Flip to Yes only when installation, normal use and the acceptance test all work. [Kit reach](../KITS.md#kit-reach) · [Reach tests](../../crates/operandi-core/tests/kit_reach.rs)

| Feature lands | Reach change |
|---|---|
| Tool and package declarations | Change Interactive tools to Yes with `[[tool]]`. Add Item behavior packages with `[[package]]`. Keep Item kinds Yes with `[[item]]`. |
| Rich input, overlays, channels and evaluation | Keep Panels and Views Yes. Add rows for extension points such as `[[channel_driver]]`, overlay providers and simulation evaluators, naming the actual owning declaration. Exercise their callbacks. |
| Queries, hooks and dependencies | A raycast is a service consumed by kits. Cover it in the capability guide and behavioral tests. List event subscriptions as a runtime contribution with no manifest table if registered at enable. Add a Yes row for the proposed `[runtime]` table with its native entry and dependency lock. Treat nested fields separately from the top-level scanner. |

## Open questions

1. Does a 5% warm overhead allowance match the maintainer's meaning of built-in speed? Set cold-start, fracture and memory limits from the paired measurements before freezing the ABI.
2. Should generic kit caches eventually share the built-in `.opsim` container? Decide after a missing-kit Save As and a mixed-solver interrupted-save test.
3. Which volume representation and isolated GPU compute route can all three platforms support at the required speed? Keep these capabilities optional until smoke and particle probes pass.
4. Which OS restrictions can Kit Manager actually enforce on each target? Test forbidden file, program and network access and publish the result before offering a confined mode.
5. Do the proposed interactive deadlines work for the kit author's largest cable/profile drag? Measure a drag while a second kit simulates, including final mouse-up latency.

## Proposed parallel build lanes

Estimates are active agent time for implementation, focused tests and integration. The first PR in each lane tests one seam. New directory names below are proposed. Each lane owns its test files and guide pages. The contract owner integrates shared registrations into the same PR that first makes a feature usable.

| Lane and ownership | First small PR | Dependencies and later work | Agent time |
|---|---|---|---|
| A. Contract and compatibility — new `crates/operandi-kit-api/`, SDK headers, `docs/KITS.md`, `kit_reach.rs`, manifest and shared registrations listed below | Typed IDs, capability negotiation and a short-table/old-binary fixture | Starts first. Publish one vocabulary and fixture schema for B–F. Own combined reach, guide index and API 1–3 compatibility runs. | 2–3 days |
| B. Worker and installation — new `crates/operandi-kit-worker/`, API 4 binding in `operandi-python`, core kit-folder installer and app Kit Manager | Start an echo worker, time it out and recover without disturbing a second kit | Develop against A's fixture. Own IPC, page leases, Python and native loaders, dependency locks, platform packaging and trust UI. Supplies transport to C–F. | 4–6 days |
| C. Document edits, channels and events — core `scene_items/`, `commands/`, `anim/`, `editor/`, app item Properties, MCP contract tests | Attach a versioned record to one light and round-trip an unknown field with the kit absent | Use A's types, test on a headless editor before B lands. Own atomic plans, replay, package and driver records, channel queries and UI, undo and event publication, and the core live-tool adapter. Supply the edit and event paths to D–F. | 4–6 days |
| D. Tools, overlays and picks — app `tools/`, `view/`, `viewport/`, core `tools/` and headless ray query in `geometry/` | Place a Loom anchor with the existing pick surface and draw a named handle from a recorded reply | Start with mock replies. Join B and C for the full tool lifecycle. Own viewport drag guards and core tool descriptions. | 3–5 days |
| E. Panel and view input — app `kits/kit_ui*`, `kits/kit_view*` and new widget files, Loom UI example and guide | One host-drawn profile widget with wheel, keyboard and capture-loss tests | Start on fixed forms/events from A. Use B for callbacks and C for document edits. Use A’s primitive definitions, shared with D. | 2–4 days |
| F. Evaluation and dynamics proof — core `meshops/`, new kit evaluation/cache adapters there, native test harness and physics benchmark fixtures | Run the same small rigid-body setup directly and via a mock frame sink. Compare poses and broken IDs. | Design the batched driver callback with A. Own driver/constraint scheduling, composition and invalidation. Use B's shared buffers and C's channel records and bulk edits for the measured physics driver. Own cache faults, bake/replay, heavy-output gaps and performance gates. Production physics stays in place. | 5–8 days |

**Shared files.** A owns the sorted module/registration line per contribution in shared area `mod.rs` files, workspace membership in the root `Cargo.toml`, core test modules in `tests/all.rs`, command area entries in `command_registry/commands.rs` and any app handler registration in `commands/command_handlers.rs`. One dynamic adapter registers the kit family. Individual kit tools never append to the built-in tool enum or MCP tool list. A also owns the substantive schema and reach changes in `kits/kit_manifest.rs`, `docs/KITS.md` and `kit_reach.rs`. C owns necessary integration in editor dispatch, history and document state. D owns the viewport entry in `viewport.rs`. B owns kit activation in app `kits/kit_commands.rs`. These file reservations override the directory assignments above. Finish each vertical slice with its public guide example, regression check and one normal user gesture before advertising the capability.
