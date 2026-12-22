//! Sculpt commands (one section of `COMMANDS`, in table order).
use super::*;

pub(super) const COMMANDS: &[Entry] = &[
    // ---------------------------------------------------------- sculpt
    script("sculpt.smooth", Sculpt, "Starts the Smooth sculpt brush.").tool(),
    script("sculpt.push", Sculpt, "Starts the Push sculpt brush.").tool(),
    script("sculpt.inflate", Sculpt, "Starts the Inflate sculpt brush.").tool(),
    script("sculpt.move", Sculpt, "Starts the Move sculpt brush.").tool(),
    script("sculpt.fold", Sculpt, "Starts the Fold sculpt brush.").tool(),
    script("sculpt.clay", Sculpt, "Starts the Clay sculpt brush.").tool(),
    script("sculpt.smudge", Sculpt, "Starts the Smudge sculpt brush.").tool(),
    script("sculpt.carve", Sculpt, "Starts the Carve sculpt brush.").tool(),
    script("sculpt.scar", Sculpt, "Starts the Scar sculpt brush.").tool(),
    script("sculpt.flatten", Sculpt, "Starts the Flatten sculpt brush.").tool(),
    script("sculpt.tangentPinch", Sculpt, "Starts the Tangent Pinch sculpt brush.").tool(),
    script("sculpt.centerPinch", Sculpt, "Starts the Center Pinch sculpt brush.").tool(),
    script("sculpt.emboss", Sculpt, "Starts the Emboss sculpt brush.").tool(),
    script("sculpt.shrink", Sculpt, "Starts the Attenuate sculpt brush.").tool(),
    script("sculpt.spin", Sculpt, "Starts the Spin sculpt brush.").tool(),
    script("sculpt.vmapPaint", Sculpt, "Starts the Paint Vertex Map Tool.").tool(),
    script("sculpt.vmapSmooth", Sculpt, "Starts the Smooth Vertex Map Tool.").tool(),
    script("sculpt.vmapScale", Sculpt, "Starts the Scale Down Vertex Map Tool.").tool(),
    script("sculpt.vmapErase", Sculpt, "Starts the Erase Vertex Map Tool.").tool(),
    script("sculpt.vmapSetVal", Sculpt, "Starts the Set Value Vertex Map Tool.").tool(),
    script("vertMap.new", Sculpt, "Adds a vertex map (type weight, uv, rgb, rgba, morf for a relative morph or spot for an absolute morph) to the active meshes and selects it.")
        .headless(
            "Add a weight map to the active meshes and select it (the one the Vertex Map Tools and the Vertex Map falloff use), or with type uv a UV map to the active mesh that becomes its selected UV map; one undo step.",
            &[
            jreq("name", "string", "The new map's name."),
            jopt(
                "type",
                "string",
                "\"weight\" (the default), \"uv\" (also \"txuv\"), \"morf\" (a relative morph, starts empty) or \"spot\" (an absolute morph, starts at every point's position, or empty with init false; MRF-11). A new morph becomes the picked morph. \"rgb\" or \"rgba\" makes a colour map, which becomes the picked colour map (CLR-01).",
            ),
            jopt(
                "init",
                "boolean",
                "Fill every point with value (0 when value is left out; a colour map takes color, or light grey when color is left out); false leaves the map empty. A relative morph always starts empty. Default: an absolute morph is filled; other maps only when value or color is given.",
            ),
            jopt("color", "string", "For type rgb or rgba: the colour every point gets, \"r g b\" or \"r g b a\" (rgba, alpha 1 when left out), linear, e.g. \"0.2 0.4 0.6\". Ignored for other types."),
            jopt("value", "number", "The weight every point gets, e.g. 0.5."),
        ],
        )
        .args(&[
            arg("name", TEXT, N),
            opt("type", ArgType::Choice(&["weight", "uv", "txuv", "morf", "spot", "rgb", "rgba"]), N, Some("weight")),
            opt("init", BOOL, N, Some("false")),
            opt("color", TEXT, N, None),
            opt("value", FLOAT, N, None),
        ])
        .undo()
        .example("vertMap.new Mask weight true value:0.5"),
    script("select.vertexMap", Sculpt, "Selects the weight map the Vertex Map Tools and falloff use, picks morph maps (type morf) or a colour map (type rgb).")
        .headless(
            "Select the weight map the Vertex Map Tools and the Vertex Map falloff use (one at a time).",
            &[
            jopt("name", "string", "The map's name; left out selects none."),
            jopt("type", "string", "\"weight\" (default) or \"wght\"; \"morf\" or \"spot\" picks morph maps: set picks only this one, add adds it after the picked ones (edits go to the first), remove takes it out; no name picks none (MRF-13). \"rgb\" or \"rgba\" picks the colour map that colour edits write and the Vertex Map style shows, one at a time (CLR-10)."),
            jopt(
                "mode",
                "string",
                "\"set\" (default) or \"add\" select it; \"remove\" selects none.",
            ),
        ],
        )
        .args(&[
            opt("name", TEXT, N, None),
            opt("type", ArgType::Choice(&["weight", "wght", "morf", "spot", "rgb", "rgba"]), N, Some("weight")),
            opt("mode", ArgType::Choice(&["set", "add", "remove"]), N, Some("set")),
        ])
        .example("select.vertexMap Mask weight set").ui(),
    script("operandi.colorMap.setValue", Modeling, "Set Value on the picked colour map: one component, on the selection or on every point (CLR-30).")
        .headless(
            "Set one component of the picked colour map (select.vertexMap type:rgb) on the active meshes: the selected points, or the selected edges' or polygons' points, or every point when nothing is selected. The other components become 0 where a point had no value; corners of those points with a colour of their own get the component too. One undo step.",
            &[
                jreq("component", "number", "0 (R), 1 (G), 2 (B) or 3 (A, RGBA maps only)."),
                jreq("value", "number", "The component's new value, 1 = full."),
            ],
        )
        .args(&[arg("component", FLOAT, N), arg("value", FLOAT, N)])
        .undo()
        .operandi()
        .example("operandi.colorMap.setValue 0 0.5"),
    script("operandi.morph.apply", Modeling, "Apply Morph: adds a share of a morph map to the base mesh, or to the picked morph (MRF-30).")
        .headless(
            "Add amount times morph source to every active mesh that has it: into the picked morph where the mesh has one, else into the base points. The source map is unchanged; one undo step.",
            &[
                jreq("source", "string", "The morph map to apply."),
                jreq("amount", "number", "1 = 100 %; may be negative or past 1."),
            ],
        )
        .args(&[arg("source", TEXT, N), arg("amount", FLOAT, N)])
        .undo()
        .operandi()
        .example("operandi.morph.apply Smile 0.5"),
    script("operandi.morph.mirror", Modeling, "Mirror a morph map across the symmetry plane (MRF-34).")
        .headless(
            "Write each point's morph value, reflected across the symmetry plane, to its mirror partner on every active mesh with morph source. Selected points are the sources; with none selected the + side wins. Needs Symmetry on. One undo step.",
            &[
                jreq("source", "string", "The morph map to mirror."),
                jopt("dest", "string", "The map to write into: the source (default), another morph of the same kind, or a new name."),
            ],
        )
        .args(&[arg("source", TEXT, N), opt("dest", TEXT, N, None)])
        .undo()
        .operandi()
        .example("operandi.morph.mirror Smile"),
    script("operandi.morph.setValue", Modeling, "Set Value on the picked morph map: one component of the selected points (MRF-18).")
        .headless(
            "Set one component of the picked morph on the selected points of the active meshes. Relative: the other components become 0 where a point had no value; absolute: the other two are kept. One undo step.",
            &[
                jreq("axis", "number", "0 (X), 1 (Y) or 2 (Z)."),
                jreq("value", "number", "The component's new value."),
            ],
        )
        .args(&[arg("axis", FLOAT, N), arg("value", FLOAT, N)])
        .undo()
        .operandi()
        .example("operandi.morph.setValue 1 0.25"),
    script("sculpt.liveWeightEdit", Sculpt, "Updates what a weight map drives during a stroke.")
        .args(&[opt("live", BOOL, N, None)])
        .example("sculpt.liveWeightEdit live:false").ui(),
    script("brush.smooth", Sculpt, "Gives the sculpt brush a smooth tip.").ui(),
    script("brush.hard", Sculpt, "Gives the sculpt brush a hard tip.").ui(),
    script("sculpt.borderLock", Sculpt, "Locks mesh borders while sculpting (toggles when bare).")
        .args(&[opt("state", ON_OFF_QUERY, N, None)])
        .query()
        .example("sculpt.borderLock ?"),
    script("sculpt.cornerLock", Sculpt, "Locks mesh corners while sculpting (toggles when bare).")
        .args(&[opt("state", ON_OFF_QUERY, N, None)])
        .query()
        .example("sculpt.cornerLock ?"),
];
