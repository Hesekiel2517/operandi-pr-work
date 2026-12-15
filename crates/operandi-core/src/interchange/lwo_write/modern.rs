//! LWO3 uses nested IFF forms with 32-bit sizes even inside a surface.
//! Reuse validated self-contained nodes. Archived plug-in and clip references
//! belong to their original object and cannot safely be spliced into this one.
use super::image::Still;
use super::{BTreeSet, DMat3, Flat, Input, Principled, Result, Scene, W, flat, to_file};

impl W {
    pub(super) fn form(&mut self, kind: &[u8; 4], body: W) {
        let mut data = W::default();
        data.id(kind).0.extend(body.0);
        self.chunk(b"FORM", data);
    }

    pub(super) fn string(&mut self, id: &[u8; 4], text: &str) {
        let mut body = W::default();
        body.s0(text);
        self.chunk(id, body);
    }

    pub(super) fn integer(&mut self, id: &[u8; 4], v: u32) {
        self.chunk(id, W(v.to_be_bytes().to_vec()));
    }
}

fn parameter(table: &mut W, name: &str, values: &[f64]) -> Result<()> {
    let mut entry = W::default();
    entry.string(b"NAME", name);
    // Layout's static, envelopable node input flag.
    const INPUT: u32 = 4;
    entry.integer(b"FLAG", INPUT);
    let mut param = W::default();
    param.string(
        b"    ",
        if values.len() == 3 {
            "vparam3"
        } else {
            "vparam"
        },
    );
    let mut numbers = W::default();
    numbers.u32(values.len() as u32);
    for v in values {
        if !v.is_finite() {
            return Err(format!("Invalid LWO3 {name} value"));
        }
        numbers.0.extend(v.to_be_bytes());
    }
    let mut value = W::default();
    value.chunk(b"    ", numbers);
    param.form(b"VALU", value);
    entry.form(b"VALU", param);
    table.form(b"ENTR", entry);
    Ok(())
}

fn node(nodes: &mut W, server: &str, reference: &str, x: i32, data: W) {
    nodes.string(b"NSRV", server);
    let mut tag = W::default();
    tag.string(b"NRNM", server);
    tag.string(b"NNME", reference);
    let mut location = W::default();
    location.u32(x as u32).u32(0);
    tag.chunk(b"NCRD", location);
    tag.integer(b"NMOD", 1);
    tag.integer(b"NSEL", 0);
    tag.form(b"NDTA", data);
    nodes.form(b"NTAG", tag);
}

fn graph(table: W, still: Option<&Still>) -> W {
    let mut meta = W::default();
    meta.integer(b"VERS", 1);
    meta.integer(b"ENUM", 0);
    meta.form(b"ADAT", table);
    let mut attrs = W::default();
    attrs.form(b"META", meta);
    let mut data = W::default();
    data.form(b"ATTR", attrs);
    let mut nodes = W::default();
    const MATERIAL: &str = "Principled BSDF (1)";
    // Leave space for one expanded shader between input and output.
    const SPACING: i32 = 300;
    node(&mut nodes, "Surface", "Surface", SPACING, W::default());
    node(
        &mut nodes,
        "Input",
        "Input",
        if still.is_some() {
            -2 * SPACING
        } else {
            -SPACING
        },
        W::default(),
    );
    node(&mut nodes, "Principled BSDF", MATERIAL, 0, data);
    let mut connection = W::default();
    connection.string(b"INME", "Surface");
    connection.string(b"IINM", "Material");
    connection.string(b"IINN", MATERIAL);
    connection.string(b"IONM", "Material");
    if let Some(pic) = still {
        node(&mut nodes, "Image", "Image (1)", -SPACING, W(pic.encode()));
        connection.string(b"INME", MATERIAL);
        connection.string(b"IINM", "Color");
        connection.string(b"IINN", "Image (1)");
        connection.string(b"IONM", "Color");
    }
    let mut root = W::default();
    root.chunk(b"NLOC", W(vec![0; 8]));
    root.integer(b"NZOM", 1f32.to_bits());
    root.chunk(b"NSTA", W(vec![0; 2]));
    let mut graph = W::default();
    graph.form(b"NROT", root);
    graph.integer(b"NVER", 1);
    graph.form(b"NNDS", nodes);
    graph.form(b"NCON", connection);
    graph.form(b"NFRS", W::default());
    graph
}

pub(super) fn surface(
    out: &mut W,
    name: &str,
    p: &Principled,
    smooth: bool,
    scene: &Scene,
    notes: &mut BTreeSet<String>,
    still: Option<&Still>,
) -> Result<()> {
    let mut body = W::default();
    let mut header = W::default();
    header.s0(name).s0("");
    body.chunk(b"    ", header);
    let angle = if smooth {
        scene.smoothing.angle.clamp(0., 180.).to_radians()
    } else {
        0.
    };
    body.integer(b"SMAN", (angle as f32).to_bits());
    // Surface record version written by Layout 2025.0.5.
    const VERSION: u32 = 0x6a4;
    body.integer(b"VERS", VERSION);
    let nodes = match super::super::lwo::lwo3::original_graph(scene, name, p, still) {
        Ok(graph) => {
            notes.insert(format!("{name}: preserved original LWO3 node network. Surface settings outside the network rebuilt"));
            W(graph)
        }
        Err(reason) => {
            let conversion = if still.is_some() {
                "a new Principled material with a UV image"
            } else {
                "static Principled values"
            };
            notes.insert(format!("{name}: {reason}. Converted to {conversion}. Original network and unsupported inputs omitted"));
            static_graph(name, p, notes, still)?
        }
    };
    if let Some(pic) = still {
        notes.insert(format!(
            "{name}: external base colour image on UV map '{}'. Keep the picture with the project",
            pic.uv
        ));
    }
    body.form(b"NODS", nodes);
    out.form(b"SURF", body);
    Ok(())
}

fn static_graph(
    name: &str,
    p: &Principled,
    notes: &mut BTreeSet<String>,
    still: Option<&Still>,
) -> Result<W> {
    // UIC-244: evaluate the combined shader, in linear space.
    let mut table = W::default();
    let mut read = |input: Input, default: [f64; 3]| {
        if input == Input::BaseColor && still.is_some() {
            return default;
        }
        let Some((_, expr)) = p.inputs.iter().find(|(key, _)| *key == input) else {
            return default;
        };
        if let Some(Flat::Const(v)) = flat(expr) {
            return v;
        }
        notes.insert(format!(
            "{name}: texture or procedural input approximated with a constant, this texture omitted"
        ));
        let v = expr.eval(&|_, _| [0.5; 4]);
        [v[0], v[1], v[2]]
    };
    parameter(&mut table, "Color", &read(Input::BaseColor, [0.8; 3]))?;
    for (label, key, default) in [
        ("Roughness", Input::Roughness, 0.5),
        ("Specular", Input::SpecularIorLevel, 0.5),
        ("Metallic", Input::Metallic, 0.),
        ("Transparency", Input::TransmissionWeight, 0.),
        ("Refraction Index", Input::Ior, 1.5),
        ("Luminous", Input::EmissionStrength, 0.),
    ] {
        parameter(&mut table, label, &read(key, [default; 3])[..1])?;
    }
    parameter(
        &mut table,
        "Luminous Color",
        &read(Input::EmissionColor, [0.; 3]),
    )?;
    Ok(graph(table, still))
}

pub(super) fn normals(
    out: &mut W,
    mesh: &crate::Mesh,
    faces: &[usize],
    world: glam::DMat4,
    turn: DMat3,
) {
    if mesh.attributes.corner_normals.is_empty() {
        return;
    }
    let matrix = DMat3::from_mat4(world).inverse().transpose();
    for (name, rows) in &mesh.attributes.corner_normals {
        // VMAD alone preserves missing corners even on shared points.
        let mut map = W::default();
        map.id(b"NORM").u16(3).s0(name);
        let start = map.0.len();
        for (poly, &f) in faces.iter().enumerate() {
            let Some(row) = rows.get(f) else { continue };
            for (&point, normal) in mesh.faces[f].vertices.iter().zip(row.normals()) {
                if let Some(v) = normal.and_then(|n| (matrix * n).try_normalize()) {
                    map.vx(point).vx(poly as u32).vec(to_file(v, turn));
                }
            }
        }
        if map.0.len() > start {
            out.chunk(b"VMAD", map);
        }
    }
}
