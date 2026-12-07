//! Drawing one 3D view: the scene, wireframes and overlays, the live tool's
//! handles and falloff, rollovers, and the view's own menu and messages.
use super::*;

impl Operandi {
    /// One view's toolbar, drawing and input. The view being drawn has its
    /// camera in `self.camera` (views.rs swaps the others in). A passive
    /// view (not the active one) draws but takes no input.
    pub(crate) fn view_ui(&mut self, ui: &mut Ui) {
        // Each view kind draws with its stock scheme (colors-2026-11-16
        // section 3): perspective and camera views, or Top/Front/Side.
        let _scheme = theme::viewport::use_scheme(if self.camera.view == View::Perspective {
            theme::viewport::ViewScheme::Perspective
        } else {
            theme::viewport::ViewScheme::Orthographic
        });
        self.sync_layer_locator();
        // Graphics memory (gpu_memory.rs) is read before the view builds
        // geometry, not only after the frame: a scene just opened then has
        // its heaviest items planned as stand-ins instead of every item
        // built first (big-scene-perf: ALab ran past 150 GB on its first
        // frame). The watch asks at most every quarter second.
        self.watch_gpu_memory();
        // A big scene fills in over frames (gpu_memory.rs `Fill`).
        let view_started = std::time::Instant::now();
        self.gpu_memory
            .fill
            .begin(self.mcp.capturing() || self.playblasting());
        let ctx = ui.ctx().clone();
        let ctx = &ctx;
        {
            // The message line sits under Tool Properties when that is
            // docked; then the view keeps its full height.
            let status_in_view =
                !self.layouts.message_line_here || self.status.starts_with("Help:");
            let status_height = if self.status.starts_with("Help:") {
                140.
            } else if status_in_view {
                24.
            } else {
                0.
            };
            let (r, response) = ui.allocate_exact_size(
                vec2(
                    ui.available_width(),
                    (ui.available_height() - status_height).max(1.),
                ),
                Sense::click_and_drag(),
            );
            self.viewport_rect = r;
            self.keep_world_scale(r);
            self.sync_camera_view(r);
            // A wheel move in Camera view is written once the view holds
            // still: come back then even if nothing else repaints.
            if let Some(wait) = self.camera_view_settle_in() {
                ui.ctx().request_repaint_after(wait);
            }
            // A texture's shader compiling in the background: look again
            // soon, so it shows when ready without a pointer move.
            if self.viewport_gpu.as_ref().is_some_and(|g| g.compiling()) {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(30));
            }
            let painter = ui.painter_at(r);
            self.paint_view_background(&painter, r);
            // HDRI stage 2: the environment's picture, drawn on the card
            // over the gradient above (gradient-only skies keep that path).
            let sky = (self.display.settings.drawing.background
                == view_display::Background::Environment)
                .then(|| self.sky_draw(ui.ctx()))
                .flatten();
            // HDRI stage 3: an environment picture lights the Advanced style.
            let env_light = self.env_light(ui.ctx());
            // Hydra H4: a view in the Storm shading mode shows Storm's
            // picture; Operandi's own fills and plain wire step aside, and
            // the grid, selection wire, points and handles draw over it,
            // depth-tested against Storm's surfaces (storm_view.rs).
            let storm = {
                let scale = ctx.pixels_per_point();
                let pixels = [
                    (r.width() * scale).round() as u32,
                    (r.height() * scale).round() as u32,
                ];
                self.storm_frame(ctx, self.drawing_view, r, pixels)
            };
            let (backdrops, placeholders) = self.backdrop_frame(r);
            self.draw_backdrop_placeholders(&painter, r, &placeholders);
            let plane = self.actual_plane();
            let plane_center = self.workplane_center();
            let (grids, grid_label) = self.view_grids(ctx, r, plane, plane_center);
            // Version-local immutable projected snapshot; GPU depth resolves occlusion.
            // A numeric tool's preview (Cone, Ellipsoid, the Shapes) stands
            // in for the scene; otherwise the Mesh Stack (MO-01): items with a
            // stack show its result, the mesh in Edit Base Mesh its Base
            // Mesh (MO-27). Frame All reads the same (`shown_display`).
            let preview_snapshot = self.editor.tool_preview_display();
            let mesh_stack_snapshot = preview_snapshot
                .is_none()
                // MU-71: muscles wobble live here, and only here.
                .then(|| self.muscle_live.display(&self.editor, ctx))
                .flatten();
            let display_scene = preview_snapshot
                .as_ref()
                .or(mesh_stack_snapshot.as_ref())
                .unwrap_or(&self.editor.scene);
            // G8 RP-3: Replicators' copies draw as wire boxes unless this
            // view's Replicators option shades them.
            // RP2-Q11: Instancers' viewport level of detail (proxy, box or
            // point past their distance from this view's eye).
            let lod_snapshot = operandi_core::duplication::instance_lod::viewport_lod(
                display_scene,
                self.camera.basis().0,
            );
            let (display_scene, lod_boxes) = match &lod_snapshot {
                Some((scene, boxes)) => (scene, Some(boxes)),
                None => (display_scene, None),
            };
            let boxed_snapshot = self.boxed_replicas(display_scene);
            let display_scene = boxed_snapshot.as_ref().unwrap_or(display_scene);
            // The picking surface is built only when something this frame
            // needs it (a drag on a large mesh changes it every frame, and
            // nothing picks during the drag).
            let surface_cell: std::cell::OnceCell<std::sync::Arc<picking::Surface>> =
                Default::default();
            let surface_cache = &self.surface_cache;
            let subdivision_cache = &self.subdivision_cache;
            let surface = || {
                surface_cell
                    .get_or_init(|| surface_cache.get(display_scene, subdivision_cache))
                    .clone()
            };
            // Items drawn from geometry kept on the graphics card
            // (gpu_scene.rs): all visible items, except while a Cone or
            // Ellipsoid preview replaces the scene and except an item a
            // primitive tool is drawing.
            let resident_on =
                (self.viewport_gpu.is_some() || self.force_resident) && preview_snapshot.is_none();
            // Only primitive tools draw their item specially (new polygons in
            // the handle color, flat previews); transform tools like Move use
            // the cached path, rebuilt when the mesh changes during a drag.
            let live_item = self.primitive_live_item(display_scene);
            // CP-D01: items whose Display Visible is No (or under No (Hide
            // Children)) leave the view; empty in the common case.
            let display_hidden = display_scene.display_hidden();
            let shown = |i: &operandi_core::Item| {
                i.visible && !display_hidden.contains(&i.id) && !self.show_meshes_hides(i)
            };
            // Which items draw with the active look, looked up once for the
            // frame: asking the selection per item cost the square of the
            // item count with thousands selected (panel_speed_tests.rs).
            let active_now = self.editor.scene.active_item_set();
            let resident: std::collections::BTreeSet<u64> = display_scene
                .items
                .iter()
                .filter(|i| resident_on && shown(i) && Some(i.id) != live_item)
                .map(|i| i.id)
                .collect();
            let items = view_projected::ProjectedItems {
                display_scene,
                r,
                surface_cell: &surface_cell,
                resident: &resident,
                display_hidden: &display_hidden,
                active_now: &active_now,
                live_item,
            };
            let faces = self.projected_faces(&items);
            let hover = self.view_hover(response.hover_pos(), &items);
            let drop_flags = self.material_drop_flags(display_scene);
            // Polygons pre-highlight in Polygon and Item modes, and in every
            // component mode with Closest rollovers.
            let polygon_rollovers =
                matches!(self.editor.scene.selection.mode, Mode::Polygon | Mode::Item)
                    || self.closest_rollovers();
            // Symmetry: the mirror half of the selection draws dimmer.
            let (mirror_vertices, mirror_faces) = self
                .editor
                .scene
                .symmetry_secondary(self.editor.active_symmetry());
            // The display styles' colours, read once per frame.
            let item_picked: std::collections::HashSet<u64> =
                self.editor.scene.selected_items().into_iter().collect();
            // Item mode pre-highlights the pointer's whole item, not the
            // polygon under it; a selected item keeps showing selected.
            let whole_rollover = hover
                .and_then(|(i, _, _)| self.whole_item_rollover(i))
                .filter(|i| !item_picked.contains(i));
            // UIC-316: with Item Highlight Outline a selected (or rolled
            // over) item shows only its silhouette (drawn by gpu.rs), no
            // tint; the Style choices keep the fill and selection wire.
            let item_style = self.selection_preferences.item_highlight.style();
            let item_outline = self.selection_preferences.item_highlight.outline();
            let polygon_rollovers =
                polygon_rollovers && self.editor.scene.selection.mode != Mode::Item;
            let strips = self.view_strip_marks(display_scene, response.hover_pos(), r);
            let (triangles, outlines) = self.projected_geometry(
                &items,
                &faces,
                &view_projected::Highlights {
                    hover,
                    drop_flags: &drop_flags,
                    polygon_rollovers,
                    mirror_faces: &mirror_faces,
                    item_style,
                    item_picked: &item_picked,
                    whole_rollover,
                    strips: &strips,
                },
            );
            let wide_wire = self.wireframe_view();
            let edges = outlines.tessellate(&self.camera, r, wide_wire);
            #[cfg(test)]
            if self.drawing_view == self.active_view && PROJECTED_VERTEX_COUNTS.get().is_some() {
                PROJECTED_VERTEX_COUNTS.set(Some([triangles.len(), edges.len()]));
            }
            // The cached items for this view, and the rollover overlay.
            // A component transform moving the whole mesh together draws the
            // mesh as it was before the drag through the drag's map, so
            // nothing is rebuilt per frame (`whole_mesh_drag`).
            // Locked or hidden geometry stays put while the rest moves, so
            // such a mesh can't be drawn through one matrix (LCK-20).
            let whole = resident_on
                .then(|| self.whole_mesh_drag(display_scene))
                .flatten()
                .filter(|(base, _)| base.elements.is_empty());
            crate::gpu_scene::set_show_locked(self.show_locked);
            // HT-5/HT-6: the geometry carries the tints some view shows
            // (it is shared by every view); each view's look picks its own.
            crate::gpu_scene::set_tints(self.view_tints());
            // Graphics memory stand-ins (gpu_memory.rs) always draw as
            // boxes, and the card lets go of their geometry. Bounding Box
            // Threshold: near the memory budget, more items draw as boxes
            // while the view is navigated.
            let over_cap = self.gpu_memory.pressed()
                && self.viewport_preferences.box_threshold
                    != crate::viewport_preferences::BoxThreshold::None
                && matches!(
                    self.navigation.as_ref().map(|g| &g.kind),
                    Some(input::GestureKind::Navigate(_))
                );
            let stand_ins = &self.gpu_memory.stand_ins;
            let boxed: std::collections::BTreeSet<u64> = display_scene
                .items
                .iter()
                .map(|i| i.id)
                .filter(|id| {
                    stand_ins.contains(id)
                        || (over_cap && self.draws_as_box(*id, true))
                        // G8 RP-3: copies of an Instancer this view doesn't
                        // shade draw as wire boxes. Their mesh is already
                        // the box's twelve lines (`boxed_replicas`), which
                        // the graphics card's shaded pass has no triangles
                        // for, so they go through the box strokes here.
                        || self.replica_boxed(*id)
                        || lod_boxes.is_some_and(|b| b.contains(id))
                })
                .collect();
            // Instancer copies drawn by instancing (instance_batches.rs):
            // shaded copies in a solid inactive look.
            let mode = self
                .editor
                .inferred_mode()
                .unwrap_or(self.editor.scene.selection.mode);
            // With no Instancer shaded (every copy a box) there is
            // nothing to gather, and 20,000 copies aren't walked for it.
            let instancing = resident_on
                && self.display.settings.drawing.replicators
                    != crate::view_display::ReplicatorDisplay::None
                && self.display.group(false).is_some()
                && !crate::gpu::Look::pair(&self.display, mode)[1].see_through();
            let instanced = if instancing {
                self.instance_batches.gather(display_scene, |i| {
                    resident.contains(&i.id) && !boxed.contains(&i.id)
                })
            } else {
                Default::default()
            };
            let held: std::collections::BTreeSet<u64> = resident
                .difference(stand_ins)
                .copied()
                .filter(|id| !instanced.members.contains(id))
                .chain(instanced.ids())
                .collect();
            // Boxed items' wire colour (inactive ones in Inactive Wireframe).
            let box_wire: std::collections::BTreeMap<u64, Color32> = boxed
                .iter()
                .map(|&id| (id, self.plain_wire_as(active_now.contains(&id))))
                .collect();
            // The wire of an item waiting to be built (its box;
            // gpu_memory.rs `Fill`).
            let waiting_wire = self.plain_wire_as(false);
            // MU-41: muscles draw as wire only, always in their own Draw
            // Options colour (CP-D07; a new muscle gets a red), brighter
            // while selected. Only a muscle with no colour of its own uses
            // the view's wire colours.
            let muscle_wire: std::collections::BTreeMap<u64, Color32> = display_scene
                .items
                .iter()
                .filter(|i| operandi_core::muscle::is_muscle(i))
                .map(|i| {
                    let color = muscle_wire_color(
                        crate::item_extras_ui::draw_options_color(i),
                        self.editor.scene.selection.has_item(i.id),
                        || self.plain_wire_as(active_now.contains(&i.id)),
                    );
                    (i.id, color)
                })
                .collect();
            let radii = self.point_radii();
            // Show Selections as drawn now (off while a brush hides it).
            let selections_drawn = self.shows_selections();
            let world = resident_on.then(|| {
                view_world::WorldFrame {
                    editor: &self.editor,
                    camera: &self.camera,
                    display: &self.display,
                    volumes: &mut self.volumes,
                    splat_clouds: &mut self.splat_clouds,
                    resident_cache: &mut self.resident_cache,
                    replica_boxes: &mut self.replica_boxes,
                    instanced: &instanced,
                    instance_refused: &mut self.instance_batches.refused,
                    gpu_memory: &mut self.gpu_memory,
                    viewport_gpu: &mut self.viewport_gpu,
                    subdivision_cache: &self.subdivision_cache,
                    viewport_preferences: &self.viewport_preferences,
                    selection_preferences: &self.selection_preferences,
                    navigation: &self.navigation,
                    preset_browser: &self.preset_browser,
                    mesh_items_preferences: &self.mesh_items_preferences,
                    anim_ui: &self.anim_ui,
                    show_locked: self.show_locked,
                    display_scene,
                    r,
                    ctx,
                    view_started,
                    env_light: &env_light,
                    whole: &whole,
                    resident: &resident,
                    held: &held,
                    boxed: &boxed,
                    box_wire: &box_wire,
                    waiting_wire,
                    muscle_wire: &muscle_wire,
                    hover,
                    polygon_rollovers,
                    mirror_vertices: &mirror_vertices,
                    mirror_faces: &mirror_faces,
                    item_style,
                    item_outline,
                    whole_rollover,
                    strips: &strips,
                    selections_drawn,
                    wide_wire,
                    radii,
                }
                .build()
            });
            let mut world = world;
            if self.storm_on(self.drawing_view)
                && let Some(w) = world.as_mut()
            {
                for look in &mut w.looks {
                    look.style = crate::view_display::Style::Wireframe;
                    look.overlay = crate::view_display::Overlay::None;
                }
                w.shadows = false;
            }
            let triangles = if self.storm_on(self.drawing_view) {
                Vec::new()
            } else {
                triangles
            };
            if let Some(gpu) = &mut self.viewport_gpu {
                if resident_on {
                    gpu.retain_resident(&held);
                }
                let reps: std::collections::BTreeSet<u64> = self
                    .editor
                    .scene
                    .items
                    .iter()
                    .filter(|i| i.replicator.is_some())
                    .map(|i| i.id)
                    .collect();
                self.replica_boxes.retain(&reps);
                gpu.retain_replica_boxes(&self.replica_boxes.ids());
                self.instance_batches.retain(&reps);
                gpu.retain_instance_lists(&self.instance_batches.ids());
                // A painted image's changed tiles (undo, redo, UV-view
                // strokes) go into the texture the views already have.
                #[cfg(feature = "painting")]
                for (key, rect, rgba) in self.resident_cache.take_painted_patches() {
                    gpu.patch_painted(key, rect, &rgba);
                }
                let scale = ctx.pixels_per_point();
                let drawable = [
                    (r.width() * scale).round() as u32,
                    (r.height() * scale).round() as u32,
                ];
                if self.drawing_view == self.active_view && self.last_drawable != drawable {
                    let record = serde_json::json!({"logical_viewport":[r.width(),r.height()],"framebuffer_viewport":drawable,"pixels_per_point":scale,"native_pixels_per_point":ctx.input(|i|i.viewport().native_pixels_per_point),"gpu":self.gpu,"msaa_samples":gpu.sample_count(),"typography":crate::typography::diagnostics(ctx)});
                    let _ = std::fs::write(
                        self.environment.paths().runtime_viewport(),
                        record.to_string(),
                    );
                    self.last_drawable = drawable;
                }
                let texture = gpu.draw(
                    self.drawing_view,
                    drawable,
                    &triangles,
                    &edges,
                    &grids,
                    &backdrops,
                    sky.as_ref(),
                    world.as_ref(),
                    storm.as_ref(),
                );
                // The card holds the geometry now: its lists go back
                // (gpu_scene.rs `release`), but for the meshes being edited.
                // The frame's own references first.
                drop(world);
                if resident_on && self.resident_cache.lists_held() {
                    let active: std::collections::HashSet<u64> = self
                        .editor
                        .scene
                        .shown_active_meshes()
                        .into_iter()
                        .collect();
                    self.resident_cache.release(
                        |id, generation| gpu.holds(id, generation),
                        &active,
                        crate::gpu_memory::list_budget(),
                    );
                }
                gpu.retain_backdrops(&self.backdrop_images.keys());
                gpu.retain_skies(&self.sky_cache.keys());
                painter.image(
                    texture,
                    r,
                    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                    Color32::WHITE,
                );
            }
            // TL-71: a playblast records the view without its overlays.
            let hud = !self.playblasting();
            if hud {
                self.draw_view_hud(ui, ctx, &painter, r);
            }
            self.draw_component_overlays(&view_components::ComponentOverlay {
                painter: &painter,
                r,
                display_scene,
                surface: &surface,
                resident: &resident,
                mirror_vertices: &mirror_vertices,
                hover_pos: response.hover_pos(),
                hud,
            });
            self.draw_pointer_feedback(ui, &painter, &response, r);
            self.draw_plane_widget(&painter, r, plane);
            self.draw_height_handle(&painter, r);
            self.draw_view_information(&painter, r, plane, &grid_label, display_scene);
            self.draw_tool_overlays(ui, &painter, &response, r);
            if self.status.starts_with("Help:") {
                egui::ScrollArea::vertical()
                    .id_salt("command-help-status")
                    .max_height(130.)
                    .show(ui, |ui| {
                        ui.add(Label::new(&self.status).wrap());
                    });
            } else if status_in_view {
                ui.add(Label::new(&self.status).truncate());
            }
            // The header's buttons float over the view's top edge, drawn
            // after (so over) the 3D view; presses on them stay theirs.
            let pane = ui.max_rect();
            self.view_dot(ui, self.drawing_view, r, pane);
            self.view_header(ui, r);
            if !self.view_passive {
                self.viewport_input(ui, &response, r);
            }
            self.selection_context_menu(ui, ctx);
            if !self.view_passive {
                self.modeling_menu(ui);
            }
        }
    }
    /// Transparency: Handles. Where a surface hides a handle (its middle,
    /// at the action centre's depth), it draws at this opacity. Not while
    /// a drag changes the scene: the picking surface is stale then and
    /// rebuilding it every frame costs too much on large meshes.
    /// The item a primitive tool draws itself (new polygons in the handle
    /// colour, flat previews) instead of from the graphics card: the
    /// tool's item, only while the view shows that item's own mesh. A
    /// Mesh Stack item shows its stack's result, whose polygons aren't the
    /// tool's, so it stays on the graphics card with no new-polygon
    /// colour. Drawn here instead, a 1.5M-polygon stack result was
    /// projected on the CPU every frame and coloured all new (Steve's
    /// ToroidalDwarrowdelf with the Cube tool, 2026-11-29).
    pub(crate) fn primitive_live_item(&self, display_scene: &operandi_core::Scene) -> Option<u64> {
        let id = self
            .editor
            .session
            .live
            .as_ref()
            .filter(|l| l.tool.is_primitive())
            .and_then(|l| l.base.active().map(|b| b.id))?;
        let shown = display_scene.item(id)?;
        let own = self.editor.scene.item(id)?;
        operandi_core::MeshSlot::same(&shown.mesh, &own.mesh).then_some(id)
    }
    pub(crate) fn handle_fade(&self, a: Pos2, b: Pos2, r: Rect) -> f32 {
        let xray = self.handle_preferences.xray_opacity();
        let Some(center) = self
            .editor
            .session
            .live
            .as_ref()
            .and_then(|l| l.action_frame)
            .map(|f| f.center)
            .filter(|_| xray < 1. && self.navigation.is_none())
        else {
            return 1.;
        };
        let (o, d) = self.camera.ray(a.lerp(b, 0.5), r);
        let at = o + d * (center - o).dot(d);
        let surface = self.pick_surface();
        if surface.visible(&self.camera, at, r) {
            1.
        } else {
            xray
        }
    }
    /// What the views' HT-5/HT-6 tints need baked into the geometry: the
    /// selected weight map when some 3D view shows weights, and whether
    /// some view shows UV distortion or the Checker.
    pub(crate) fn view_tints(&self) -> crate::gpu_scene::Tints {
        let drawings = || {
            std::iter::once(&self.display.settings.drawing)
                .chain(self.displays.values().map(|d| &d.settings.drawing))
        };
        crate::gpu_scene::Tints {
            weights: drawings()
                .any(|d| d.weights)
                .then(|| self.editor.selected_weight_map.clone())
                .flatten(),
            distortion: drawings().any(|d| d.distortion),
            checker: drawings().any(|d| d.checker),
        }
    }
}

impl Operandi {
    /// A material dragged from the preset browser highlights the material
    /// group it would land on (PB-110): that item's polygons, flagged.
    fn material_drop_flags(
        &self,
        display_scene: &operandi_core::Scene,
    ) -> Option<(u64, Vec<bool>)> {
        let h = self.preset_browser.drop_hover.as_ref()?;
        let item = display_scene.item(h.item)?;
        let mut flags = vec![false; item.mesh.faces.len()];
        for &f in &h.faces {
            if let Some(flag) = flags.get_mut(f) {
                *flag = true;
            }
        }
        Some((h.item, flags))
    }
}
