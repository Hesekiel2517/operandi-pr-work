//! Shading tab: the Texture Locator sub-tab of a texture layer (#140):
//! the locator item's transform and projection settings.
use super::*;
use operandi_core::scene::Transform;
use operandi_core::texture_locator::TextureLocator;

/// Hover text of settings stored with the scene that don't render yet
/// (stage 1).
const STORED: &str = "Stored with the scene; renders in a later stage";

/// A Texture Locator number field. True while a drag continues, so one
/// drag is one undo step.
fn locator_drag(
    ui: &mut Ui,
    v: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    speed: f64,
    suffix: &str,
) -> bool {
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
    r.dragged() && !r.drag_started()
}

/// One transform group's rows (Position, Rotation or Size): one row per
/// component (UIC-114) and the group's link button on the first
/// (UIC-56, #78). `scale` turns stored values into shown ones. True while
/// a drag continues.
#[allow(clippy::too_many_arguments)]
fn locator_vector(
    ui: &mut Ui,
    label: &str,
    v: &mut glam::DVec3,
    range: std::ops::RangeInclusive<f64>,
    scale: f64,
    suffix: &str,
    mode: &mut crate::link_mode::LinkMode,
    link_rects: &mut Vec<(String, egui::Rect)>,
) -> bool {
    let mut dragging = false;
    // UIC-114: one row per component (issue #6: three fields on one
    // row ran past the panel's edge).
    crate::option_row::vector(ui, label, &["X", "Y", "Z"], "", |ui, k| {
        let mut x = v[k] * scale;
        // #140: every row keeps the link button's space, so the X,
        // Y and Z fields share one width and one left edge (as the
        // item transform's rows do); only the first row draws the
        // button. The field is held to the rest: the row's fill
        // width would otherwise stretch it over the label.
        let (link, rest) = crate::link_mode::LinkMode::split(ui.available_rect_before_wrap());
        if k == 0 {
            link_rects.push((format!("locator-{}-link", label.to_lowercase()), link));
            if crate::link_mode::button(ui, link, *mode).clicked() {
                *mode = mode.next();
            }
        }
        ui.scope_builder(egui::UiBuilder::new().max_rect(rest), |ui| {
            ui.spacing_mut().interact_size.x = rest.width();
            dragging |= locator_drag(ui, &mut x, range.clone(), 0.01, suffix);
        });
        if (x / scale - v[k]).abs() > 1e-12 {
            let new = mode.apply(v.to_array(), k, x / scale);
            *v = glam::DVec3::from_array(new);
        }
    });
    dragging
}

impl Operandi {
    /// The Texture Locator sub-tab: the layer's locator item's transform and
    /// projection settings. Settings marked "stored" don't render yet
    /// (stage 1).
    pub(super) fn texture_locator_properties(&mut self, ui: &mut Ui, node: &Node) {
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
        let mut dragging = self.locator_transform_rows(ui, &mut tr);
        let auto_size = locator_auto_size_row(ui);
        ui.separator();
        dragging |= self.locator_projection_rows(ui, &mut s);
        ui.separator();
        dragging |= locator_falloff_rows(ui, &mut s);
        self.locator_item_rows(ui, &mut s);
        if s != settings || tr != transform {
            self.run(Command::ShaderTree(ShaderTreeEdit::SetLocator {
                locator,
                settings: Box::new(s),
                transform: tr,
                continuing: dragging,
            }));
        }
        if auto_size {
            self.run(Command::ShaderTree(ShaderTreeEdit::AutoSize {
                layer: node.id,
            }));
        }
    }

    /// Position, Rotation, Rotation Order and Size. True while a drag
    /// continues.
    fn locator_transform_rows(&mut self, ui: &mut Ui, tr: &mut Transform) -> bool {
        let link = |key: &str| {
            self.link_modes
                .get(&format!("locator-{key}"))
                .copied()
                .unwrap_or_default()
        };
        let (mut lp, mut lr, mut ls) = (link("position"), link("rotation"), link("size"));
        let mut link_rects = Vec::new();
        let mut dragging = locator_vector(
            ui,
            "Position",
            &mut tr.translation,
            -1e9..=1e9,
            1.,
            " m",
            &mut lp,
            &mut link_rects,
        );
        dragging |= locator_vector(
            ui,
            "Rotation",
            &mut tr.rotation,
            -1e6..=1e6,
            180. / std::f64::consts::PI,
            "°",
            &mut lr,
            &mut link_rects,
        );
        rotation_order_row(ui, "locator-rotation-order", tr);
        // Planar spec: Size stops at 0.001 m.
        dragging |= locator_vector(
            ui,
            "Size",
            &mut tr.scale,
            operandi_core::texture_locator::MIN_SIZE..=1e8,
            1.,
            " m",
            &mut ls,
            &mut link_rects,
        );
        for (key, mode) in [("position", lp), ("rotation", lr), ("size", ls)] {
            self.link_modes.insert(format!("locator-{key}"), mode);
        }
        // For tests and the help pointer, as other fields' rects.
        self.field_rects.extend(link_rects);
        dragging
    }

    /// Projection Type and Axis, the repeats, UV Map and Rotation and the
    /// World switches. True while a drag continues.
    fn locator_projection_rows(&self, ui: &mut Ui, s: &mut TextureLocator) -> bool {
        let mut dragging = false;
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
                dragging |= locator_drag(ui, &mut s.repeat[k], -1e6..=1e6, 0.01, "");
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
            dragging |= locator_drag(ui, &mut s.uv_rotation, -1e6..=1e6, 0.5, "°");
        });
        crate::option_row::check(ui, "World Coordinates", &mut s.world_coordinates);
        crate::option_row::check(ui, "World Transforms", &mut s.world_transforms)
            .on_hover_text(STORED);
        dragging
    }

    /// Particle Source, Texture Instancer and Projection Camera.
    fn locator_item_rows(&self, ui: &mut Ui, s: &mut TextureLocator) {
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
    }
}

/// The Auto Size button's row. True when it was clicked.
fn locator_auto_size_row(ui: &mut Ui) -> bool {
    let mut auto_size = false;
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
    auto_size
}

/// Front Culling, Triplanar Blending, the random offsets, falloff,
/// tangents and Real World Size. True while a drag continues.
fn locator_falloff_rows(ui: &mut Ui, s: &mut TextureLocator) -> bool {
    let mut dragging = false;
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
        dragging |= percent(ui, &mut s.triplanar_hardness, 0.);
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
        dragging |= locator_drag(ui, &mut s.random_strength, 0.0..=10.0, 0.01, "");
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
        |ui, k| dragging |= locator_drag(ui, &mut s.falloff[k], 0.0..=1e9, 0.01, ""),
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
    crate::option_row::check(ui, "Real World Size", &mut s.real_world_size).on_hover_text(STORED);
    crate::option_row::vector(ui, "Real World Size", &["X", "Y"], STORED, |ui, k| {
        dragging |= locator_drag(ui, &mut s.real_world_size_xy[k], 1e-6..=1e6, 0.01, " m");
    });
    dragging
}
