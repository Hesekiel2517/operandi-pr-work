# Node graphs: open questions

**Draft 22, 2026-12-13** (group A answered by Sylvain, to confirm with Jason; group F settled; group E settled; group D settled; group C settled; Q46 settled; nodegraph ports; Q38 settled; Q36 reframed; Q39, Q40 settled; Q1d, Q1e, Q2, Q3, Q5 settled; Q13 settled; Q43 settled; double-click expands; Q15 settled; Q48 and Q49 settled; Q14 updated; Q46, Q47; groups; targets; channel mapping; orientation). Every open question from pages 02 to 06, in one
place, grouped by who needs to answer. Each one has a **proposed answer**
(what the pages assume for now) and the page it comes from. Numbers are
kept from the pages so they stay easy to find.

Settled so far: **group F: groups are graph-owned, materials save them as MaterialX node graphs (Q32); reuse makes copies, with assemblies proposed as the later step (Q33); strict scope through each group's ports (Q34); a member is only shown inside its group (Q35); Ctrl+drag moves a member straight from one group into another (Q47)** (Sylvain, 2026-12-13; NG-58, NG-58a, NG-58b, NG-55, NG-218); **group E: one chain per mesh item for now (Q21); Symmetry and Work Plane on the chain with a reach band (Q22); one shared set of value nodes (Q23); tool presets in a form first (Q24); Bake into Base Mesh, plus a proposed Stash step (Q25); a rig channel may drive a mesh step, rig evaluated first, owned by the Mesh domain (Q26)** (Sylvain, 2026-12-13; NG-281, NG-285, NG-253, NG-294, NG-288, NG-288a, NG-288b); **group D: selecting a rig piece changes nothing in the scene, until it's decided what a piece shows in the scene tree (Q16); Add menu by family with a Recent group (Q17); layout on read-only levels saved per user (Q18); paste between files as text through the clipboard (Q20); scripts may name nodes with `name:` (Q30)** (Sylvain, 2026-12-13; NG-164, NG-170, NG-83a, NG-213a, NG-362a); **Arrange packs nodes as close as it can, down to a safe zone set as a preference** (Sylvain, 2026-12-13, NG-212f); **group C: a short fixed list of node families that kits pick from (Q8); Operandi's own type colours (Q9); live values on hover plus a per-page Show values toggle (Q10); compact is the collapsed form (Q11); notes and wire elbows, no backdrops (Q12); orientation per domain with a per-nodegraph override (Q42); ports can be pinned to a side (Q44); no backwards wires (Q45)** (Sylvain, 2026-12-13; NG-92, NG-110, NG-137, NG-75, NG-135b, NG-135c, NG-44, NG-77); **group gestures use Cmd on macOS (Cmd+drag, Cmd+Shift+drag) and Ctrl on Windows and Linux** (Sylvain, 2026-12-13, Q46, NG-218, NG-210b); **a group reached by Shift+drag or Ctrl+Shift+drag moves as one block, its members keeping their places** (Sylvain, 2026-12-13, NG-210a, NG-210b); **Ctrl+Shift+drag moves a node or group with everything upstream and never changes a group** (Sylvain, 2026-12-13, NG-210b); **box and lasso also select groups (held whole) and nodegraph ports; Shift+drag works on groups too** (Sylvain, 2026-12-13, NG-162, NG-210a); **Ctrl+drag adds a node to a group or takes it out; Shift+drag moves a node with everything downstream** (Sylvain, 2026-12-13, NG-218, NG-210a); **nodegraph ports: drop a wire from an output on the background to make a named port that carries that channel; drop a wire from an input to pick one; one receiving instance, many giving ones; local or global scope, never outward; the domain keeps ordinary wires; a global port enters a group through an automatic group input; deleting the source leaves the port unbound** (Sylvain, 2026-12-13, NG-64..69, NG-127c, NG-173, NG-188, NG-189); **a target can have several nodes on one level, each with its own mapping; a channel is driven from one node only** (Sylvain, 2026-12-13, Q38, NG-14a); **one direction per channel per node; mapping works like group ports: drop a wire on a node's add connector, or click its hover "+", and pick the channel from a searchable menu; an unwired mapped port gets a ✕** (Sylvain, 2026-12-13, Q39, Q40, NG-17b, NG-17c, NG-178); **`curve` is its own type; a `mesh` wire carries one mesh, several meshes come together through a group of meshes; material free nodes are keyed `free:<name>`; an input declared as an array takes several ordered wires, drawn as a growing pill; rig wires a piece makes itself are locked** (Sylvain, 2026-12-13, Q1d, Q1e, Q2, Q3, Q5, NG-31a, NG-110a); **rotation is an Euler `vector3` in the item's rotation order; a matrix splits only into translation, rotation and scale; colours and UVs are vectors and split into r, g, b(, a) and u, v, materials included** (Sylvain, 2026-12-13, NG-27, NG-270, Q1, Q1b, Q1c); **big graphs get a minimap** (Sylvain, 2026-12-13, NG-135a, NG-152a, Q13); **deleting a node that references an item deletes the node only, never the item** (Sylvain, 2026-12-13, NG-12, NG-200, Q15); **where there's no middle button, X then drag cuts wires** (Sylvain, 2026-12-13, NG-184a, Q49; Alt+Shift+drag now zooms like the viewport, NG-151); **double-click expands a node and double-click again shrinks it; selecting never expands** (Sylvain, 2026-12-13, NG-76a; replaces "a node selected on its own expands", Q48; settles Q43: per node, with a page default); **every port is typed** (Sylvain, 2026-12-12, NG-21);
**composed ports can be split, with a switch** (Sylvain, 2026-12-12,
NG-27..29c); **mesh and tool presets are domains** (Sylvain, 2026-12-12,
page 05); **groups with input and output ports, and scope** (Sylvain,
2026-12-12, NG-53..59a); **a node references a target and a port map of
its channels; the graph stays the same in every domain** (Sylvain,
2026-12-12, NG-14..19); **the user builds each node's mapping, picking
the channels it needs and whether each is an input or an output**
(Sylvain, 2026-12-12, NG-17..17d); **orientation is a user preference,
compact nodes have free port sides so both arrangements mix in one graph**
(Sylvain, 2026-12-12, NG-44, NG-75..79).

---

## A. For Jason first

These may already be answered in his private specs, or change behaviour
users have today. Sylvain has answered them all (2026-12-13); the
answers are written into the pages as **his position, to confirm with
Jason**, and stay listed here until Jason agrees.

| # | Question | Answer | Page |
|---|---|---|---|
| Q14 | Left-drag on empty space: selection or pan (today pan; SC-Q12)? | **Sylvain:** Selection (box or lasso); pan with Alt+drag, right-drag and trackpad scroll; middle-drag cuts wires | 04 |
| Q4 | Hide (board) and Remove from Page (rig): one action or two? | **Sylvain:** Two actions, Hide and Remove from Page, with clear names | 02, 04 |
| Q19 | Default keys (Tab, A, F, L, H, Shift+Delete): reserved by SC or NE? | **Sylvain:** Only while the pointer is over the canvas; every key remappable; Space stays out (#1075) | 04 |
| Q27 | One shared `graph.*` command set, or per-domain commands? | **Sylvain:** One shared `graph.*` set; today's names stay as aliases | 06 |
| Q28 | Does the reference name map already name these actions? | **Sylvain:** Jason's map wins where it names an action; `graph.*` for the rest | 06 |
| Q29 | Recorded line: `graph.*` or the domain command? | **Sylvain:** The `graph.*` line, with the domain command as its sub-line | 06 |
| Q31 | Default page name: `Main` everywhere, or the rig's "Workspace"? | **Sylvain:** Whatever Jason's Schematic spec names it, the same on every level | 06 |
| Q6 | Wires between levels (a rig channel driving a material or a mesh step)? | **Sylvain:** Yes, by the rig → mesh rules: reference node, receiving domain owns the wire, source evaluated first, loops refused | 02 |
| Q7 | Kits: add node kinds, new types, whole domains? | **Sylvain:** Node kinds, port types, assemblies and whole domains | 02 |

## B. Data model

| # | Question | Proposed answer | Page |
|---|---|---|---|
| Q36 | Where does a node graph live in the scene, what represents it, and what is it attached to? (Making every target an item is not the answer either.) | **Needs deeper thought** (Sylvain, 2026-12-13); NG-14 kept as a working assumption | 02 |

## C. Canvas and drawing

All settled (Sylvain, 2026-12-13); see "Settled so far".

## D. Interaction

All settled (Sylvain, 2026-12-13); see "Settled so far".

## E. Domains

All settled (Sylvain, 2026-12-13); see "Settled so far". **Feature request to file on its own:** a Stash step that stores the mesh at a point in the chain (page 05, NG-288a).

## F. Groups

All settled (Sylvain, 2026-12-13); see "Settled so far". **Later step, proposed:** assemblies, protected and compilable graphs made from groups (page 02, NG-58b).

---

## Suggested order

1. Group A with Jason, before anything is built, and Q36 (where a graph
   lives in the scene) once there's time to think it through.
2. A suggested build order, for Jason to change: typed rig ports first
   (NG-21, NG-27), then groups (NG-53 to NG-58), then nodegraph ports,
   then the Mesh domain (page 05, section 4); the Tool domain stays a
   form until falloffs are shared (NG-294).
3. Anything new found while building is recorded under "Decisions I
   made" in each pull request.
