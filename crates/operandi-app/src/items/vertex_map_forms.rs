//! The Vertex Maps list's forms (morph maps, SPEC-MORPHS v1.1):
//!
//! - New Map… in the list's tool row (MRF-10, CLR-01): Type (Weight,
//!   Relative Morph, Absolute Morph, RGB or RGBA Map) and Name; Init Value
//!   with Value for a weight map, or Color and Alpha for a colour map
//!   (CLR-02, CLR-03). It does nothing on a morph. Runs `vertMap.new`.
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
use operandi_core::statistics::MapKind;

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
    /// The name the form starts with: the type's own, or Color (CLR-03).
    fn start_name(self) -> &'static str {
        match self {
            NewMapType::Color(_) => operandi_core::color_maps::START_NAME,
            other => other.label(),
        }
    }
}

/// The forms' fields (view state, not saved).
pub(crate) struct VertexMapDrafts {
    pub kind: NewMapType,
    pub name: String,
    pub init: bool,
    pub value: f64,
    /// A colour map's Init Value, its colour (linear) and an RGBA map's
    /// alpha (CLR-03).
    pub color_init: bool,
    pub color: [f64; 3],
    pub alpha: f64,
    /// Apply Morph's Amount, in percent.
    pub amount: f64,
    /// Set Value's component (0 X, 1 Y, 2 Z) and value.
    pub axis: usize,
    pub set_value: f64,
    /// A weight map row's Edit Values forms.
    pub weight: crate::items::weight_map_forms::WeightMapDrafts,
    /// The colour map's Set Value component (0 R, 1 G, 2 B, 3 A).
    pub component: usize,
    /// Mirror's Destination map name (empty: the source itself).
    pub mirror_dest: String,
}
impl Default for VertexMapDrafts {
    fn default() -> Self {
        Self {
            kind: NewMapType::Weight,
            name: "Weight Map".into(),
            init: false,
            value: 0.,
            color_init: true,
            color: operandi_core::color_maps::start_color()
                .truncate()
                .to_array(),
            alpha: 1.,
            amount: 100.,
            axis: 0,
            set_value: 0.,
            weight: Default::default(),
            component: 0,
            mirror_dest: String::new(),
        }
    }
}

/// A form in a menu that a click inside doesn't close (#1378).
pub(crate) fn form_config() -> egui::containers::menu::MenuConfig {
    egui::containers::menu::MenuConfig::new()
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
}

/// A new colour map's Init Value rows (CLR-03): Color, and Alpha, which
/// only an RGBA map has.
fn color_init_rows(ui: &mut Ui, drafts: &mut VertexMapDrafts, kind: ColorKind) {
    use crate::unavailable::{Gate, unless};
    ui.checkbox(&mut drafts.color_init, "Init Value");
    let off = unless(
        drafts.color_init,
        "Turn on Init Value to give every point a color",
    );
    ui.gated_ui(off, |ui| {
        ui.horizontal(|ui| {
            crate::option_row::label(ui, "Color");
            let options = crate::colour_field::Options::scene();
            crate::colour_field::show(ui, &mut drafts.color, options);
        });
    });
    let no_alpha = unless(kind == ColorKind::Rgba, "An RGB map has no alpha");
    ui.gated_ui(no_alpha.or(off), |ui| {
        ui.horizontal(|ui| {
            crate::option_row::label(ui, "Alpha");
            ui.add(crate::numeric_tab::DragValue::new(&mut drafts.alpha).speed(0.01));
        });
    });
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
                            if drafts.name == drafts.kind.start_name() || drafts.name.is_empty() {
                                drafts.name = kind.start_name().into();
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
        if let NewMapType::Color(kind) = drafts.kind {
            color_init_rows(ui, &mut drafts, kind);
        }
        if drafts.kind == NewMapType::Weight {
            ui.checkbox(&mut drafts.init, "Init Value");
            use crate::unavailable::Gate;
            ui.gated_ui(
                crate::unavailable::unless(
                    drafts.init,
                    "Turn on Init Value to give every point a value",
                ),
                |ui| {
                    ui.horizontal(|ui| {
                        crate::option_row::label(ui, "Value");
                        ui.add(crate::numeric_tab::DragValue::new(&mut drafts.value).speed(0.01));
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
                    value: drafts
                        .color_init
                        .then(|| glam::DVec3::from_array(drafts.color).extend(drafts.alpha)),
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

    /// A morph or weight map row's Mirror… (MRF-34, WX-100): needs
    /// Symmetry on; the command says so when it's off.
    pub(crate) fn mirror_map_menu(&mut self, ui: &mut Ui, kind: MapKind, source: &str) {
        let weight = kind == MapKind::Weight;
        let (r, _) = egui::containers::menu::SubMenuButton::new("Mirror…")
            .config(form_config())
            .ui(ui, |ui| {
                self.menu_owned_input = true;
                let dest = &mut self.vertex_maps.drafts.mirror_dest;
                ui.horizontal(|ui| {
                    crate::option_row::label(ui, "Destination");
                    crate::controls::field_edit::add_singleline(ui, dest);
                });
                if ui.button("OK").clicked() {
                    let dest = dest.trim();
                    let dest = if dest.is_empty() { source } else { dest }.to_owned();
                    let source = source.to_owned();
                    let cmd = if weight {
                        Command::MirrorWeightMap { source, dest }
                    } else {
                        Command::MirrorMorph { source, dest }
                    };
                    if self.run_ok(cmd) {
                        ui.close();
                    }
                }
            });
        r.on_hover_text(format!(
            "operandi.{}.mirror · copy {source} across the symmetry plane (selected points are the sources; empty Destination writes into {source})",
            if weight { "weightMap" } else { "morph" }
        ));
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
