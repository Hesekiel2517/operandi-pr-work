//! Shading tab: a layer's property rows and its texture locator's properties.
use super::*;

impl Operandi {
    /// The Properties rows of layer `node` (`nodes`: every selected layer).
    pub(super) fn shading_layer_rows(&mut self, ui: &mut Ui, node: &Node, nodes: &[Node]) {
        let node = node.clone();
        // A texture layer's Properties have two tabs, in the panel's
        // vertical strip (UIC-100, #140; `property_tabs`).
        if matches!(node.kind, NodeKind::Texture(_))
            && self.shading.layer_tab == LayerTab::TextureLocator
        {
            self.texture_locator_properties(ui, &node);
            return;
        }
        let mut edited = node.clone();
        let mut continuing = false;
        // Colour swatch drags to carry to the other selected layers (A5).
        let mut gangs: Vec<(&'static str, crate::colour_field::GangDrag)> = Vec::new();
        // UIC-55: a preset list was edited; written to disk below.
        let mut preset_saved = false;
        {
            {
                crate::option_row::field_row(ui, "Name", |ui| {
                    if self
                        .shading
                        .name_draft
                        .as_ref()
                        .is_none_or(|(id, _)| *id != node.id)
                    {
                        self.shading.name_draft = Some((node.id, node.name.clone()));
                    }
                    if let Some((_, draft)) = &mut self.shading.name_draft {
                        let response = ui.add(
                            TextEdit::singleline(draft)
                                .desired_width(ui.available_width())
                                .horizontal_align(Align::RIGHT)
                                .background_color(palette::list())
                                .text_color(palette::field_text()),
                        );
                        self.text_editors.insert(response.id);
                        crate::numeric_tab::register(ui, &response, Some(draft.as_str()));
                        if response.lost_focus() {
                            let name = draft.trim().to_owned();
                            if crate::numeric_tab::accepted(&response) && !name.is_empty() {
                                edited.name = name;
                            }
                            // Pick the stored name up again next frame.
                            self.shading.name_draft = None;
                        } else if !response.has_focus() {
                            *draft = node.name.clone();
                        }
                    }
                });
                // A Material's layer rows sit under Name on its first tab
                // (UIC-104: Name above every tab's sections).
                let layer_rows = !matches!(node.kind, NodeKind::Material(_))
                    || crate::material_layout::tab_for(&self.properties_tab)
                        == crate::material_layout::MATERIAL_REF_TAB;
                // GitHub #41: the layer block's channels key like any.
                let layer_light = |name: &str, non_default: bool| {
                    let key = operandi_core::animation::ChannelKey::layer(node.id, name);
                    if operandi_core::animation::keyable(&self.editor.scene, key.item, name)
                        && let Some(light) = self.row_light(&[key])
                    {
                        light.apply(non_default);
                    }
                };
                if layer_rows && !matches!(node.kind, NodeKind::Folder) {
                    layer_light("enable", !node.layer.enable);
                    crate::option_row::check(ui, "Enable", &mut edited.layer.enable);
                }
                if layer_rows && !matches!(node.kind, NodeKind::Folder | NodeKind::RenderOutput(_))
                {
                    layer_light("invert", node.layer.invert);
                    crate::option_row::check(ui, "Invert", &mut edited.layer.invert);
                    // NM-12: a Node Material blends Normal only for now.
                    let node_material = matches!(node.kind, NodeKind::NodeMaterial(_));
                    ui.gated_ui(
                        crate::unavailable::unless(
                            !node_material,
                            "Node Materials blend Normal only for now; their opacity mixes them",
                        ),
                        |ui| {
                            crate::option_row::field_row(ui, "Blend Mode", |ui| {
                                enum_combo(
                                    ui,
                                    "shader-blend-mode",
                                    BlendMode::ALL,
                                    &mut edited.layer.blend,
                                    |m| m.label(),
                                );
                            });
                        },
                    );
                    layer_light("opacity", node.layer.opacity != 1.);
                    crate::option_row::field_row(ui, "Opacity", |ui| {
                        continuing |= percent(ui, &mut edited.layer.opacity, 0.);
                    });
                }
                // The settings rows' lights, worked out before the rows
                // borrow the panel (GitHub #41).
                let lights = self.layer_lights(&node);
                if let NodeKind::Shader(sh) = &mut edited.kind {
                    continuing |= self.shader_properties(ui, sh, &lights);
                }
                if matches!(edited.kind, NodeKind::NodeMaterial(_)) {
                    continuing |= self.node_material_rows(ui, &mut edited);
                }
                self.kind_properties(ui, &mut edited);
                // Gradient (gradient family §1): input, strips, keys.
                if let NodeKind::Texture(t) = &mut edited.kind
                    && let operandi_core::shader_tree::TextureSource::Gradient(g) = &mut t.source
                {
                    let color = t.effect == TextureEffect::Rgba
                        || operandi_core::shader_eval::Ch::of_effect(t.effect)
                            .is_some_and(|c| c.is_color());
                    // NE-03/04: a wire may drive the Input.
                    let driver = self
                        .editor
                        .scene
                        .shader_tree
                        .setting_driver(edited.id, "texture.gradient_input")
                        .map(|(group, w)| (group, w.from.clone()));
                    continuing |= crate::gradient_ui::properties(ui, g, color, driver.is_some());
                    if let Some((group, from)) = driver
                        && ui
                            .small_button(format!("driven by nodes ({from})"))
                            .on_hover_text("Open the node view on the driving node")
                            .clicked()
                    {
                        self.open_group_nodes(group);
                        self.graph_window.board.as_rendered = false;
                        self.graph_window.board.selected = Some(from);
                    }
                    // UIC-03: it opens a window.
                    if ui
                        .button("Edit Gradient…")
                        .on_hover_text(
                            "A larger editor with presets, Reverse and Distribute Evenly",
                        )
                        .clicked()
                    {
                        self.shading.gradient_window = Some(node.id);
                    }
                }
                // Render outputs v1 §2: the output's own settings.
                if let NodeKind::RenderOutput(_) = &edited.kind {
                    self.output_properties(ui, node.id);
                }
                // Group extras §1: the Scale block's button and the
                // per-layer opt-out.
                if let NodeKind::Group(g) = &edited.kind
                    && g.scale.scale != 1.
                    && ui
                        .button("Apply Scale")
                        .on_hover_text(
                            "Bake the Scale into the materials and texture sizes inside, \
                             then set it back to 100%",
                        )
                        .clicked()
                {
                    self.run(Command::ShaderTree(ShaderTreeEdit::ApplyScale {
                        group: node.id,
                    }));
                }
                if let NodeKind::Texture(t) = &mut edited.kind {
                    crate::option_row::check(ui, "Ignore Scale Group", &mut t.ignore_scale_group);
                }
                if let NodeKind::Texture(t) = &mut edited.kind {
                    let color = t.effect == TextureEffect::Rgba
                        || operandi_core::shader_eval::Ch::of_effect(t.effect)
                            .is_some_and(|c| c.is_color());
                    match &mut t.source {
                        operandi_core::shader_tree::TextureSource::Variation(v) => {
                            continuing |= crate::gradient_ui::variation(ui, v, color);
                        }
                        operandi_core::shader_tree::TextureSource::Occlusion(o) => {
                            use operandi_core::process_occlusion::OcclusionType;
                            crate::option_row::field_row(ui, "Type", |ui| {
                                enum_combo(
                                    ui,
                                    "occlusion-type",
                                    &OcclusionType::ALL,
                                    &mut o.kind,
                                    |k| k.label(),
                                );
                            });
                            crate::option_row::field_row(ui, "Occlusion Rays", |ui| {
                                let r = ui.add(
                                    crate::numeric_tab::DragValue::new(&mut o.rays).range(1..=1024),
                                );
                                continuing |= r.dragged() && !r.drag_started();
                            });
                        }
                        operandi_core::shader_tree::TextureSource::Process(_) => {
                            ui.weak("Adjusts the texture layer directly below, in this effect");
                        }
                        operandi_core::shader_tree::TextureSource::VertexMap { map, .. } => {
                            let maps = self.editor.scene.vertex_maps();
                            let name = |m: &operandi_core::vertex_map_texture::VertexMapRef| {
                                use operandi_core::vertex_map_texture::VertexMapKind;
                                match m.kind {
                                    VertexMapKind::Weight => format!("{} (Weight)", m.name),
                                    VertexMapKind::Color => format!("{} (Color)", m.name),
                                }
                            };
                            crate::option_row::field_row(ui, "Vertex Map", |ui| {
                                ComboBox::from_id_salt("vertex-map")
                                    .selected_text(map.as_ref().map_or("(none)".into(), name))
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(map, None, "(none)");
                                        for m in &maps {
                                            ui.selectable_value(map, Some(m.clone()), name(m));
                                        }
                                    });
                            });
                            if map.as_ref().is_some_and(|m| {
                                m.kind == operandi_core::vertex_map_texture::VertexMapKind::Color
                            }) {
                                ui.weak("A colour map is used as it is: the zones are ignored");
                            }
                        }
                        _ => {}
                    }
                }
                self.shading_image_row(ui, &node);
                // A Shader's channels are drawn by section above.
                let sectioned = matches!(edited.kind, NodeKind::Shader(_));
                // CH-Q1: each channel's status light and Reset to Default.
                let base =
                    self.editor.scene.shader_tree.material_for_tag("Default") == Some(node.id);
                let defaults = node
                    .kind
                    .defaults(base)
                    .map(|kind| {
                        let mut fresh = node.clone();
                        fresh.kind = kind;
                        channel_defaults(fresh.channels())
                    })
                    .unwrap_or_default();
                let mut resets = Vec::new();
                // UIC-55: a value picked from a row's presets.
                let mut preset_pick: Option<(&'static str, f64)> = None;
                // UIC-92/93: Material rows grey out in place while the row
                // above them turns them off; a row a texture layer drives
                // (or whose controlling row one drives) stays live.
                let material = match &edited.kind {
                    NodeKind::Material(m) => Some((**m).clone()),
                    _ => None,
                };
                let driven =
                    operandi_core::openpbr::driven_rows(&self.editor.scene.shader_tree, node.id);
                // Material rows sit in tabs and sections (material_layout).
                let material_tab = material
                    .as_ref()
                    .map(|_| crate::material_layout::tab_for(&self.properties_tab));
                let mut shading_model = material.as_ref().map(|m| m.shading_model);
                let mut reflection_type = material.as_ref().map(|m| m.more.reflection_type);
                let value_presets = &mut self.value_presets;
                // NE-04: channels a free node's wire drives, and the
                // marker the user clicked (opens the node view on it).
                let tree_now = self.editor.scene.shader_tree.clone();
                let mut open_driver: Option<(NodeId, String)> = None;
                let mut channel_row = |ui: &mut Ui, name: &'static str, channel: Channel<'_>| {
                    let default = channel_light(&defaults, name, &channel);
                    // A material channel, or a texture layer's colour or
                    // value setting (NE-03/04).
                    let key = match &node.kind {
                        NodeKind::Material(_) => operandi_core::node_view::CHANNELS
                            .iter()
                            .find(|(_, _, label)| *label == name)
                            .map(|(_, k, _)| *k),
                        NodeKind::Texture(t) => operandi_core::node_view_settings::settings(t)
                            .into_iter()
                            .find(|(_, label, _, _)| *label == name)
                            .map(|(k, _, _, _)| k),
                        _ => None,
                    };
                    let wire = key.and_then(|k| {
                        tree_now
                            .setting_driver(node.id, k)
                            .map(|(g, w)| (g, w.from.clone()))
                    });
                    if wire.is_some() {
                        crate::form::rows::set_status(crate::form::status::ChannelStatus::Driven);
                    } else if let Some((_, light)) = lights.iter().find(|(n, _)| *n == name) {
                        light.apply(
                            default
                                .as_ref()
                                .is_some_and(|d| channel_value(&channel) != *d),
                        );
                    }
                    let why = if wire.is_some() {
                        Some("Driven by nodes: remove the wire in the node view to edit it")
                    } else {
                        material.as_ref().and_then(|m| {
                            operandi_core::openpbr::inert_reason_driven(m, name, &|row| {
                                driven.contains(&row)
                            })
                        })
                    };
                    ui.gated_ui(why, |ui| {
                        if let Channel::Bool(b) = channel {
                            crate::option_row::check(ui, name, b);
                        } else {
                            crate::option_row::field_row(ui, name, |ui| {
                                // UIC-55: the presets arrow at the field's
                                // far right (the row lays out right to left).
                                if let Some(key) = crate::value_presets::material_key(name)
                                    && let Some(v) = channel_number(&channel)
                                {
                                    // MAT-ED-Q01: Dispersion presets are
                                    // physical B−G figures, shown and
                                    // saved as the material's figure.
                                    let physical = key == crate::value_presets::DISPERSION;
                                    let v = match (&material, physical) {
                                        (Some(m), true) => {
                                            operandi_core::dispersion::figure_of_material(m)
                                        }
                                        _ => v,
                                    };
                                    let format: Box<dyn Fn(f64) -> String> = if physical {
                                        Box::new(trim_number)
                                    } else {
                                        Box::new(preset_format(&channel))
                                    };
                                    let out = crate::value_presets::arrow(
                                        ui,
                                        key,
                                        value_presets,
                                        v,
                                        &format,
                                    );
                                    if let Some(pick) = out.picked {
                                        preset_pick = Some((name, pick));
                                    }
                                    preset_saved |= out.changed;
                                    let rest = ui.available_width();
                                    ui.spacing_mut().interact_size.x = rest;
                                }
                                continuing |= channel_widget_named(ui, name, channel);
                            });
                            if let Some(drag) = crate::colour_field::take_gang() {
                                gangs.push((name, drag));
                            }
                        }
                    });
                    if let Some(driver) = wire
                        && ui
                            .small_button(format!("driven by nodes ({})", driver.1))
                            .on_hover_text("Open the node view on the driving node")
                            .clicked()
                    {
                        open_driver = Some(driver);
                    }
                    if crate::form::rows::take_reset()
                        && let Some(d) = default
                    {
                        resets.push((name, d));
                    }
                };
                let mut channels: Vec<Option<(&'static str, Channel<'_>)>> = edited
                    .channels()
                    .into_iter()
                    .filter(|_| !sectioned)
                    .map(Some)
                    .collect();
                if let Some(tab) = material_tab {
                    use crate::material_layout::{REFLECTION_TYPE, SHADING_MODEL, sections};
                    if sections(tab).is_empty() {
                        crate::form::rows::note(ui, "None yet");
                    }
                    for section in sections(tab) {
                        crate::form::rows::section(ui, section.name, false, |ui| {
                            for &row in section.rows {
                                match row {
                                    SHADING_MODEL => {
                                        if let Some(model) = &mut shading_model {
                                            crate::option_row::field_row(ui, row, |ui| {
                                                enum_combo(
                                                    ui,
                                                    "material-shading-model",
                                                    operandi_core::shader_tree::ShadingModel::ALL,
                                                    model,
                                                    |s| s.label(),
                                                );
                                            });
                                        }
                                    }
                                    REFLECTION_TYPE => {
                                        if let Some(kind) = &mut reflection_type {
                                            crate::option_row::field_row(ui, row, |ui| {
                                                enum_combo(
                                                    ui,
                                                    "material-reflection-type",
                                                    operandi_core::shader_tree::ReflectionType::ALL,
                                                    kind,
                                                    |r| r.label(),
                                                );
                                            });
                                        }
                                    }
                                    _ => {
                                        let found = channels
                                            .iter_mut()
                                            .find(|c| c.as_ref().is_some_and(|(n, _)| *n == row))
                                            .and_then(Option::take);
                                        if let Some((name, channel)) = found {
                                            channel_row(ui, name, channel);
                                        }
                                    }
                                }
                            }
                        });
                    }
                } else {
                    for (name, channel) in channels.into_iter().flatten() {
                        channel_row(ui, name, channel);
                    }
                }
                if let NodeKind::Material(m) = &mut edited.kind {
                    if let Some(model) = shading_model {
                        m.shading_model = model;
                    }
                    if let Some(kind) = reflection_type {
                        m.more.reflection_type = kind;
                    }
                }
                // MAT-ED-Q01 (Jason, 2026-11-12): a Dispersion preset is a
                // physical figure: Dispersion goes to 100 % and Abbe Number
                // follows from the current Refractive Index.
                if let Some((group, driver)) = open_driver {
                    self.open_group_nodes(group);
                    self.graph_window.board.as_rendered = false;
                    self.graph_window.board.selected = Some(driver);
                }
                if let Some(("Dispersion", figure)) = preset_pick
                    && let NodeKind::Material(m) = &mut edited.kind
                {
                    preset_pick = None;
                    if let Err(e) = operandi_core::dispersion::apply_figure(m, figure) {
                        self.status = e.to_string();
                    }
                }
                for (name, channel) in edited.channels() {
                    if let Some((_, d)) = resets.iter().find(|(n, _)| *n == name) {
                        set_channel(channel, d);
                    } else if let Some((_, v)) = preset_pick.filter(|(n, _)| *n == name) {
                        set_channel(channel, &ChannelValue::Number(v));
                    }
                }
            }
        }
        if preset_saved {
            self.save_value_presets();
        }
        if matches!(node.kind, NodeKind::Material(_))
            && crate::material_layout::tab_for(&self.properties_tab)
                == crate::material_layout::MATERIAL_REF_TAB
        {
            ui.weak(
                "Renders use these channels; the viewport still shows the Set Material \
                 values (color, Diffuse, Specular, Smoothing).",
            );
        }
        if edited != node {
            self.replace_layer(edited, continuing);
        }
        // A5/CN-08: the same swatch drag on every other selected layer of
        // this type: relative for Shift/Ctrl/Alt, absolute for a component.
        for (name, drag) in gangs {
            for other in nodes.iter().filter(|n| n.id != node.id) {
                if std::mem::discriminant(&other.kind) != std::mem::discriminant(&node.kind) {
                    continue;
                }
                let mut changed = other.clone();
                for (n, channel) in changed.channels() {
                    if n == name
                        && let Channel::Color(c) = channel
                    {
                        *c = drag.apply(*c);
                    }
                }
                if changed != *other {
                    self.replace_layer(changed, false);
                }
            }
        }
    }

    /// The Texture Locator sub-tab: the layer's locator item's transform and
    /// projection settings. Settings marked "stored" don't render yet
    /// (stage 1).
    fn texture_locator_properties(&mut self, ui: &mut Ui, node: &Node) {
        let NodeKind::Texture(t) = &node.kind else {
            return;
        };
        let Some(item) = t.locator.and_then(|id| {
            self.editor
                .scene
                .items
                .iter()
                .find(|i| i.id == id && i.texture_locator().is_some())
        }) else {
            ui.weak("This layer has no Texture Locator; pick one on the Layer tab");
            return;
        };
        let locator = item.id;
        let settings = item.texture_locator().expect("checked").clone();
        let transform = item.transform.clone();
        ui.weak(item.name.clone());
        let mut s = settings.clone();
        let mut tr = transform.clone();
        // Set while a drag continues, so one drag is one undo step.
        let dragging = std::cell::Cell::new(false);
        let mut auto_size = false;
        const STORED: &str = "Stored with the scene; renders in a later stage";
        let drag = |ui: &mut Ui,
                    v: &mut f64,
                    range: std::ops::RangeInclusive<f64>,
                    speed: f64,
                    suffix: &str| {
            let field = crate::numeric_tab::DragValue::new(v)
                .range(range)
                .speed(speed)
                .max_decimals(4);
            // Metres read units ("25 mm") and show the Distance Units.
            let field = if suffix == " m" {
                field.distance()
            } else {
                field.suffix(suffix.to_owned())
            };
            let r = ui.add(field);
            if r.dragged() && !r.drag_started() {
                dragging.set(true);
            }
        };
        // UIC-56 (#78): each group has a link button on its first row, as
        // the item transform's; `mode` is the group's, a click cycles it.
        let link_rects: std::cell::RefCell<Vec<(String, egui::Rect)>> = Default::default();
        let vector = |ui: &mut Ui,
                      label: &str,
                      v: &mut glam::DVec3,
                      range: std::ops::RangeInclusive<f64>,
                      scale: f64,
                      suffix: &str,
                      mode: &mut crate::link_mode::LinkMode| {
            // UIC-114: one row per component (issue #6: three fields on one
            // row ran past the panel's edge).
            crate::option_row::vector(ui, label, &["X", "Y", "Z"], "", |ui, k| {
                let mut x = v[k] * scale;
                // #140: every row keeps the link button's space, so the X,
                // Y and Z fields share one width and one left edge (as the
                // item transform's rows do); only the first row draws the
                // button. The field is held to the rest: the row's fill
                // width would otherwise stretch it over the label.
                let (link, rest) =
                    crate::link_mode::LinkMode::split(ui.available_rect_before_wrap());
                if k == 0 {
                    link_rects
                        .borrow_mut()
                        .push((format!("locator-{}-link", label.to_lowercase()), link));
                    if crate::link_mode::button(ui, link, *mode).clicked() {
                        *mode = mode.next();
                    }
                }
                ui.scope_builder(egui::UiBuilder::new().max_rect(rest), |ui| {
                    ui.spacing_mut().interact_size.x = rest.width();
                    drag(ui, &mut x, range.clone(), 0.01, suffix);
                });
                if (x / scale - v[k]).abs() > 1e-12 {
                    let new = mode.apply(v.to_array(), k, x / scale);
                    *v = glam::DVec3::from_array(new);
                }
            });
        };
        let link = |key: &str| {
            self.link_modes
                .get(&format!("locator-{key}"))
                .copied()
                .unwrap_or_default()
        };
        let (mut lp, mut lr, mut ls) = (link("position"), link("rotation"), link("size"));
        vector(
            ui,
            "Position",
            &mut tr.translation,
            -1e9..=1e9,
            1.,
            " m",
            &mut lp,
        );
        vector(
            ui,
            "Rotation",
            &mut tr.rotation,
            -1e6..=1e6,
            180. / std::f64::consts::PI,
            "°",
            &mut lr,
        );
        rotation_order_row(ui, "locator-rotation-order", &mut tr);
        // Planar spec: Size stops at 0.001 m.
        vector(
            ui,
            "Size",
            &mut tr.scale,
            operandi_core::texture_locator::MIN_SIZE..=1e8,
            1.,
            " m",
            &mut ls,
        );
        for (key, mode) in [("position", lp), ("rotation", lr), ("size", ls)] {
            self.link_modes.insert(format!("locator-{key}"), mode);
        }
        // For tests and the help pointer, as other fields' rects.
        self.field_rects.extend(link_rects.into_inner());
        crate::option_row::row(ui, "", |ui| {
            if ui
                .button("Auto Size")
                .on_hover_text(
                    "Centre the locator on the surfaces this layer applies to and size it to them",
                )
                .clicked()
            {
                auto_size = true;
            }
        });
        ui.separator();
        crate::option_row::field_row(ui, "Projection Type", |ui| {
            enum_combo(
                ui,
                "locator-projection",
                Projection::ALL,
                &mut s.projection,
                |p| p.label(),
            );
        });
        if s.projection == Projection::Front
            && self
                .editor
                .scene
                .front_matrix(s.projection_camera)
                .is_none()
        {
            ui.weak("No camera to project from: renders as UV Map");
        }
        ui.gated_ui(
            crate::unavailable::unless(uses_axis(s.projection), "This Projection Type has no axis"),
            |ui| {
                crate::option_row::field_row(ui, "Projection Axis", |ui| {
                    ComboBox::from_id_salt("locator-axis")
                        .selected_text(["X", "Y", "Z"][usize::from(s.axis.min(2))])
                        .show_ui(ui, |ui| {
                            for (k, name) in ["X", "Y", "Z"].into_iter().enumerate() {
                                ui.selectable_value(&mut s.axis, k as u8, name);
                            }
                        });
                });
            },
        );
        for (k, label) in ["Horizontal Repeat", "Vertical Repeat"]
            .into_iter()
            .enumerate()
        {
            crate::option_row::field_row(ui, label, |ui| {
                enum_combo(
                    ui,
                    &format!("locator-tiling-{k}"),
                    Tiling::ALL,
                    &mut s.tiling[k],
                    |t| t.label(),
                );
            });
        }
        for (k, label) in ["Repeat U", "Repeat V"].into_iter().enumerate() {
            crate::option_row::field_row(ui, label, |ui| {
                drag(ui, &mut s.repeat[k], -1e6..=1e6, 0.01, "");
            });
        }
        let uv_maps: BTreeSet<String> = self
            .editor
            .scene
            .items
            .iter()
            .flat_map(|i| i.mesh.uv_maps.keys().cloned())
            .collect();
        crate::option_row::field_row(ui, "UV Map", |ui| {
            ComboBox::from_id_salt("locator-uv-map")
                .selected_text(s.uv_map.clone().unwrap_or_else(|| "(none)".into()))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut s.uv_map, None, "(none)");
                    for name in &uv_maps {
                        ui.selectable_value(&mut s.uv_map, Some(name.clone()), name);
                    }
                });
        });
        crate::option_row::field_row(ui, "UV Rotation", |ui| {
            drag(ui, &mut s.uv_rotation, -1e6..=1e6, 0.5, "°");
        });
        crate::option_row::check(ui, "World Coordinates", &mut s.world_coordinates);
        crate::option_row::check(ui, "World Transforms", &mut s.world_transforms)
            .on_hover_text(STORED);
        ui.separator();
        crate::option_row::field_row(ui, "Front Culling", |ui| {
            enum_combo(
                ui,
                "locator-culling",
                FrontCulling::ALL,
                &mut s.front_culling,
                |c| c.label(),
            );
        })
        .response
        .on_hover_text("Renders with Planar projection");
        crate::option_row::field_row(ui, "Triplanar Blending Hardness", |ui| {
            if percent(ui, &mut s.triplanar_hardness, 0.) {
                dragging.set(true);
            }
        })
        .response
        .on_hover_text("0 % blends softly; 100 % switches hard, like Cubic");
        crate::option_row::field_row(ui, "Random Offsets", |ui| {
            enum_combo(
                ui,
                "locator-random",
                RandomOffsets::ALL,
                &mut s.random_offsets,
                |r| r.label(),
            );
        })
        .response
        .on_hover_text(STORED);
        crate::option_row::field_row(ui, "Texture Offset Strength", |ui| {
            drag(ui, &mut s.random_strength, 0.0..=10.0, 0.01, "");
        })
        .response
        .on_hover_text(STORED);
        crate::option_row::field_row(ui, "Falloff Type", |ui| {
            enum_combo(
                ui,
                "locator-falloff",
                FalloffType::ALL,
                &mut s.falloff_type,
                |f| f.label(),
            );
        })
        .response
        .on_hover_text("Fades the layer with distance from the locator centre");
        crate::option_row::vector(
            ui,
            "Falloff",
            &["X", "Y", "Z"],
            "0 is off; the layer is gone at Size / Falloff from the centre",
            |ui, k| drag(ui, &mut s.falloff[k], 0.0..=1e9, 0.01, ""),
        );
        crate::option_row::field_row(ui, "Tangent Type", |ui| {
            enum_combo(
                ui,
                "locator-tangent",
                TangentType::ALL,
                &mut s.tangent,
                |t| t.label(),
            );
        })
        .response
        .on_hover_text(STORED);
        crate::option_row::check(ui, "Real World Size", &mut s.real_world_size)
            .on_hover_text(STORED);
        crate::option_row::vector(ui, "Real World Size", &["X", "Y"], STORED, |ui, k| {
            drag(ui, &mut s.real_world_size_xy[k], 1e-6..=1e6, 0.01, " m");
        });
        let items: Vec<(u64, String)> = self
            .editor
            .scene
            .items
            .iter()
            .filter(|i| i.is_mesh())
            .map(|i| (i.id, i.name.clone()))
            .collect();
        crate::option_row::field_row(ui, "Particle Source", |ui| {
            let shown = s.particle_source.map_or("(none)".to_owned(), |id| {
                items
                    .iter()
                    .find(|(i, _)| *i == id)
                    .map_or("(missing)".to_owned(), |(_, n)| n.clone())
            });
            ComboBox::from_id_salt("locator-particles")
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut s.particle_source, None, "(none)");
                    for (id, name) in &items {
                        ui.selectable_value(&mut s.particle_source, Some(*id), name);
                    }
                });
        })
        .response
        .on_hover_text(STORED);
        // Stored only: the Texture Replicator.
        crate::option_row::field_row(ui, "Texture Instancer", |ui| {
            item_combo(ui, "locator-replicator", &mut s.replicator, &items);
        })
        .response
        .on_hover_text(STORED);
        // Front's Projection Camera (TL-Q30); greyed for other types
        // (UIC-92).
        let cameras: Vec<(u64, String)> = self
            .editor
            .scene
            .items
            .iter()
            .filter(|i| i.camera.is_some())
            .map(|i| (i.id, i.name.clone()))
            .collect();
        ui.gated_ui(
            crate::unavailable::unless(
                s.projection == Projection::Front,
                "Only Front projects from a camera",
            ),
            |ui| {
                crate::option_row::field_row(ui, "Projection Camera", |ui| {
                    item_combo(ui, "locator-camera", &mut s.projection_camera, &cameras);
                })
                .response
                .on_hover_text("The camera Front projects from; (none) uses the render camera");
            },
        );
        if s != settings || tr != transform {
            self.run(Command::ShaderTree(ShaderTreeEdit::SetLocator {
                locator,
                settings: Box::new(s),
                transform: tr,
                continuing: dragging.get(),
            }));
        }
        if auto_size {
            self.run(Command::ShaderTree(ShaderTreeEdit::AutoSize {
                layer: node.id,
            }));
        }
    }
}
