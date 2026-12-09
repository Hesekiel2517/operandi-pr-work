//! Session-only mesh residency for the modeling viewport.
use super::*;

impl MemoryWatch {
    pub(crate) fn unloaded(&self, id: u64) -> bool {
        self.manual_unloads.contains(&id) || self.stand_ins.contains(&id)
    }

    pub(crate) fn unload_eye_tip(&self, id: u64, open: bool) -> Option<&'static str> {
        if !open {
            return None;
        }
        if self.manual_unloads.contains(&id) {
            Some(
                "Not drawn in viewport to save graphics memory; still renders. Middle-click to load again",
            )
        } else if self.stand_ins.contains(&id) {
            Some("Not drawn in viewport to save graphics memory; still renders")
        } else {
            None
        }
    }

    pub(crate) fn clear_automatic_unloads(&mut self) {
        self.stand_ins.clear();
        self.restoring.clear();
        self.prices.clear();
        self.rebound_prices.clear();
        self.back.clear();
        self.before_render.clear();
        self.edited_during_render.clear();
        self.visibility.clear();
        self.asked = None;
    }
}

impl Operandi {
    pub(crate) fn gpu_unload_command(&mut self, rest: &str) {
        if let Err(error) = self.set_gpu_unload_from_line(rest) {
            self.status = error.clone();
            self.last_failure = Some(error);
        }
    }

    fn set_gpu_unload_from_line(&mut self, rest: &str) -> operandi_core::Result<()> {
        use operandi_core::{command_args, command_line};

        let words = command_line::tokens(rest)?;
        let args = command_args::bind("operandi.item.gpuUnload", &words, &["item", "state"])?;
        let id = args[0]
            .and_then(|id| id.parse::<u64>().ok())
            .ok_or("GPU unload needs a mesh item ID")?;
        let unload = command_args::boolean("state", args[1].ok_or("GPU unload needs a state")?)?;
        let item = self.editor.scene.item(id).ok_or("Mesh item not found")?;
        if !item.is_mesh() {
            return Err("GPU unload only applies to mesh items".into());
        }
        if unload && self.scene_busy() && self.editor.scene.shown_active_meshes().contains(&id) {
            return Err("Finish editing this mesh before unloading it from the viewport".into());
        }

        let watch = &mut self.gpu_memory;
        watch.stand_ins.remove(&id);
        watch.restoring.remove(&id);
        if unload {
            watch.manual_unloads.insert(id);
            watch.back.remove(&id);
            self.resident_cache.forget(id);
            if let Some(gpu) = self.viewport_gpu.as_mut() {
                gpu.release_mesh_buffers(id);
            }
        } else {
            watch.manual_unloads.remove(&id);
        }
        self.status = if unload {
            "Mesh unloaded from the modeling viewport"
        } else {
            "Mesh requested for the modeling viewport"
        }
        .into();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1 << 30;

    #[test]
    fn manual_unloads_stay_out_of_the_budget_and_survive_recovery_and_tab_switches() {
        let mut app = crate::tests::box_app();
        let id = app.editor.scene.active().unwrap().id;
        assert!(app.item_triangles().iter().any(|i| i.0 == id && i.1 > 0));
        app.execute(&format!("operandi.item.gpuUnload item:{id} state:true"));
        let triangles = app.item_triangles();
        assert!(!triangles.iter().any(|i| i.0 == id));
        let sample = Sample {
            used: 0,
            budget: GIB,
        };
        app.gpu_memory
            .plan(sample, &triangles, &BTreeSet::from([id]));
        app.watch_gpu_memory();
        assert!(app.gpu_memory.unloaded(id));
        app.new_scene_tab();
        assert!(!app.gpu_memory.unloaded(id));
        assert!(app.switch_scene(0));
        assert!(app.gpu_memory.manual_unloads.contains(&id));
        app.execute(&format!("operandi.item.gpuUnload item:{id} state:false"));
        assert!(app.item_triangles().iter().any(|i| i.0 == id && i.1 > 0));
    }
}
