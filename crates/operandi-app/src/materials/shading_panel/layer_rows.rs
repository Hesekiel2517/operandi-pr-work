//! Shading tab: a layer's property rows.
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
        self.layer_name_row(ui, &node, &mut edited);
        let mut continuing = self.layer_block_rows(ui, &node, &mut edited);
        continuing |= self.layer_kind_rows(ui, &node, &mut edited);
        let channels = self.layer_channel_rows(ui, &node, &mut edited);
        continuing |= channels.continuing;
        // UIC-55: a preset list was edited; written to disk here.
        if channels.preset_saved {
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
        self.gang_swatch_drags(&node, nodes, channels.gangs);
    }

    /// The Name row: typed into a draft, stored on Enter or focus loss.
    fn layer_name_row(&mut self, ui: &mut Ui, node: &Node, edited: &mut Node) {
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
    }

    /// The Layer block: Enable, Invert, Blend Mode and Opacity. True while
    /// a drag continues.
    fn layer_block_rows(&self, ui: &mut Ui, node: &Node, edited: &mut Node) -> bool {
        let mut continuing = false;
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
        if layer_rows && !matches!(node.kind, NodeKind::Folder | NodeKind::RenderOutput(_)) {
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
        continuing
    }

    /// The rows of the layer's kind that aren't plain channels: a Shader's
    /// sections, a Node Material's inputs, the kind's choices, a
    /// Gradient's keys, an output's settings, the texture source's own
    /// rows and an Image Map's picture. True while a drag continues.
    fn layer_kind_rows(&mut self, ui: &mut Ui, node: &Node, edited: &mut Node) -> bool {
        let mut continuing = false;
        // The settings rows' lights, worked out before the rows
        // borrow the panel (GitHub #41).
        let lights = self.layer_lights(node);
        if let NodeKind::Shader(sh) = &mut edited.kind {
            continuing |= self.shader_properties(ui, sh, &lights);
        }
        if matches!(edited.kind, NodeKind::NodeMaterial(_)) {
            continuing |= self.node_material_rows(ui, edited);
        }
        self.kind_properties(ui, edited);
        continuing |= self.gradient_rows(ui, node, edited);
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
        continuing |= self.texture_source_rows(ui, edited);
        self.shading_image_row(ui, node);
        continuing
    }

    /// Gradient (gradient family §1): input, strips, keys. True while a
    /// drag continues.
    fn gradient_rows(&mut self, ui: &mut Ui, node: &Node, edited: &mut Node) -> bool {
        let mut continuing = false;
        let NodeKind::Texture(t) = &mut edited.kind else {
            return false;
        };
        let operandi_core::shader_tree::TextureSource::Gradient(g) = &mut t.source else {
            return false;
        };
        let color = t.effect == TextureEffect::Rgba
            || operandi_core::shader_eval::Ch::of_effect(t.effect).is_some_and(|c| c.is_color());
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
            .on_hover_text("A larger editor with presets, Reverse and Distribute Evenly")
            .clicked()
        {
            self.shading.gradient_window = Some(node.id);
        }
        continuing
    }

    /// A texture source's own rows: Variation, Occlusion, Process and
    /// Vertex Map. True while a drag continues.
    fn texture_source_rows(&self, ui: &mut Ui, edited: &mut Node) -> bool {
        let mut continuing = false;
        let NodeKind::Texture(t) = &mut edited.kind else {
            return false;
        };
        let color = t.effect == TextureEffect::Rgba
            || operandi_core::shader_eval::Ch::of_effect(t.effect).is_some_and(|c| c.is_color());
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
                    let r = ui.add(crate::numeric_tab::DragValue::new(&mut o.rays).range(1..=1024));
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
        continuing
    }

    /// A5/CN-08: the same swatch drag on every other selected layer of
    /// this type: relative for Shift/Ctrl/Alt, absolute for a component.
    fn gang_swatch_drags(
        &mut self,
        node: &Node,
        nodes: &[Node],
        gangs: Vec<(&'static str, crate::colour_field::GangDrag)>,
    ) {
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
}
