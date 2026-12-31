//! Command regions in the 3D views (CONTROLS.md, CTL-10..17): a click on
//! one in Items mode selects its item and runs its command, and the region
//! lights up in its color. The tab is `items/controls_tab.rs`.
use super::*;
use crate::items::meshblend_strip_pick::StripMarks;
use operandi_core::command_regions::{self, CommandRegion};
use std::collections::HashMap;

/// How strongly a region is tinted, and the polygon under the pointer in
/// Polygons mode, which gets paler (CTL-16, CTL-17; our own amounts).
const TINT: f32 = 0.35;
const PALE: f32 = 0.15;

fn tint(region: &CommandRegion, strength: f32) -> Color32 {
    let [r, g, b] = region.color;
    Color32::from(egui::Rgba::from_rgb(r, g, b)).gamma_multiply(strength)
}

impl Operandi {
    /// Whether regions react at all in this view just now.
    fn command_regions_on(&self) -> bool {
        !self.controls_tab.disabled
            && !self.editor.i2_active()
            && !self.strip_pick.picking
            && !self.editor.session.rig_clay
            && !self.playblasting()
            && !self.advanced_widgets_hidden()
            && !self.cycles_hides_overlays()
    }

    /// The meshes of `scene` that have command regions, looked up once per
    /// state of the item list.
    fn command_region_meshes(&self, scene: &Scene) -> Vec<u64> {
        let stamp = scene.items.stamp();
        let mut memo = self.region_meshes.borrow_mut();
        if let Some((of, meshes)) = &*memo
            && *of == stamp
        {
            return meshes.clone();
        }
        let meshes: Vec<u64> = (scene.items.iter())
            .filter(|item| !item.common.command_regions.is_empty())
            .map(|item| item.id)
            .collect();
        *memo = Some((stamp, meshes.clone()));
        meshes
    }

    /// The mesh, polygon and region under `pos`, whatever is nearest.
    fn command_region_under<'a>(
        &self,
        display: &'a Scene,
        pos: Pos2,
        rect: Rect,
    ) -> Option<(u64, u32, &'a CommandRegion)> {
        let surface = self.surface_cache.get(display, &self.subdivision_cache);
        let (mesh, face, _) = surface.pick(&self.camera, pos, rect)?;
        let shown = display.item(mesh)?;
        if self.show_meshes_hides(shown) || self.gpu_memory.unloaded(mesh) {
            return None;
        }
        Some((mesh, face, display.command_region_at(mesh, face)?))
    }

    /// CTL-10..14: an unmodified left press on a region in Items mode with
    /// no tool, or Move, on. True when nothing else should happen.
    pub(super) fn command_region_press(
        &mut self,
        pos: Pos2,
        rect: Rect,
        modifiers: Modifiers,
    ) -> bool {
        let live = self.editor.session.live.as_ref().map(|l| l.tool);
        if !modifiers.is_none()
            || self.editor.scene.selection.mode != Mode::Item
            || !matches!(live, None | Some(Tool::Move))
            || (live.is_none() && self.editor.session.has_active_task())
            || !self.command_regions_on()
            // A handle in front of the region is still the handle.
            || self.on_a_tool_handle(pos, rect)
        {
            return false;
        }
        let evaluated = self.editor.evaluated_display();
        let display = evaluated.as_ref().unwrap_or(&self.editor.scene);
        if self.command_region_meshes(display).is_empty() || self.glyph_at(pos, rect).is_some() {
            return false;
        }
        let Some((_, _, region)) = self.command_region_under(display, pos, rect) else {
            return false;
        };
        let region = region.clone();
        drop(evaluated);
        if live.is_some() {
            self.run(Command::Drop);
        }
        if let Some(item) = region.item
            && self.editor.scene.item(item).is_some()
        {
            self.execute(&format!("select.item item:{item} mode:set"));
        }
        if !region.command.is_empty() {
            // Checked again here: the scene may come from someone else.
            match command_regions::may_run(&region.command) {
                Ok(()) => self.execute(&region.command),
                Err(e) => self.status = e,
            }
        }
        self.controls_tab.tool
    }

    /// What lights up (CTL-16, CTL-17), and whether the pointer is on a
    /// region in Items mode, where the mesh itself then doesn't.
    pub(super) fn command_region_marks(
        &self,
        display: &Scene,
        pos: Option<Pos2>,
        rect: Rect,
    ) -> Option<(StripMarks, bool)> {
        let mode = self.editor.scene.selection.mode;
        if !matches!(mode, Mode::Item | Mode::Polygon) || !self.command_regions_on() {
            return None;
        }
        let meshes = self.command_region_meshes(display);
        if meshes.is_empty() {
            return None;
        }
        let pointed = !self.navigation.is_some()
            && self.drop_drag.is_none()
            && self.preset_browser.drag.is_none()
            && self.surface_cache.settled(display)
            && !self.surface_cache.hover_waits(&self.editor.scene);
        let under = pos
            .filter(|&pos| pointed && self.glyph_at(pos, rect).is_none())
            .and_then(|pos| self.command_region_under(display, pos, rect));
        if mode == Mode::Item {
            let live = self.editor.session.live.as_ref().map(|l| l.tool);
            let (mesh, _, region) = under.filter(|_| matches!(live, None | Some(Tool::Move)))?;
            let marks = self.region_tints(display, mesh, Some(&region.name), None);
            return Some((marks, true));
        }
        let mut marks = StripMarks::default();
        for mesh in meshes {
            let pale = under.filter(|u| u.0 == mesh).map(|u| u.1);
            marks
                .clay
                .extend(self.region_tints(display, mesh, None, pale).clay);
        }
        (!marks.is_empty()).then_some((marks, false))
    }

    /// The tint of each polygon of `mesh` in region `only`, or in any.
    fn region_tints(
        &self,
        display: &Scene,
        mesh: u64,
        only: Option<&str>,
        pale: Option<u32>,
    ) -> StripMarks {
        let mut out = StripMarks::default();
        let Some(item) = display.item(mesh) else {
            return out;
        };
        if !display.drawn_in_viewport(mesh, true)
            || self.show_meshes_hides(item)
            || self.gpu_memory.unloaded(mesh)
        {
            return out;
        }
        let count = item.mesh.faces.len();
        let mut faces: HashMap<usize, Color32> = HashMap::new();
        for (name, held) in command_regions::regions(&item.mesh.attributes) {
            if only.is_some_and(|only| only != name) {
                continue;
            }
            let mut all = item.common.command_regions.iter();
            let Some(region) = all.find(|r| r.name == name) else {
                continue;
            };
            for &face in held.iter().filter(|&&f| (f as usize) < count) {
                let strength = if pale == Some(face) { PALE } else { TINT };
                faces.insert(face as usize, tint(region, strength));
            }
        }
        if !faces.is_empty() {
            out.clay.insert(mesh, faces);
        }
        out
    }
}

#[cfg(test)]
#[path = "command_region_view_tests.rs"]
mod tests;
