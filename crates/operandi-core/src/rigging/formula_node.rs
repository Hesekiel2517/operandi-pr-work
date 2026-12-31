//! The formulas of the Expression and Expression Multi modifiers (RG-60):
//! where a piece keeps them, the inputs they read and what they give.
//!
//! An Expression has one formula and one output (`rig::OUT`). An
//! Expression Multi has up to four, each with an output of its own, and
//! all of them read the same inputs. An input that isn't wired holds a
//! value (the channel `in.<name>`, 0 until it's set or keyed).
use crate::rig::{self, Piece};
use crate::rig_expression::Expr;
use crate::{Scene, animation};
use serde_json::{Map, Value};

/// The Expression Multi's kind.
pub const MULTI: &str = "mod.expressionMulti";

/// The Expression's kind.
const SINGLE: &str = "mod.expression";

/// The Expression Multi's outputs.
pub const MULTI_OUTPUTS: &[&str] = &["outX", "outY", "outZ", "outW"];

/// Where the Expression Multi keeps each output's formula, in the order of
/// [`MULTI_OUTPUTS`]: names in `Piece::names`, and command arguments.
pub const MULTI_FORMULAS: &[&str] = &["exprX", "exprY", "exprZ", "exprW"];

/// Where an Expression keeps its formula.
const FORMULA: &str = "expr";

/// What a new node computes until someone types a formula: its input `A`.
const FIRST_FORMULA: &str = "A";

/// Names a formula reads without an input wire (RG-60).
const BUILT_INS: &[&str] = &["time", "frame"];

/// The names in `Piece::names` (and the command arguments) that hold a
/// kind's formulas; none for a kind without.
pub fn formula_names(kind: &str) -> &'static [&'static str] {
    match kind {
        SINGLE => &[FORMULA],
        MULTI => MULTI_FORMULAS,
        _ => &[],
    }
}

/// `p`'s formulas that aren't empty: (output, text).
pub fn formulas(p: &Piece) -> Vec<(&'static str, &str)> {
    let outputs = rig::modifier_outputs(&p.kind);
    formula_names(&p.kind)
        .iter()
        .zip(outputs)
        .filter_map(|(name, output)| Some((*output, p.names.get(*name)?.trim())))
        .filter(|(_, text)| !text.is_empty())
        .collect()
}

/// The channel that holds unwired input `name`'s value.
pub fn input_channel(name: &str) -> String {
    format!("in.{name}")
}

/// The inputs `p`'s formulas read (#1194): their variables other than the
/// built-ins, sorted; none from a formula that doesn't parse.
pub fn inputs(p: &Piece) -> Vec<String> {
    let names: std::collections::BTreeSet<String> = formulas(p)
        .into_iter()
        .filter_map(|(_, text)| Expr::parse(text).ok())
        .flat_map(|expr| expr.variables())
        .filter(|name| !BUILT_INS.contains(&name.as_str()))
        .collect();
    names.into_iter().collect()
}

/// The channel an Expression Multi's node shows and edits beside input
/// `port`; `None` for other kinds and ports.
pub fn value_channel(p: &Piece, port: &str) -> Option<String> {
    let has = p.kind == MULTI && inputs(p).iter().any(|name| name == port);
    has.then(|| input_channel(port))
}

/// RG-60: `text` with its inputs, `time` (seconds) and `frame` built in;
/// `None` when it doesn't parse.
pub fn formula_value(
    text: &str,
    input: &dyn Fn(&str) -> Option<f64>,
    scene: &Scene,
) -> Option<f64> {
    let expr = Expr::parse(text).ok()?;
    let now = scene.time.current;
    let frame = animation::frames(scene.time.rate, now);
    Some(expr.eval(&|name| match name {
        "time" => Some(now.seconds()),
        "frame" => Some(frame),
        other => input(other),
    }))
}

/// What each output of the Expression Multi `p` gives. One whose formula
/// is empty, doesn't parse or has no answer (1/0) gives nothing, and the
/// others carry on.
pub fn multi_values(
    p: &Piece,
    input: &dyn Fn(&str) -> Option<f64>,
    scene: &Scene,
) -> Vec<(&'static str, f64)> {
    let value = |name: &str| input(name).or_else(|| p.get(&input_channel(name)));
    formulas(p)
        .into_iter()
        .filter_map(|(output, text)| Some((output, formula_value(text, &value, scene)?)))
        .filter(|(_, v)| v.is_finite())
        .collect()
}

/// A node's second header line: its formula, or an Expression Multi's one
/// after the other with the output each belongs to.
pub fn detail(p: &Piece) -> Option<String> {
    let formulas = formulas(p);
    if p.kind == SINGLE {
        return formulas.first().map(|(_, text)| (*text).to_owned());
    }
    let parts: Vec<String> = formulas
        .iter()
        .map(|(output, text)| format!("{output} = {text}"))
        .collect();
    (!parts.is_empty()).then(|| parts.join("; "))
}

/// The formulas in a command's arguments for a `kind` node, checked:
/// (name in `Piece::names`, text). Empty text clears an Expression
/// Multi's formula.
pub(crate) fn formulas_arg(
    a: &Map<String, Value>,
    kind: &str,
) -> Result<Vec<(&'static str, String)>, String> {
    let mut out = Vec::new();
    for name in std::iter::once(&FORMULA).chain(MULTI_FORMULAS) {
        let text = match a.get(*name) {
            None | Some(Value::Null) => continue,
            // `exprX:2` arrives as a number.
            Some(Value::Number(n)) => n.to_string(),
            Some(Value::String(s)) => s.clone(),
            Some(_) => return Err(format!("{name} is text")),
        };
        if (kind == MULTI) != MULTI_FORMULAS.contains(name) {
            return Err(match kind {
                MULTI => format!("Expression Multi takes {}", MULTI_FORMULAS.join(", ")),
                _ => format!("{name} is for Expression Multi; give expr"),
            });
        }
        if kind != MULTI || !text.trim().is_empty() {
            Expr::parse(&text).map_err(|err| {
                let which = if kind == MULTI {
                    format!(" in {name}")
                } else {
                    String::new()
                };
                format!(
                    "Expression error{which} at {}: {}",
                    err.position + 1,
                    err.message
                )
            })?;
        }
        out.push((*name, text));
    }
    Ok(out)
}

/// Sets checked `formulas` ([`formulas_arg`]) on `p`.
pub(crate) fn set_formulas(p: &mut Piece, formulas: &[(&'static str, String)]) {
    for (name, text) in formulas {
        if text.trim().is_empty() {
            p.names.remove(*name);
        } else {
            p.names.insert((*name).into(), text.clone());
        }
    }
}

/// Gives a new formula node its first formula.
pub(crate) fn start(p: &mut Piece) {
    if let Some(first) = formula_names(&p.kind).first() {
        p.names.insert((*first).into(), FIRST_FORMULA.into());
    }
}

/// An Expression Multi drives channels through links from its outputs, so
/// `output:` (the one channel other modifiers drive themselves) can't say
/// which output is meant.
pub(crate) fn refuse_output(kind: &str, gives_output: bool) -> Result<(), String> {
    if kind == MULTI && gives_output {
        return Err(format!(
            "Expression Multi has {} outputs: link one with operandi.rig.linkAdd driver:<piece>:{}",
            MULTI_OUTPUTS.len(),
            MULTI_OUTPUTS[0]
        ));
    }
    Ok(())
}

/// Why each formula of `p` that doesn't parse can't be read, by output.
pub fn errors(p: &Piece) -> Vec<(&'static str, crate::rig_expression::ParseError)> {
    formulas(p)
        .into_iter()
        .filter_map(|(output, text)| Some((output, Expr::parse(text).err()?)))
        .collect()
}

/// Whether a scene has an Expression Multi.
pub(crate) fn has_expression_multi(scene: &Scene) -> bool {
    scene.animation.rig.pieces.iter().any(|p| p.kind == MULTI)
}
