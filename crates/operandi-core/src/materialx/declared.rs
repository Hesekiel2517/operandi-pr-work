//! What a node declares: its inputs with their types and defaults, and its
//! outputs, from its own document's definitions or the bundled libraries.
//! Editing a graph asks this before it changes an input.
use super::doc::{Document, Element, Port};
use super::stdlib;

/// The type of a node with several outputs.
pub const MULTI_OUTPUT: &str = "multioutput";
/// A definition inherits from at most this many others.
const MAX_INHERITED: usize = 8;

/// The inputs and outputs of one node.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Declared {
    /// The definition's name (`ND_noise3d_color3`); empty for a node graph,
    /// which declares its own ports.
    pub def: String,
    pub inputs: Vec<Port>,
    pub outputs: Vec<Port>,
}
impl Declared {
    pub fn input(&self, name: &str) -> Option<&Port> {
        self.inputs.iter().find(|p| p.name == name)
    }
    pub fn output(&self, name: &str) -> Option<&Port> {
        self.outputs.iter().find(|p| p.name == name)
    }
}

/// Every definition there is, the document's own first.
fn every_def(doc: &Document) -> impl Iterator<Item = &Element> {
    // The bundled ones live for ever; here they are lent as the others are.
    let bundled = stdlib::all_defs().map(|d| -> &Element { d });
    doc.all("nodedef").chain(bundled)
}

/// Every definition a node of category `node` can mean.
fn defs<'a>(doc: &'a Document, node: &'a str) -> impl Iterator<Item = &'a Element> {
    every_def(doc).filter(move |d| d.attrs.get("node").map(String::as_str) == Some(node))
}

/// Whether definition `d` gives what `el` says it gives.
fn gives(d: &Element, el: &Element) -> bool {
    match el.ty.as_str() {
        "" => true,
        MULTI_OUTPUT => d.outputs.len() > 1,
        ty => d.outputs.len() == 1 && d.outputs[0].ty == ty,
    }
}

/// How many of `el`'s own inputs `d` doesn't declare with their type.
fn strangers(d: &Declared, el: &Element) -> usize {
    el.inputs
        .iter()
        .filter(|p| {
            d.input(&p.name)
                .is_none_or(|i| !p.ty.is_empty() && i.ty != p.ty)
        })
        .count()
}

/// A definition's ports with those it inherits.
fn whole(doc: &Document, def: &Element) -> Declared {
    let mut out = Declared {
        def: def.name.clone(),
        ..Default::default()
    };
    let mut at = Some(def);
    for _ in 0..MAX_INHERITED {
        let Some(d) = at else { break };
        for p in &d.inputs {
            if out.input(&p.name).is_none() {
                out.inputs.push(p.clone());
            }
        }
        for p in &d.outputs {
            if out.output(&p.name).is_none() {
                out.outputs.push(p.clone());
            }
        }
        at = d
            .attrs
            .get("inherit")
            .and_then(|name| every_def(doc).find(|x| &x.name == name));
    }
    out
}

/// What `el`, a node of `doc`, declares; `None` for a kind of node that
/// neither the document nor the bundled libraries define. Of several
/// definitions (a colour times a colour, or times a number) it is the one
/// `el`'s own inputs fit best.
pub fn of(doc: &Document, el: &Element) -> Option<Declared> {
    if el.category == "nodegraph" {
        return Some(Declared {
            def: String::new(),
            inputs: el.inputs.clone(),
            outputs: el.outputs.clone(),
        });
    }
    if let Some(name) = el.attrs.get("nodedef")
        && let Some(d) = defs(doc, &el.category).find(|d| &d.name == name)
    {
        return Some(whole(doc, d));
    }
    let version = el.attrs.get("version");
    let default = |d: &Element| d.attrs.get("isdefaultversion").is_some_and(|v| v == "true");
    let score = |d: &Element, full: &Declared| {
        let other_version = match version {
            Some(v) => d.attrs.get("version") != Some(v),
            None => d.attrs.contains_key("version") && !default(d),
        };
        (strangers(full, el), other_version)
    };
    defs(doc, &el.category)
        .filter(|d| gives(d, el))
        .map(|d| (d, whole(doc, d)))
        // The first of equals: `min_by_key` keeps the file's order.
        .min_by_key(|(d, full)| score(d, full))
        .map(|(_, full)| full)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::materialx::doc::parse;

    fn of_first(inner: &str) -> Option<Declared> {
        let doc = parse(&format!("<materialx version=\"1.39\">{inner}</materialx>")).unwrap();
        let el = doc.elements.last().unwrap();
        of(&doc, el)
    }

    #[test]
    fn a_node_gets_the_definition_its_inputs_fit() {
        let d = of_first(r#"<multiply name="m" type="color3"/>"#).unwrap();
        assert_eq!(d.input("in2").unwrap().ty, "color3");
        let d = of_first(
            r#"<multiply name="m" type="color3"><input name="in2" type="float" value="2"/></multiply>"#,
        )
        .unwrap();
        assert_eq!(d.def, "ND_multiply_color3FA");
        assert_eq!(d.input("in2").unwrap().ty, "float");
        assert_eq!(d.outputs[0].name, "out");
        assert!(of_first(r#"<nonsense name="m" type="color3"/>"#).is_none());
    }

    #[test]
    fn surfaces_have_their_inputs_and_defaults() {
        for (node, input, default) in [
            ("open_pbr_surface", "base_weight", "1"),
            ("standard_surface", "base", "1"),
            ("gltf_pbr", "metallic", "1"),
            ("UsdPreviewSurface", "roughness", "0.5"),
        ] {
            let d = of_first(&format!(r#"<{node} name="s" type="surfaceshader"/>"#)).unwrap();
            let v: f64 = d
                .input(input)
                .unwrap()
                .value
                .as_ref()
                .unwrap()
                .parse()
                .unwrap();
            assert_eq!(v, default.parse::<f64>().unwrap(), "{node}");
        }
        let d = of_first(r#"<surfacematerial name="m" type="material"/>"#).unwrap();
        assert_eq!(d.input("surfaceshader").unwrap().ty, "surfaceshader");
    }

    #[test]
    fn own_definitions_and_node_graphs_say_their_own_ports() {
        let d = of_first(
            r#"<nodedef name="ND_mine" node="mine"><input name="a" type="float" value="3"/><output name="o" type="color3"/></nodedef>
            <mine name="m" type="color3"/>"#,
        )
        .unwrap();
        assert_eq!((d.def.as_str(), d.inputs.len()), ("ND_mine", 1));
        assert_eq!(d.outputs[0].name, "o");
        let d = of_first(
            r#"<nodegraph name="g"><input name="a" type="float" value="3"/><output name="o" type="color3"/></nodegraph>"#,
        )
        .unwrap();
        assert!(d.def.is_empty() && d.input("a").is_some() && d.output("o").is_some());
        let d = of_first(r#"<separate3 name="s" type="multioutput"/>"#).unwrap();
        assert_eq!(d.outputs.len(), 3);
    }
}
