//! The Vertex Maps list's forms (morph maps, SPEC-MORPHS v1.1):
//!
//! - New Map… in the list's tool row (MRF-10, CLR-01): Type (Weight,
//!   Relative Morph, Absolute Morph, RGB or RGBA Map) and Name; Init Value
//!   with Value for a weight map or Color for an RGB map (CLR-02). They do
//!   nothing on a morph, and an RGBA map's starting alpha isn't measured
//!   yet (CLR-Q01), so those start without. Runs `vertMap.new`.
//! - Apply Morph… on a morph's row menu (MRF-30): Amount in percent, into
//!   the base, or into the picked morph when one is picked. Runs
//!   `operandi.morph.apply`.
//! - Set Value… on a morph's row menu (MRF-18): one component of the picked
//!   morph on the selected points. Runs `operandi.morph.setValue`. The
//!   picked colour map's runs `operandi.colorMap.setValue` (CLR-30).
//!
//! The forms are menus that stay open while typing (#1378) and close on OK
//! or a click outside, like the Sculpt form's New Weight Map….
use crate::*;
use operandi_core::color_maps::ColorKind;
use operandi_core::morph_maps::MorphKind;

/// What New Map… makes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum NewMapType {
    #[default]
    Weight,
    Morph(MorphKind),
    Color(ColorKind),
}
impl NewMapType {
    const ALL: [NewMapType; 5] = [
        NewMapType::Weight,
        NewMapType::Morph(MorphKind::Relative),
        NewMapType::Morph(MorphKind::Absolute),
        NewMapType::Color(ColorKind::Rgb),
        NewMapType::Color(ColorKind::Rgba),
    ];
    fn label(self) -> &'static str {
        match self {
            NewMapType::Weight => "Weight Map",
            NewMapType::Morph(MorphKind::Relative) => "Relative Morph Map",
            NewMapType::Morph(MorphKind::Absolute) => "Absolute Morph Map",
            NewMapType::Color(kind) => kind.label(),
        }
    }
}

/// The forms' fields (view state, not saved).
pub(crate) struct VertexMapDrafts {
    pub kind: NewMapType,
    pub name: String,
    pub init: bool,
    pub value: f64,
    /// An RGB map's Init colour.
    pub color: [f64; 3],
    /// Apply Morph's Amount, in percent.
    pub amount: f64,
    /// Set Value's component (0 X, 1 Y, 2 Z) and value.
    pub axis: usize,
    pub set_value: f64,
    /// The colour map's Set Value component (0 R, 1 G, 2 B, 3 A).
    pub component: usize,
}
impl Default for VertexMapDrafts {
    fn default() -> Self {
        Self {
            kind: NewMapType::Weight,
            name: "Weight Map".into(),
            init: false,
            value: 0.,
            color: [1.; 3],
            amount: 100.,
            axis: 0,
            set_value: 0.,
            component: 0,
        }
    }
}

/// A form in a menu that a click inside doesn't close (#1378).
fn form_config() -> egui::containers::menu::MenuConfig {
    egui::containers::menu::MenuConfig::new()
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
}

impl Operandi {
    /// The tool row's New Map… button (MRF-10, MRF-12).
    pub(crate) fn new_vertex_map_button(&mut self, ui: &mut Ui) {
        let (r, _) = egui::containers::menu::MenuButton::new("New Map…")
            .config(form_config())
            .ui(ui, |ui| self.new_vertex_map_form(ui));
        r.on_hover_text("vertMap.new · add a weight, morph or colour map to the active meshes");
    }

    fn new_vertex_map_form(&mut self, ui: &mut Ui) {
        self.menu_owned_input = true;
        let mut drafts = std::mem::take(&mut self.vertex_maps.drafts);
        ui.horizontal(|ui| {
            crate::option_row::label(ui, "Type");
            crate::controls::dropdown::ComboBox::from_id_salt("new-vertex-map-type")
                .selected_text(drafts.kind.label())
                .show_ui(ui, |ui| {
                    for kind in NewMapType::ALL {
                        if ui
                            .add(egui::Button::selectable(drafts.kind == kind, kind.label()))
                            .clicked()
                        {
                            // A name still at the old type's start follows the type.
                            if drafts.name == drafts.kind.label() || drafts.name.is_empty() {
                                drafts.name = kind.label().into();
                            }
                            drafts.kind = kind;
                        }
                    }
                });
        });
        ui.horizontal(|ui| {
            crate::option_row::label(ui, "Name");
            crate::controls::field_edit::add_singleline(ui, &mut drafts.name);
        });
        let rgb = drafts.kind == NewMapType::Color(ColorKind::Rgb);
        if rgb || drafts.kind == NewMapType::Weight {
            ui.checkbox(&mut drafts.init, "Init Value");
            use crate::unavailable::Gate;
            ui.gated_ui(
                crate::unavailable::unless(
                    drafts.init,
                    "Turn on Init Value to give every point a value",
                ),
                |ui| {
                    ui.horizontal(|ui| {
                        if rgb {
                            crate::option_row::label(ui, "Color");
                            let options = crate::colour_field::Options::scene();
                            crate::colour_field::show(ui, &mut drafts.color, options);
                        } else {
                            crate::option_row::label(ui, "Value");
                            let value = &mut drafts.value;
                            ui.add(crate::numeric_tab::DragValue::new(value).speed(0.01));
                        }
                    });
                },
            );
        }
        if ui.button("OK").clicked() {
            let cmd = match drafts.kind {
                NewMapType::Weight => Command::NewWeightMap {
                    name: drafts.name.clone(),
                    value: drafts.init.then_some(drafts.value),
                },
                NewMapType::Morph(kind) => Command::NewMorph {
                    name: drafts.name.clone(),
                    kind,
                },
                NewMapType::Color(kind) => Command::NewColorMap {
                    name: drafts.name.clone(),
                    kind,
                    value: (rgb && drafts.init)
                        .then(|| glam::DVec3::from_array(drafts.color).extend(1.)),
                },
            };
            if self.run_ok(cmd) {
                ui.close();
            }
        }
        self.vertex_maps.drafts = drafts;
    }

    /// A morph row's Apply Morph… (MRF-30).
    pub(crate) fn apply_morph_menu(&mut self, ui: &mut Ui, source: &str) {
        let into = self.editor.edit_morph().map(str::to_owned);
        let tip = match &into {
            Some(t) => {
                format!("operandi.morph.apply · add a share of {source} to the picked morph {t}")
            }
            None => format!("operandi.morph.apply · add a share of {source} to the base mesh"),
        };
        let (r, _) = egui::containers::menu::SubMenuButton::new("Apply Morph…")
            .config(form_config())
            .ui(ui, |ui| {
                self.menu_owned_input = true;
                ui.horizontal(|ui| {
                    crate::option_row::label(ui, "Amount");
                    ui.add(
                        crate::numeric_tab::DragValue::new(&mut self.vertex_maps.drafts.amount)
                            .speed(1.)
                            .suffix(" %"),
                    );
                });
                if ui.button("OK").clicked() {
                    let cmd = Command::ApplyMorph {
                        source: source.to_owned(),
                        amount: self.vertex_maps.drafts.amount / 100.,
                    };
                    if self.run_ok(cmd) {
                        ui.close();
                    }
                }
            });
        r.on_hover_text(tip);
    }

    /// The picked morph's Set Value… (MRF-18).
    pub(crate) fn morph_set_value_menu(&mut self, ui: &mut Ui) {
        let (r, _) = egui::containers::menu::SubMenuButton::new("Set Value…")
            .config(form_config())
            .ui(ui, |ui| {
                self.menu_owned_input = true;
                let drafts = &mut self.vertex_maps.drafts;
                ui.horizontal(|ui| {
                    crate::option_row::label(ui, "Component");
                    for (axis, label) in ["X", "Y", "Z"].into_iter().enumerate() {
                        if ui
                            .add(egui::Button::selectable(drafts.axis == axis, label))
                            .clicked()
                        {
                            drafts.axis = axis;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    crate::option_row::label(ui, "Value");
                    ui.add(crate::numeric_tab::DragValue::new(&mut drafts.set_value).speed(0.01));
                });
                if ui.button("OK").clicked() {
                    let cmd = Command::SetMorphValue {
                        axis: drafts.axis,
                        value: drafts.set_value,
                    };
                    if self.run_ok(cmd) {
                        ui.close();
                    }
                }
            });
        r.on_hover_text("operandi.morph.setValue · set one component of the picked morph on the selected points");
    }

    /// The picked colour map's Set Value… (CLR-30).
    pub(crate) fn color_set_value_menu(&mut self, ui: &mut Ui, kind: ColorKind) {
        let (r, _) = egui::containers::menu::SubMenuButton::new("Set Value…")
            .config(form_config())
            .ui(ui, |ui| {
                self.menu_owned_input = true;
                let drafts = &mut self.vertex_maps.drafts;
                drafts.component = drafts.component.min(kind.components() - 1);
                ui.horizontal(|ui| {
                    crate::option_row::label(ui, "Component");
                    let names = ["R", "G", "B", "A"];
                    for (n, label) in names.into_iter().take(kind.components()).enumerate() {
                        if ui
                            .add(egui::Button::selectable(drafts.component == n, label))
                            .clicked()
                        {
                            drafts.component = n;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    crate::option_row::label(ui, "Value");
                    ui.add(crate::numeric_tab::DragValue::new(&mut drafts.set_value).speed(0.01));
                });
                if ui.button("OK").clicked() {
                    let cmd = Command::SetColorMapValue {
                        component: drafts.component,
                        value: drafts.set_value,
                    };
                    if self.run_ok(cmd) {
                        ui.close();
                    }
                }
            });
        r.on_hover_text("operandi.colorMap.setValue · set one component of the picked colour map on the selected points, edges or polygons, or on every point when nothing is selected");
    }
}
