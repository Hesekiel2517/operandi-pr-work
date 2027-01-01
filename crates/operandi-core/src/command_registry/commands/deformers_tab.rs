//! The Deformers tab's commands (DEFORMERS.md, DFT-01..14).
use super::*;
use crate::Command;
use crate::add_deformer::{LatticeParent, LatticeSetup, SplineSetup, TabDeformer};
use crate::command_exec::{opt_bool, opt_str, opt_u64, req_num, req_str};
use serde_json::{Map, Value};

const TYPES: ArgType = ArgType::Choice(&[
    "rotation",
    "deform.bend",
    "deform.vortex",
    "deform.magnet",
    "morphDeform",
]);

fn add(a: &Map<String, Value>) -> crate::Result<Option<Command>> {
    let word = req_str(a, "type")?;
    match TabDeformer::parse(word) {
        Some(deformer) => Ok(Some(Command::AddDeformer(deformer))),
        None if word.eq_ignore_ascii_case("deform.lattice") => {
            Err("Use deform.lattice.create for a lattice".into())
        }
        None => Err(format!(
            "{word} isn't a deformer this adds: use {}",
            TabDeformer::WORDS.map(|(w, _)| w).join(", ")
        )),
    }
}

fn lattice(a: &Map<String, Value>) -> crate::Result<Option<Command>> {
    let start = LatticeSetup::default();
    let mut divisions = start.divisions;
    for (n, key) in divisions.iter_mut().zip(["divX", "divY", "divZ"]) {
        if let Some(v) = opt_u64(a, key)? {
            *n = u32::try_from(v).unwrap_or(u32::MAX);
        }
    }
    let parent = match a.get("parent") {
        None | Some(Value::Null) => start.parent,
        Some(Value::String(s)) if s.trim().eq_ignore_ascii_case("none") => LatticeParent::None,
        Some(v) => LatticeParent::Item(
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
                .ok_or("parent must be an item id or none")?,
        ),
    };
    // Said only so a ported script's other mesh isn't deformed by mistake.
    if opt_str(a, "mesh")?.is_some_and(|m| !m.trim().is_empty()) {
        return Err("Select the mesh to deform instead of naming it".into());
    }
    Ok(Some(Command::AddLattice(LatticeSetup {
        divisions,
        auto_fit: opt_bool(a, "autoFit")?.unwrap_or(start.auto_fit),
        parent,
    })))
}

fn curve_constraint(a: &Map<String, Value>) -> crate::Result<Option<Command>> {
    let curve = req_str(a, "curve")?;
    let curve = curve.trim();
    if curve.eq_ignore_ascii_case("none") {
        return Ok(Some(Command::AddCurveConstraint(0)));
    }
    let curve = curve.parse();
    let curve = curve.map_err(|_| "curve must be a mesh item's id or none")?;
    Ok(Some(Command::AddCurveConstraint(curve)))
}

fn wrap(a: &Map<String, Value>) -> crate::Result<Option<Command>> {
    let cage = req_str(a, "cage")?;
    let cage = cage.trim().parse();
    let cage = cage.map_err(|_| "cage must be a mesh item's id")?;
    // The finer levels only come closer to what ours works out directly.
    if opt_u64(a, "level")?.is_some_and(|n| !(1..=6).contains(&n)) {
        return Err("level must be 1 to 6".into());
    }
    Ok(Some(Command::AddMeshWrap(cage)))
}

fn spline(a: &Map<String, Value>) -> crate::Result<SplineSetup> {
    if opt_bool(a, "restMesh")?.unwrap_or(false) {
        return Err("Use Mesh As Setup isn't supported yet".into());
    }
    if opt_str(a, "mesh")?.is_some_and(|m| !m.trim().is_empty()) {
        return Err("Select the mesh to deform instead of naming it".into());
    }
    if opt_bool(a, "useMesh")?.unwrap_or(false) {
        return Ok(SplineSetup::MeshCurve);
    }
    let word = req_str(a, "axis")?.trim().to_ascii_lowercase();
    let axis = ["x", "y", "z"].iter().position(|w| *w == word);
    let number = opt_u64(a, "number")?.ok_or("number is missing")?;
    Ok(SplineSetup::Along {
        number: u32::try_from(number).unwrap_or(u32::MAX),
        axis: axis.ok_or("axis must be x, y or z")?,
        length: req_num(a, "length")?,
    })
}

const NODE_PARAMS: &[JsonArg] = &[
    jopt(
        "useMesh",
        "boolean",
        "True: a node on each point of the selected mesh's first curve; number, axis and length aren't used.",
    ),
    jopt("restMesh", "boolean", "Not supported yet."),
    jopt("number", "integer", "How many nodes, 2 to 100."),
    jopt(
        "axis",
        "string",
        "x, y or z: the world axis they are laid out on.",
    ),
    jopt(
        "length",
        "number",
        "From the first node to the last, in meters.",
    ),
    jopt("mesh", "string", "Not supported: select the mesh instead."),
];
const NODE_ARGS: &[Arg] = &[
    opt("useMesh", BOOL, N, None),
    opt("restMesh", BOOL, N, None),
    opt("number", INT, N, None),
    opt("axis", ArgType::Choice(&["x", "y", "z"]), N, None),
    opt("length", FLOAT, Unit::Distance, None),
    opt("mesh", TEXT, N, None),
];

pub(super) const COMMANDS: &[Entry] = &[
    script("item.addDeformer", Modeling, "Adds a deformer to every selected mesh, with one effector item that moves them all.")
        .undo()
        .on_editor(
            "Add a deformer step on top of the Mesh Stack of every selected mesh, driven by one new effector item, which is selected afterwards. A selected weight map limits it; selected polygons don't. morphDeform uses the picked morph map and has no effector.",
            &[
                jreq("type", "string", "rotation, deform.bend, deform.vortex (Twist), deform.magnet or morphDeform."),
                jopt("mesh", "boolean", "Accepted and not used."),
                jopt("category", "string", "Accepted and not used."),
            ],
            |_, _, a| add(a),
        )
        .args(&[
            arg("type", TYPES, N),
            opt("mesh", BOOL, N, None),
            opt("category", TEXT, N, None),
        ])
        .example("item.addDeformer deform.bend"),
    script("weightMap.addDeformer", Modeling, "Adds a Transform Effector to every selected mesh; a selected weight map limits it.")
        .undo()
        .on_editor(
            "Add a Transform Effector step on top of the Mesh Stack of every selected mesh, driven by one new effector item, which is selected afterwards. A selected weight map limits it; without one it moves the whole mesh.",
            &[],
            |_, _, _| Ok(Some(Command::AddDeformer(TabDeformer::Transform))),
        ),
    script("deform.lattice.create", Modeling, "Adds a lattice to the selected mesh; bare opens the Lattice dialog.")
        .undo()
        .on_editor(
            "Add a Lattice step on top of the selected mesh's Mesh Stack, with its effector item and its control points, which are locators under it.",
            &[
                jopt("divX", "integer", "Parts along X, 1 to 15; default 2. There is one more control point than parts."),
                jopt("divY", "integer", "Parts along Y, 1 to 15; default 4."),
                jopt("divZ", "integer", "Parts along Z, 1 to 15; default 2."),
                jopt("autoFit", "boolean", "Default true: the lattice is exactly the mesh's box. False: the unit box at the mesh's origin."),
                jopt("parent", "string", "The item the lattice goes under, by id, or none; default the mesh."),
                jopt("mesh", "string", "Not supported: select the mesh instead."),
            ],
            |_, _, a| lattice(a),
        )
        .args(&[
            opt("divX", INT, N, None),
            opt("divY", INT, N, None),
            opt("divZ", INT, N, None),
            opt("autoFit", BOOL, N, None),
            opt("parent", TEXT, N, None),
            opt("mesh", TEXT, N, None),
        ])
        .example("deform.lattice.create 2 4 2"),
    script("deform.crvConst.create", Modeling, "Pulls the selected mesh toward a curve; bare opens the Curve Constraint dialog.")
        .undo()
        .on_editor(
            "Add a Curve Constraint step on top of the selected mesh's Mesh Stack: every point within Threshold (1 m) moves toward the nearest place on the curve, less the farther it is.",
            &[jreq("curve", "string", "The mesh item that holds the curve, by id, or none for the selected mesh's own curves.")],
            |_, _, a| curve_constraint(a),
        )
        .args(&[opt("curve", TEXT, N, None)])
        .example("deform.crvConst.create 3"),
    script("deform.wrap.create", Modeling, "Bends the selected mesh with another mesh around it; bare opens the Wrap dialog.")
        .undo()
        .on_editor(
            "Add a Mesh Wrap step on top of the selected mesh's Mesh Stack: moving the points of the cage mesh bends the mesh inside it. The cage must be a closed mesh whose polygons all face the same way, and it is fitted as it is now.",
            &[
                jreq("cage", "string", "The cage mesh item, by id."),
                jopt("level", "integer", "1 to 6. Accepted and not used: the result is always exact."),
            ],
            |_, _, a| wrap(a),
        )
        .args(&[opt("cage", TEXT, N, None), opt("level", INT, N, None)])
        .example("deform.wrap.create 3"),
    script("deform.spline.create", Modeling, "Bends the selected mesh along a row of draggable nodes; bare opens the Spline dialog.")
        .undo()
        .on_editor(
            "Add a Spline Nodes step on top of the selected mesh's Mesh Stack, with a row of node items around the world's origin. Moving a node bends the mesh; in Setup mode it moves the node's setup place instead.",
            NODE_PARAMS,
            |_, _, a| Ok(Some(Command::AddSplineNodes(spline(a)?))),
        )
        .args(NODE_ARGS)
        .example("deform.spline.create number:3 axis:x length:1"),
    script("deform.bezier.create", Modeling, "Bends the selected mesh along draggable nodes with tangent handles; bare opens the Bezier dialog.")
        .undo()
        .on_editor(
            "Add a Bezier Nodes step on top of the selected mesh's Mesh Stack: as deform.spline.create, but each node item also has an incoming and an outgoing tangent (user channels inTangent and outTangent) and a break channel. With break off the outgoing tangent mirrors the incoming one.",
            NODE_PARAMS,
            |_, _, a| Ok(Some(Command::AddBezierNodes(spline(a)?))),
        )
        .args(NODE_ARGS)
        .example("deform.bezier.create number:3 axis:x length:1"),
];
