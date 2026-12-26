//! The MCP bridge's own calls for Python scripts: `operandi.item_get`, `operandi.mesh_check`,
//! `operandi.select`, `operandi.tool_run`, `operandi.material_set` ... run the same functions the
//! bridge's tools do, so a script reaches what an MCP client reaches
//! (transforms, component selection, interactive tools) without leaving
//! Python. [`BridgeHost`] is the host `python_run` uses; the app's host
//! answers through [`call`] too.
use crate::bridge::Result;
use operandi_core::Editor;
use serde_json::{Map, Value};

/// The calls a script may make, sorted. Each is the MCP tool of the same
/// name. The whole script is one undo step, but a tool run also needs its
/// own staging in case the script catches an error and carries on.
pub const CALLS: &[&str] = &[
    "backdrop_set",
    "camera_set",
    "environment_set",
    "item_get",
    "light_set",
    "material_get",
    "material_set",
    "mesh_check",
    "meshop_set",
    "render_outputs_get",
    "render_settings_get",
    "scene_info",
    "select",
    "selection_op",
    "shader_layer_add",
    "shader_layer_set",
    "shader_tree_get",
    "subdivision_set",
    "tool_run",
];

/// Runs the bridge call `name` on `e`. Calls that read answer what the
/// tool answers; calls that change the scene answer with the selection
/// afterwards (mode, active item and each mode's list), plus what they
/// made (`environment`, `layer`).
///
/// A refused call leaves `e` as it was, as the tool does: one is several
/// commands (`select` opens a selection gesture, `tool_run` a tool), and
/// stopping halfway would leave the app inside it.
pub fn call(e: &mut Editor, name: &str, args: &Map<String, Value>) -> Result<Value> {
    match name {
        "item_get" => crate::properties::item_get(e, args),
        "scene_info" => {
            let mut info = crate::bridge::scene_info_of(e);
            crate::scene_info_filter::apply(&mut info, args)?;
            Ok(info)
        }
        "mesh_check" => crate::mesh_check::mesh_check(e, args),
        "material_get" => crate::shading::material_get(e, args),
        "render_outputs_get" => crate::render_outputs::outputs_get(e, args),
        "render_settings_get" => crate::properties::render_settings_get(e, args),
        "shader_tree_get" => crate::shading::tree_get(e, args),
        _ => {
            let mut staged = e.clone();
            let answer = change(&mut staged, name, args)?;
            *e = staged;
            Ok(answer)
        }
    }
}

/// [`call`]'s calls that change the scene.
fn change(e: &mut Editor, name: &str, args: &Map<String, Value>) -> Result<Value> {
    let changed = match name {
        "environment_set" => {
            let id = crate::environment::environment_set(e, args)?;
            let mut out = crate::bridge::selection_json(e);
            out["environment"] = serde_json::json!({"id": id, "values": crate::environment::environment_json(e, id)?});
            return Ok(out);
        }
        "shader_layer_add" => {
            let id = crate::shading::layer_add(e, args)?;
            let mut out = crate::bridge::selection_json(e);
            out["layer"] = serde_json::json!(id);
            return Ok(out);
        }
        "backdrop_set" => crate::properties::backdrop_set(e, args),
        "camera_set" => crate::properties::camera_set(e, args),
        "light_set" => crate::properties::light_set(e, args),
        "material_set" => crate::shading::material_set(e, args),
        "meshop_set" => crate::properties::meshop_set(e, args),
        "select" => crate::bridge::select(e, args),
        "selection_op" => crate::bridge::selection_op(e, args),
        "shader_layer_set" => crate::shading::layer_set(e, args),
        "subdivision_set" => crate::shading::subdivision_set(e, args),
        "tool_run" => {
            // A caught CommandError must discard the entire failed tool
            // run, including activation, just like a direct bridge call.
            let mut staged = e.clone();
            crate::bridge::tool_run(&mut staged, args)?;
            *e = staged;
            Ok(())
        }
        _ => {
            return Err(format!(
                "{name} isn't a bridge call scripts can make; they are: {}",
                CALLS.join(", ")
            ));
        }
    };
    changed.map(|()| crate::bridge::selection_json(e))
}

/// An editor as a script's host with the bridge's calls: what
/// `python_run` runs scripts on.
pub struct BridgeHost<'a> {
    pub editor: &'a mut Editor,
    /// The app's answer to `operandi.project.paths`; none headless.
    pub project_paths_answer: Option<&'a str>,
    /// The kits whose functions its lines may run.
    pub kits: &'a operandi_kit_host::KitCalls,
}

impl BridgeHost<'_> {
    fn project_answer(&self, line: &str) -> Option<String> {
        if line.split_whitespace().next()? == "operandi.project.paths" {
            self.project_paths_answer.map(str::to_owned)
        } else {
            None
        }
    }
}

impl operandi_python::Host for BridgeHost<'_> {
    fn run(&mut self, line: &str) -> std::result::Result<Option<String>, String> {
        if let Some(answer) = self.project_answer(line) {
            return Ok(Some(answer));
        }
        operandi_python::EditorHost(self.editor).run(line)
    }
    fn editor(&mut self) -> &mut Editor {
        self.editor
    }
    fn query(&mut self, line: &str) -> std::result::Result<String, String> {
        match self.project_answer(line) {
            Some(answer) => Ok(answer),
            None => operandi_python::query_editor(self.editor, line),
        }
    }
    fn kit_script(&mut self, line: &str) -> Option<Result<operandi_python::Script>> {
        self.kits.line(self.editor, line)
    }
    fn bridge(&mut self, name: &str, args: &Map<String, Value>) -> Result<Value> {
        call(self.editor, name, args)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calls_stay_sorted() {
        assert!(CALLS.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn an_unknown_call_is_refused_by_name() {
        let mut e = Editor::default();
        let err = call(&mut e, "scene_new", &Map::new()).unwrap_err();
        assert!(err.contains("scene_new isn't a bridge call"), "{err}");
    }
}
