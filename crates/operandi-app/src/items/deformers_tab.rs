//! The Setup set's Deformers tab (DEFORMERS.md, DFT-01..19): its commands'
//! state, and the Lattice, Wrap, Spline, Bezier and Curve Constraint windows. The buttons are plain form buttons
//! (`toolbox.setup.deformers.json`); core's `add_deformer.rs` does the work.
use crate::command_handlers::{Commands, on_words};
use crate::form::{Row, Unit};
use crate::*;
use operandi_core::add_deformer::{
    LatticeSetup, MOST_DIVISIONS, MOST_NODES, SplineSetup, TabDeformer,
};
use operandi_core::command_runtime::CommandState;

const LATTICE: &str = "deform.lattice.create";
const SPLINE: &str = "deform.spline.create";
const BEZIER: &str = "deform.bezier.create";
const CONSTRAINT: &str = "deform.crvConst.create";
const WRAP: &str = "deform.wrap.create";

/// The open Lattice window and the items its Parent to list names, after
/// the mesh itself and (none).
pub(crate) struct LatticeDialog {
    form: form::Dialog,
    parents: Vec<u64>,
}

/// The deformer a line's `rest` names: `deform.bend` or `type:deform.bend`.
fn named(rest: &str) -> Option<TabDeformer> {
    let word = rest.split_whitespace().next()?;
    let word = match word.split_once(':') {
        Some((key, value)) if key.eq_ignore_ascii_case("type") => value,
        _ => word,
    };
    TabDeformer::parse(word)
}

/// The command line the window's values make.
fn line(v: &form::Values, parents: &[u64]) -> String {
    let parent = match v.choice("parent") {
        0 => String::new(),
        1 => " parent:none".into(),
        n => parents
            .get(n - 2)
            .map(|id| format!(" parent:{id}"))
            .unwrap_or_default(),
    };
    format!(
        "{LATTICE} divX:{} divY:{} divZ:{} autoFit:{}{parent}",
        v.number("divX"),
        v.number("divY"),
        v.number("divZ"),
        v.bool("autoFit"),
    )
}

/// The open Wrap window and the meshes its Cage Mesh list names.
pub(crate) struct WrapDialog {
    form: form::Dialog,
    cages: Vec<u64>,
}

impl WrapDialog {
    /// The command line the window's values make.
    fn line(&self) -> Option<String> {
        let cage = self.cages.get(self.form.values.choice("cage"))?;
        Some(format!("{WRAP} cage:{cage}"))
    }
}

/// The open Curve Constraint window and the meshes its Curve list names.
pub(crate) struct ConstraintDialog {
    form: form::Dialog,
    curves: Vec<u64>,
}

impl ConstraintDialog {
    /// The command line the window's values make.
    fn line(&self) -> String {
        match self.curves.get(self.form.values.choice("curve")) {
            Some(curve) => format!("{CONSTRAINT} curve:{curve}"),
            None => format!("{CONSTRAINT} curve:none"),
        }
    }
}

/// The open Spline or Bezier window (SPB-40: the same rows).
pub(crate) struct NodesDialog {
    form: form::Dialog,
    command: &'static str,
}

/// What a node window is called.
fn nodes_title(command: &str) -> &'static str {
    if command == BEZIER {
        "Bezier"
    } else {
        "Spline"
    }
}

/// The command line a node window's values make.
fn nodes_line(command: &str, v: &form::Values) -> String {
    if v.bool("useMesh") {
        return format!("{command} useMesh:true");
    }
    format!(
        "{command} number:{} axis:{} length:{}",
        v.number("number"),
        ["x", "y", "z"][v.choice("axis").min(2)],
        v.number("length"),
    )
}

impl Operandi {
    /// Opens the Spline or Bezier window; nothing is made before OK
    /// (DFT-10).
    fn ask_nodes(&mut self, command: &'static str) {
        if self.spline_dialog.is_some() {
            return;
        }
        if self.has_modal() {
            self.status = format!("Close the open dialog before {}", nodes_title(command));
            return;
        }
        let (number, axis, length) = match self.editor.spline_start() {
            Ok(SplineSetup::Along {
                number,
                axis,
                length,
            }) => (number, axis, length),
            Ok(SplineSetup::MeshCurve) => return,
            Err(e) => {
                self.status = e;
                return;
            }
        };
        let along = form::When::Unchecked("useMesh");
        let rows = vec![
            Row::check("useMesh", "Use Selected Mesh", false)
                .fresh()
                .tip("Put a node on each point of the selected mesh's curve"),
            Row::number("number", "Number", Unit::Count, f64::from(number))
                .range(2., f64::from(MOST_NODES))
                .when(along.clone())
                .tip("How many nodes"),
            Row::choice("axis", "Axis", &["X", "Y", "Z"], axis)
                .fresh()
                .when(along.clone())
                .tip("The nodes lie along this axis, around the middle of the scene"),
            Row::number("length", "Length", Unit::Distance, length)
                .fresh()
                .when(along)
                .tip("From the first node to the last"),
        ];
        self.spline_dialog = Some(NodesDialog {
            form: self.form_dialog(nodes_title(command), rows),
            command,
        });
    }

    /// The open Spline or Bezier window, once per frame.
    pub(crate) fn show_spline_dialog(&mut self, ctx: &Context) {
        let Some(NodesDialog { mut form, command }) = self.spline_dialog.take() else {
            return;
        };
        match self.show_form(ctx, &mut form) {
            form::Outcome::Cancel => {
                self.status = format!("{} canceled; nothing changed", nodes_title(command));
            }
            form::Outcome::Ok => {
                self.remember_form(&form);
                let line = nodes_line(command, &form.values);
                if let Err(e) = self.execute_reporting(self.history.ui_source, &line) {
                    form.error = Some(e);
                    self.spline_dialog = Some(NodesDialog { form, command });
                }
            }
            _ => self.spline_dialog = Some(NodesDialog { form, command }),
        }
    }

    /// Opens the Curve Constraint window; nothing is made before OK (DFT-10).
    fn ask_constraint(&mut self) {
        if self.constraint_dialog.is_some() {
            return;
        }
        if self.has_modal() {
            self.status = "Close the open dialog before Curve Constraint".into();
            return;
        }
        let curves = match self.editor.constraint_curves() {
            Ok(curves) => curves,
            Err(e) => {
                self.status = e;
                return;
            }
        };
        let scene = &self.editor.scene;
        let mut names: Vec<&str> = (curves.iter())
            .filter_map(|&id| scene.item(id))
            .map(|i| i.name.as_str())
            .collect();
        if names.is_empty() {
            names.push("(none)");
        }
        let rows = vec![
            Row::choice("curve", "Curve", &names, 0)
                .fresh()
                .tip("The mesh whose curve pulls the selected one toward it"),
        ];
        let form = self.form_dialog("Curve Constraint", rows);
        self.constraint_dialog = Some(ConstraintDialog { form, curves });
    }

    /// The open Curve Constraint window, once per frame.
    pub(crate) fn show_constraint_dialog(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.constraint_dialog.take() else {
            return;
        };
        match self.show_form(ctx, &mut dialog.form) {
            form::Outcome::Cancel => {
                self.status = "Curve Constraint canceled; nothing changed".into();
            }
            form::Outcome::Ok => {
                self.remember_form(&dialog.form);
                if let Err(e) = self.execute_reporting(self.history.ui_source, &dialog.line()) {
                    dialog.form.error = Some(e);
                    self.constraint_dialog = Some(dialog);
                }
            }
            _ => self.constraint_dialog = Some(dialog),
        }
    }

    /// Opens the Wrap window; nothing is made before OK (DFT-10).
    fn ask_wrap(&mut self) {
        if self.wrap_dialog.is_some() {
            return;
        }
        if self.has_modal() {
            self.status = "Close the open dialog before Wrap".into();
            return;
        }
        let cages = match self.editor.wrap_cages() {
            Ok(cages) => cages,
            Err(e) => {
                self.status = e;
                return;
            }
        };
        let scene = &self.editor.scene;
        let names: Vec<&str> = (cages.iter())
            .filter_map(|&id| scene.item(id))
            .map(|i| i.name.as_str())
            .collect();
        let rows = vec![
            Row::choice("cage", "Cage Mesh", &names, 0)
                .fresh()
                .tip("A closed mesh around the selected one: moving its points bends the mesh"),
        ];
        let form = self.form_dialog("Wrap", rows);
        self.wrap_dialog = Some(WrapDialog { form, cages });
    }

    /// The open Wrap window, once per frame.
    pub(crate) fn show_wrap_dialog(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.wrap_dialog.take() else {
            return;
        };
        match self.show_form(ctx, &mut dialog.form) {
            form::Outcome::Cancel => self.status = "Wrap canceled; nothing changed".into(),
            form::Outcome::Ok => {
                self.remember_form(&dialog.form);
                let made = match dialog.line() {
                    Some(line) => self.execute_reporting(self.history.ui_source, &line),
                    None => Err("Pick a Cage Mesh".into()),
                };
                if let Err(e) = made {
                    dialog.form.error = Some(e);
                    self.wrap_dialog = Some(dialog);
                }
            }
            _ => self.wrap_dialog = Some(dialog),
        }
    }

    /// Opens the Lattice window; nothing is made before OK (DFT-10).
    fn ask_lattice(&mut self) {
        if self.lattice_dialog.is_some() {
            return;
        }
        if self.has_modal() {
            self.status = "Close the open dialog before Lattice".into();
            return;
        }
        let mesh = match self.editor.lattice_target() {
            Ok(mesh) => mesh,
            Err(e) => {
                self.status = e;
                return;
            }
        };
        let scene = &self.editor.scene;
        let mut names = vec![
            scene
                .item(mesh)
                .map_or_else(String::new, |i| i.name.clone()),
            "(none)".to_owned(),
        ];
        let mut parents = Vec::new();
        for item in scene.items.iter().filter(|i| i.id != mesh) {
            names.push(item.name.clone());
            parents.push(item.id);
        }
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let start = LatticeSetup::default();
        let part = |key, label, n: u32| {
            Row::number(key, label, Unit::Count, f64::from(n))
                .range(1., f64::from(MOST_DIVISIONS))
                .tip("Parts along this axis; there is one more control point than parts")
        };
        let [x, y, z] = start.divisions;
        let rows = vec![
            part("divX", "Division X", x),
            part("divY", "Division Y", y),
            part("divZ", "Division Z", z),
            Row::check("autoFit", "Auto Fitting", start.auto_fit)
                .tip("The lattice starts as exactly the mesh's box"),
            Row::choice("parent", "Parent to", &names, 0)
                .fresh()
                .tip("The item the lattice goes under, so it moves along with it"),
        ];
        let form = self.form_dialog("Lattice", rows);
        self.lattice_dialog = Some(LatticeDialog { form, parents });
    }

    /// The open Lattice window, once per frame.
    pub(crate) fn show_lattice_dialog(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.lattice_dialog.take() else {
            return;
        };
        match self.show_form(ctx, &mut dialog.form) {
            form::Outcome::Cancel => self.status = "Lattice canceled; nothing changed".into(),
            form::Outcome::Ok => {
                self.remember_form(&dialog.form);
                let line = line(&dialog.form.values, &dialog.parents);
                if let Err(e) = self.execute_reporting(self.history.ui_source, &line) {
                    dialog.form.error = Some(e);
                    self.lattice_dialog = Some(dialog);
                }
            }
            _ => self.lattice_dialog = Some(dialog),
        }
    }
}

/// Whether `command` (Spline or Bezier) can run, and whether its window is up.
fn nodes_state(a: &Operandi, command: &str) -> CommandState {
    let mut state = CommandState::unless(a.editor.lattice_target().err().as_deref());
    state.on = (a.spline_dialog.as_ref()).is_some_and(|d| d.command == command);
    state
}

pub(crate) fn register(r: &mut Commands) {
    on_words(r, &["item.addDeformer", "weightMap.addDeformer"], |a, c| {
        a.headless_command(c.line);
    });
    // Bare, it opens its window.
    on_words(r, &[LATTICE], |a, c| {
        if c.rest.trim().is_empty() {
            a.ask_lattice();
        } else {
            a.headless_command(c.line);
        }
    });
    on_words(r, &[SPLINE, BEZIER], |a, c| {
        if !c.rest.trim().is_empty() {
            a.headless_command(c.line);
        } else if c.line.trim().eq_ignore_ascii_case(BEZIER) {
            a.ask_nodes(BEZIER);
        } else {
            a.ask_nodes(SPLINE);
        }
    });
    r.answer(SPLINE, |a, _| nodes_state(a, SPLINE))
        .unwrap_or_else(|e| panic!("{e}"));
    r.answer(BEZIER, |a, _| nodes_state(a, BEZIER))
        .unwrap_or_else(|e| panic!("{e}"));
    on_words(r, &[CONSTRAINT], |a, c| {
        if c.rest.trim().is_empty() {
            a.ask_constraint();
        } else {
            a.headless_command(c.line);
        }
    });
    r.answer(CONSTRAINT, |a, _| {
        let mut state = CommandState::unless(a.editor.lattice_target().err().as_deref());
        state.on = a.constraint_dialog.is_some();
        state
    })
    .unwrap_or_else(|e| panic!("{e}"));
    on_words(r, &[WRAP], |a, c| {
        if c.rest.trim().is_empty() {
            a.ask_wrap();
        } else {
            a.headless_command(c.line);
        }
    });
    r.answer(WRAP, |a, _| {
        let mut state = CommandState::unless(a.editor.wrap_cages().err().as_deref());
        state.on = a.wrap_dialog.is_some();
        state
    })
    .unwrap_or_else(|e| panic!("{e}"));
    r.answer("item.addDeformer", |a, c| {
        let deformer = named(c.rest);
        let problem = deformer.and_then(|d| a.editor.add_deformer_problem(d));
        CommandState::unless(problem.as_deref())
    })
    .unwrap_or_else(|e| panic!("{e}"));
    r.answer("weightMap.addDeformer", |a, _| {
        let problem = a.editor.add_deformer_problem(TabDeformer::Transform);
        CommandState::unless(problem.as_deref())
    })
    .unwrap_or_else(|e| panic!("{e}"));
    r.answer(LATTICE, |a, _| {
        let mut state = CommandState::unless(a.editor.lattice_target().err().as_deref());
        state.on = a.lattice_dialog.is_some();
        state
    })
    .unwrap_or_else(|e| panic!("{e}"));
}

#[cfg(test)]
#[path = "deformers_tab_tests.rs"]
mod tests;
