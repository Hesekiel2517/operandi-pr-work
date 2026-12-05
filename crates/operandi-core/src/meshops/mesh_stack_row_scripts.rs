//! Script commands for a mesh operation's Selection and Falloffs rows
//! (`selop.*`, `meshop.falloff*`), split out of
//! [`mesh_stack_editor::script_command`](crate::mesh_stack_editor) so
//! that function stays under the size limit.
use crate::meshop_selection::{SelKind, SelOp};
use crate::meshops::mesh_stack_editor::{IndexEdit, OpRef, OpRow, SelOpEdit};
use crate::{Command, Editor, Result};

type Args = serde_json::Map<String, serde_json::Value>;

/// The op picked in the Mesh Stack list.
pub(crate) fn selected_op(e: &Editor) -> Result<OpRef> {
    match e.meshop_row {
        Some(OpRow { item, op: Some(op) }) => Ok(OpRef { item, op }),
        _ => Err("Select a mesh operation first".into()),
    }
}

/// The op named by argument `key`, written op:<item>:<op>, else the
/// picked one.
pub(crate) fn op_or_selected(e: &Editor, a: &Args, key: &str) -> Result<OpRef> {
    match a.get(key) {
        None | Some(serde_json::Value::Null) => selected_op(e),
        Some(v) => v
            .as_str()
            .and_then(OpRef::parse)
            .ok_or_else(|| format!("{key} must be an op, written op:<item>:<op>")),
    }
}

/// The command a row script command makes; `None` for other names.
pub(crate) fn script_command(e: &Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    if name.starts_with("meshop.falloff") {
        return falloff_command(e, name, a);
    }
    if name.starts_with("selop.") {
        return selop_command(e, name, a);
    }
    Ok(None)
}

/// `meshop.falloff*`: Tool Chain falloffs (meshop_tool_chain.rs),
/// Operandi's own names.
fn falloff_command(e: &Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    use crate::command_exec::{opt_bool, opt_u64, req_str};
    let op_or_selected = |key: &str| op_or_selected(e, a, key);
    Ok(Some(match name {
        "meshop.falloffAdd" => {
            use crate::meshop_tool_chain::{FalloffEdit, FalloffKind};
            let word = req_str(a, "type")?;
            let kind = FalloffKind::parse(word).ok_or_else(|| {
                format!("“{word}” isn't a falloff type: use linear, radial, cylinder or noise")
            })?;
            Command::MeshOpFalloff(Box::new(FalloffEdit::Add {
                op: op_or_selected("op")?,
                kind,
            }))
        }
        "meshop.falloffLink" => {
            Command::MeshOpFalloff(Box::new(crate::meshop_tool_chain::FalloffEdit::Link {
                op: op_or_selected("op")?,
                falloff: opt_u64(a, "falloff")?.ok_or("falloff is required")?,
            }))
        }
        "meshop.falloffUnlink" => {
            Command::MeshOpFalloff(Box::new(crate::meshop_tool_chain::FalloffEdit::Unlink {
                op: op_or_selected("op")?,
                falloff: opt_u64(a, "falloff")?.ok_or("falloff is required")?,
            }))
        }
        "meshop.falloffLinkSet" => {
            use crate::meshop_tool_chain::FalloffBlend;
            let blend = match a.get("blend").filter(|v| !v.is_null()) {
                None => None,
                Some(v) => {
                    let word = v.as_str().ok_or("blend must be a word")?;
                    Some(FalloffBlend::parse(word).ok_or_else(|| {
                        format!(
                            "“{word}” isn't a blend: use {}",
                            FalloffBlend::ALL.map(|b| b.word()).join(", ")
                        )
                    })?)
                }
            };
            Command::MeshOpFalloff(Box::new(crate::meshop_tool_chain::FalloffEdit::SetRow {
                op: op_or_selected("op")?,
                falloff: opt_u64(a, "falloff")?.ok_or("falloff is required")?,
                enable: opt_bool(a, "enable")?,
                invert: opt_bool(a, "invert")?,
                blend,
            }))
        }
        "meshop.falloffMove" => {
            Command::MeshOpFalloff(Box::new(crate::meshop_tool_chain::FalloffEdit::Move {
                op: op_or_selected("op")?,
                falloff: opt_u64(a, "falloff")?.ok_or("falloff is required")?,
                position: opt_u64(a, "position")?.ok_or("position is required")? as usize,
            }))
        }
        "meshop.falloffSet" => {
            let falloff = opt_u64(a, "falloff")?.ok_or("falloff is required")?;
            let layers = a
                .get("layers")
                .filter(|v| !v.is_null())
                .ok_or("layers is required")?;
            // The command line gives JSON as text.
            let layers = match layers {
                serde_json::Value::String(t) => {
                    serde_json::from_str(t).map_err(|e| format!("layers: {e}"))?
                }
                v => v.clone(),
            };
            Command::MeshOpFalloff(Box::new(crate::meshop_tool_chain::FalloffEdit::Set {
                falloff,
                layers: serde_json::from_value(layers).map_err(|e| format!("layers: {e}"))?,
            }))
        }
        _ => return Ok(None),
    }))
}

/// `selop.*`: an op's selection rows.
fn selop_command(e: &Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    use crate::command_exec::{opt_bool, opt_u64, req_str};
    let selected_op = || selected_op(e);
    let op_or_selected = |key: &str| op_or_selected(e, a, key);
    Ok(Some(match name {
        "selop.indexcreate" => Command::MeshOpIndex {
            op: selected_op()?,
            edit: IndexEdit::Set,
        },
        "selop.selection" => {
            let mode = match a.get("mode") {
                None | Some(serde_json::Value::Null) => "set".to_string(),
                Some(v) => v.as_str().map_or_else(|| v.to_string(), str::to_owned),
            };
            Command::MeshOpIndex {
                op: op_or_selected("item")?,
                edit: IndexEdit::parse(&mode)
                    .ok_or("mode must be set, clear, add or remove (0 to 3)")?,
            }
        }
        "selop.create" => {
            let type_id = req_str(a, "type")?;
            let kind = SelKind::menu()
                .into_iter()
                .map(|(_, k)| k)
                .find(|k| {
                    serde_json::to_value(k)
                        .ok()
                        .and_then(|v| v["type"].as_str().map(str::to_owned))
                        .as_deref()
                        == Some(type_id)
                })
                .ok_or_else(|| format!("“{type_id}” isn't a selection operation"))?;
            Command::MeshOpSelOp {
                op: op_or_selected("item")?,
                edit: SelOpEdit::Add(SelOp::new(kind)),
            }
        }
        "selop.edit" => {
            let op = op_or_selected("item")?;
            let n = opt_u64(a, "index")?.ok_or("index is required")? as usize;
            if opt_bool(a, "remove")?.unwrap_or(false) {
                Command::MeshOpSelOp {
                    op,
                    edit: SelOpEdit::Remove(n),
                }
            } else if let Some(to) = opt_u64(a, "position")? {
                // #19: `selop.edit index:<n> position:<m>` reorders.
                Command::MeshOpSelOp {
                    op,
                    edit: SelOpEdit::Move(n, to as usize),
                }
            } else {
                let item = e
                    .scene
                    .item(op.item)
                    .ok_or("That mesh item doesn't exist")?;
                let current = item
                    .mesh_stack
                    .as_ref()
                    .and_then(|s| s.index_of(op.op).map(|i| &s.ops[i]))
                    .and_then(|o| o.selection.get(n))
                    .and_then(|l| l.view(&e.scene.selection_items))
                    .ok_or("That selection operation doesn't exist")?;
                let mut v = serde_json::to_value(&current).map_err(|e| e.to_string())?;
                let changes = a
                    .get("values")
                    .and_then(|v| v.as_object())
                    .ok_or("values must be an object of selection-op values")?;
                for (k, x) in changes {
                    if k == "type" || v.get(k).is_none() {
                        return Err(format!("The selection operation has no value “{k}”"));
                    }
                    v[k] = x.clone();
                }
                let next: SelOp = serde_json::from_value(v).map_err(|e| e.to_string())?;
                Command::MeshOpSelOp {
                    op,
                    edit: SelOpEdit::Set(n, next),
                }
            }
        }
        _ => return Ok(None),
    }))
}
