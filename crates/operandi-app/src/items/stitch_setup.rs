//! Stitch Mesh Setup (`operandi.stitch.setup`, spec STM-17): asks for the
//! stitch and where its curves come from (UIC-80..99). The mesh the
//! stitches rest on is the selected one. OK runs a `stitchPtGen.addNew`
//! line with the dialog's values, so the record replays them (UIC-224).
//!
//! Unconfirmed, and all kept in this file so they are easy to change:
//! - the first Curve Source is New Mesh ([`FIRST_SOURCE`]), from the
//!   reference's documentation rather than seen;
//! - Existing Curve Mesh is greyed unless Curve Source is Existing Mesh
//!   ([`rows`]), our own rule (UIC-92);
//! - Curve Type is left out until it is known what it changes.
use crate::*;
use create_tools::curve_hands_on::CurveDialog;
use operandi_core::duplication::stitch_item::only_curves;
use operandi_core::duplication::stitch_shapes::StitchShape;

pub(crate) const VERB: &str = "operandi.stitch.setup";
const TITLE: &str = "Stitch Mesh Setup";

/// Curve Source's choices in the spec's order, with `addNew`'s word.
const SOURCES: [(&str, &str); 4] = [
    ("Selected Edges (Procedural)", "edges"),
    ("Selected Edges (Unlinked)", "unlinked"),
    ("New Mesh", NEW),
    ("Existing Mesh", EXISTING),
];
const NEW: &str = "new";
const EXISTING: &str = "curves";
/// Curve Source until one is remembered: New Mesh.
const FIRST_SOURCE: usize = 2;

/// The open dialog and the meshes its lists name, in order.
pub(crate) struct StitchSetup {
    pub form: form::Dialog,
    meshes: Vec<u64>,
}

/// The scene's meshes by id and name, and which rows start on which.
struct Offered {
    meshes: Vec<(u64, String)>,
    /// The second selected mesh that isn't curves: the stitch.
    stitch: Option<u64>,
    /// The selected mesh of curves.
    curves: Option<u64>,
}

impl Offered {
    fn of(scene: &operandi_core::Scene) -> Self {
        let meshes: Vec<(u64, String)> = (scene.items.iter())
            .filter(|i| i.is_mesh() && i.environment.is_none())
            .map(|i| (i.id, i.name.clone()))
            .collect();
        let picked: Vec<u64> = (scene.picked_items().into_iter())
            .filter(|id| meshes.iter().any(|(m, _)| m == id))
            .collect();
        let (curves, others): (Vec<u64>, Vec<u64>) =
            picked.into_iter().partition(|&id| only_curves(scene, id));
        Self {
            meshes,
            stitch: others.get(1).copied(),
            curves: curves.first().copied(),
        }
    }

    /// The place of mesh `id` in a list with `before` entries above the
    /// meshes; the first entry when there is none.
    fn place(&self, id: Option<u64>, before: usize) -> usize {
        let at = self.meshes.iter().position(|(m, _)| Some(*m) == id);
        at.map_or(0, |at| before + at)
    }
}

/// STM-17's rows, without the two preset fields and Curve Type.
fn rows(offered: &Offered) -> Vec<form::Row> {
    use form::{Row, When};
    let names = || offered.meshes.iter().map(|(_, name)| name.as_str());
    let shapes = StitchShape::ALL.map(StitchShape::label);
    let stitches: Vec<&str> = shapes.into_iter().chain(names()).collect();
    let curves: Vec<&str> = ["(none)"].into_iter().chain(names()).collect();
    let existing = (SOURCES.iter()).position(|(_, word)| *word == EXISTING);
    vec![
        Row::choice(
            "stitch",
            "Stitch Mesh",
            &stitches,
            offered.place(offered.stitch, shapes.len()),
        )
        .fresh()
        .tip("One stitch to lay along the curves: a built-in shape, or a mesh of your own"),
        Row::choice(
            "source",
            "Curve Source",
            &SOURCES.map(|(label, _)| label),
            FIRST_SOURCE,
        )
        .tip(
            "Procedural: follows the selected edges as the mesh changes. Unlinked: one smooth curve made from them. New Mesh: an empty mesh to draw curves in",
        ),
        Row::choice(
            "existing",
            "Existing Curve Mesh",
            &curves,
            offered.place(offered.curves, 1),
        )
        .fresh()
        .when(When::ChoiceIn("source", existing.into_iter().collect()))
        .tip("The mesh with the curves. Set Curve Source to Existing Mesh to pick one"),
    ]
}

/// The line the dialog's values run.
fn line(values: &form::Values, meshes: &[u64]) -> String {
    let (_, along) = SOURCES[values.choice("source").min(SOURCES.len() - 1)];
    let mut line = format!("stitchPtGen.addNew along:{along}");
    let picked = values.choice("stitch");
    if let Some(shape) = StitchShape::ALL.get(picked) {
        line += &format!(" shape:{}", shape.key());
    } else if let Some(id) = meshes.get(picked - StitchShape::ALL.len()) {
        line += &format!(" stitch:{id}");
    }
    let source = values.choice("existing").checked_sub(1);
    if along == EXISTING
        && let Some(id) = source.and_then(|at| meshes.get(at))
    {
        line += &format!(" source:{id}");
    }
    line
}

impl Operandi {
    /// `operandi.stitch.setup`: opens the dialog on the selected mesh.
    pub(crate) fn stitch_setup(&mut self) {
        if self.curve_dialog.is_some() || self.has_modal() {
            self.status = format!("Close the open dialog before {TITLE}");
            return;
        }
        let scene = &self.editor.scene;
        let a_mesh = |id: u64| scene.item(id).is_some_and(|i| i.is_mesh());
        if !scene.picked_items().into_iter().any(a_mesh) {
            let why = "Select the mesh to stitch on first".to_owned();
            self.last_failure = Some(why.clone());
            self.status = why;
            return;
        }
        let offered = Offered::of(scene);
        self.curve_dialog = Some(CurveDialog::StitchSetup(StitchSetup {
            form: self.form_dialog(TITLE, rows(&offered)),
            meshes: offered.meshes.into_iter().map(|(id, _)| id).collect(),
        }));
    }

    /// One frame of the open dialog. A refused OK keeps it open with the
    /// reason.
    pub(crate) fn stitch_setup_frame(&mut self, ctx: &Context, mut setup: StitchSetup) {
        match self.show_form(ctx, &mut setup.form) {
            form::Outcome::Cancel => {
                self.history.dialog_source = None;
                self.status = format!("{TITLE} canceled; nothing changed");
            }
            form::Outcome::Ok => {
                let line = line(&setup.form.values, &setup.meshes);
                if self.execute_dialog_line(&line).is_err() {
                    setup.form.error = Some(self.status.clone());
                    self.curve_dialog = Some(CurveDialog::StitchSetup(setup));
                    return;
                }
                self.remember_form(&setup.form);
                let drawn = SOURCES[setup.form.values.choice("source")].1 == NEW;
                if let Some(curves) = self.editor.scene.active().filter(|_| drawn) {
                    self.status =
                        format!("Draw a curve in {}; the stitches follow it", curves.name);
                }
            }
            _ => self.curve_dialog = Some(CurveDialog::StitchSetup(setup)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{draw, key};

    /// A selected box, and the dialog opened on it from the menu.
    fn open() -> Operandi {
        let mut a = Operandi::empty();
        a.run(Command::NewMesh);
        let mesh = operandi_core::Mesh::box_mesh(glam::DVec3::ZERO, glam::DVec3::ONE, 0).unwrap();
        let item = a.editor.scene.active_mut().unwrap();
        item.mesh = mesh.into();
        item.name = "Sofa".into();
        a.execute_from(operandi_core::Source::Button, VERB);
        assert!(a.curve_dialog.is_some(), "{}", a.status);
        a
    }

    fn choose(a: &mut Operandi, row: &str, to: usize) {
        let Some(CurveDialog::StitchSetup(setup)) = a.curve_dialog.as_mut() else {
            panic!("no dialog: {}", a.status);
        };
        setup.form.values.set(row, form::Value::Choice(to));
    }

    fn press(a: &mut Operandi, which: Key) {
        let ctx = Context::default();
        let size = vec2(1400., 900.);
        draw(a, &ctx, size, vec![]);
        draw(a, &ctx, size, vec![key(which)]);
    }

    fn named(a: &Operandi, name: &str) -> bool {
        a.editor.scene.items.iter().any(|i| i.name == name)
    }

    #[test]
    fn ok_adds_stitches_and_selects_the_new_curve_mesh() {
        let mut a = open();
        let before = a.editor.scene.clone();
        press(&mut a, Key::Escape);
        assert!(a.curve_dialog.is_none());
        assert_eq!(a.editor.scene, before, "Cancel changes nothing");
        a.execute(VERB);
        let steps = a.editor.history.undo.len();
        press(&mut a, Key::Enter);
        assert!(a.curve_dialog.is_none(), "{}", a.status);
        assert_eq!(a.editor.history.undo.len(), steps + 1);
        assert!(named(&a, "Sofa_StitchItem"));
        let active = a.editor.scene.active().unwrap();
        assert_eq!(active.name, "Sofa_CurveSource");
        assert!(a.status.contains("Draw a curve"), "{}", a.status);
        let records = &a.editor.history.undo.last().unwrap().records.0;
        let ran = "stitchPtGen.addNew along:new shape:thread";
        assert!(records[0].line.contains(ran), "{}", records[0].line);
        a.run(Command::Undo);
        assert!(!named(&a, "Sofa_StitchItem") && !named(&a, "Sofa_CurveSource"));
    }

    #[test]
    fn a_refusal_stays_open_with_the_reason() {
        let mut a = open();
        let before = a.editor.scene.clone();
        choose(&mut a, "source", 0);
        press(&mut a, Key::Enter);
        let Some(CurveDialog::StitchSetup(setup)) = a.curve_dialog.as_ref() else {
            panic!("closed: {}", a.status);
        };
        let error = setup.form.error.as_deref().unwrap_or_default();
        assert!(error.contains("Select the edges"), "{error}");
        assert_eq!(a.editor.scene, before);
        // No mesh selected: it says so instead of opening.
        let mut a = Operandi::empty();
        a.execute(VERB);
        assert!(a.curve_dialog.is_none());
        assert!(a.status.contains("Select the mesh"), "{}", a.status);
    }

    #[test]
    fn the_lists_name_the_meshes_they_run_with() {
        let a = open();
        let offered = Offered::of(&a.editor.scene);
        let rows = rows(&offered);
        form::check_rows(&rows).unwrap();
        let mut values = form::Values::defaults(&rows);
        assert!(!values.enabled(&rows[2]), "greyed for New Mesh");
        values.set("stitch", form::Value::Choice(StitchShape::ALL.len() + 1));
        values.set("source", form::Value::Choice(3));
        values.set("existing", form::Value::Choice(1));
        assert!(values.enabled(&rows[2]));
        assert_eq!(
            line(&values, &[7, 9]),
            "stitchPtGen.addNew along:curves stitch:9 source:7"
        );
    }
}
