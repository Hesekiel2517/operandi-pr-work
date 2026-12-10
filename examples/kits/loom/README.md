# Loom profile widget proof

`profile.json` is the initial `Widget` reply using the API 4 fixture
vocabulary. The app test in
`crates/operandi-app/src/kits/kit_widget/tests.rs` acts as Loom's callback
and exercises this reply through the normal draw paths. Run
`scripts/check-fast.sh kit_widget` from the repository root.

The profile uses two lines and a named knot. Drag the knot or focus it
and press Up Arrow to change the light's intensity. Wheel input adjusts
the scale of the profile in that view. You can also inspect the initial
reply with the API 4 Rust types in `operandi_kit_api::fixture::Reply`.

## Decisions I made

- The first proof injects the callback and uses the existing
  `item.channel` command on a light. Lane B supplies enable, callback
  transport and revocation. Lane C supplies the production snapshot and
  edit adapter. The example is a test fixture, and API 4 installation and
  capability advertising remain integration work.
- A widget draws a flat bounded form and a clipped logical-point overlay.
  A drag previews the profile inside the widget, then returns a typed
  channel edit on release. An editable field uses its decimal control ID
  as the property key, and a button sends that key with Boolean true.
- One widget can be attached to each registered panel or view contribution.
  Moving a view between windows cancels its gesture and starts a fresh
  widget instance. The existing view slot still owns layout persistence.
- The proof uses API 4’s typed channel edit. Worker command actions, shared
  frame budgeting across kits and both installed bindings are integration
  steps with lanes A–C.

## App integration

The app's `kit_ui.widgets` host attaches by the same qualified panel or
view ID used for the existing layout registry. Enable the descriptors and
widget at the same time. Give each registration a `Backend` that takes
owned API 4 requests and polls for replies without waiting. Use the
worker's generation-wide sequence allocator, and call `revoke` when
disabling or replacing that generation. Classify unexpected worker exit
as an error from the adapter so the host can drop capture and show a
message.

The backend receives the current editor for snapshot and commit. Resolve
a returned channel edit through the validated document command path.
Wheel, motion and cancellation replies have no document edit rights.
