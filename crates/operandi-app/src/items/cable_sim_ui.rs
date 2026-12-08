//! Cable Sim's bake rows in the Properties panel: what the bake holds,
//! Simulate (bakes and saves the result with the step, one undo step) and
//! Check Pins (reports the pin assignment, writes nothing), and the log of
//! the last run. The work is `operandi_core::meshop_cable_sim::simulate`,
//! the same as the `cable.simulate` command (UIC: buttons, menus and
//! commands go through the same operation). Simulate runs on its own
//! thread with a progress bar and Stop; a stopped bake leaves the previous
//! one in place.

use eframe::egui;
use operandi_core::meshop_cable_sim::{BakeWatch, SimReport, simulate, simulate_watched};
use std::sync::{Arc, Mutex};

/// A running Simulate: how far it is, and its report once it is done.
#[derive(Clone)]
struct Job {
    watch: BakeWatch,
    result: Arc<Mutex<Option<Result<SimReport, String>>>>,
}

fn start(scene: &operandi_core::Scene, item: u64, op: u64, ctx: &egui::Context) -> Job {
    let job = Job {
        watch: BakeWatch::default(),
        result: Arc::new(Mutex::new(None)),
    };
    let (scene, worker, repaint) = (scene.clone(), job.clone(), ctx.clone());
    std::thread::spawn(move || {
        let report = simulate_watched(&scene, item, op, false, Some(&worker.watch))
            .map_err(|e| e.to_string());
        if let Ok(mut r) = worker.result.lock() {
            *r = Some(report);
        }
        repaint.request_repaint();
    });
    job
}

/// Takes a finished report into the step's values and the log.
fn finish(
    report: Result<SimReport, String>,
    ctx: &egui::Context,
    log_id: egui::Id,
    changes: &mut serde_json::Map<String, serde_json::Value>,
) -> Option<String> {
    match report.and_then(|r| r.values().map(|v| (r, v)).map_err(|e| e.to_string())) {
        Ok((report, values)) => {
            changes.extend(values);
            ctx.data_mut(|d| d.insert_temp(log_id, report.lines.join("\n")));
            None
        }
        Err(e) => {
            ctx.data_mut(|d| d.insert_temp(log_id, e.clone()));
            Some(e)
        }
    }
}

/// Draws the section; returns a line for the status bar when a run failed.
pub(crate) fn section(
    ui: &mut egui::Ui,
    scene: &operandi_core::Scene,
    values: &serde_json::Value,
    item: u64,
    op: u64,
    changes: &mut serde_json::Map<String, serde_json::Value>,
) -> Option<String> {
    use crate::form::rows;
    let log_id = egui::Id::new(("cable-sim-log", item, op));
    let job_id = egui::Id::new(("cable-sim-job", item, op));
    let cache = &values["cache"];
    let mut failed = None;
    rows::section(ui, "Bake", false, |ui| {
        let shown = if cache.is_null() {
            "Not simulated".to_owned()
        } else {
            let samples = cache["times"].as_array().map_or(0, Vec::len);
            let particles = cache["particles"].as_u64().unwrap_or(0);
            format!("{samples} samples, {particles} particles")
        };
        rows::value(ui, "Baked", &shown);
        let ctx = ui.ctx().clone();
        let job: Option<Job> = ctx.data(|d| d.get_temp(job_id));
        if let Some(job) = job {
            let done = job.result.lock().ok().and_then(|mut r| r.take());
            if let Some(report) = done {
                ctx.data_mut(|d| d.remove::<Job>(job_id));
                failed = finish(report, &ctx, log_id, changes);
            } else {
                ui.add(egui::ProgressBar::new(job.watch.fraction()).show_percentage());
                let stopping = job.watch.stop.load(std::sync::atomic::Ordering::Relaxed);
                let label = if stopping { "Stopping…" } else { "Stop" };
                if rows::button(ui, label)
                    .on_hover_text("Stop the bake; the previous bake stays")
                    .clicked()
                {
                    job.watch
                        .stop
                        .store(true, std::sync::atomic::Ordering::Relaxed);
                }
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        } else {
            if rows::button(ui, "Simulate")
                .on_hover_text(
                    "Pin the cable's ends to the parts they run into and bake every sample \
                     from Start Frame to End Frame; the bake is saved with the scene",
                )
                .clicked()
            {
                let job = start(scene, item, op, &ctx);
                ctx.data_mut(|d| {
                    d.insert_temp(job_id, job);
                    d.insert_temp(log_id, "Simulating…".to_owned());
                });
            }
            if rows::button(ui, "Check Pins")
                .on_hover_text("Report which part each cable end is pinned to, without baking")
                .clicked()
            {
                // Check Pins writes nothing, not even the driver's range.
                let text = match simulate(scene, item, op, true) {
                    Ok(report) => report.lines.join("\n"),
                    Err(e) => {
                        failed = Some(e.to_string());
                        e.to_string()
                    }
                };
                ctx.data_mut(|d| d.insert_temp(log_id, text));
            }
        }
        let log: Option<String> = ui.data(|d| d.get_temp(log_id));
        let log = log.or_else(|| {
            cache["notes"]
                .as_str()
                .filter(|n| !n.is_empty())
                .map(String::from)
        });
        if let Some(log) = log {
            rows::note(ui, &log);
        }
        rows::note(
            ui,
            "Draw the cable's ends into the clamps they belong to. Empty Pin Items and \
             Colliders mean every other shown mesh. A relative morph 'cable_goal' on the \
             curves is the Goal. Simulate again after changing the curves, the bake \
             settings or the scene's animation.",
        );
    });
    failed
}

/// Cable Geometry's Assign Slots row: writes the slot order its last run
/// suggests (wires sorted round each mouth by exit angle) into Slot Order,
/// as `cable.assignSlots` does.
pub(crate) fn geometry_section(
    ui: &mut egui::Ui,
    status: Option<&operandi_core::mesh_stack::OpStatus>,
    changes: &mut serde_json::Map<String, serde_json::Value>,
) {
    use crate::form::rows;
    let suggestion = operandi_core::meshop_cable_geometry::slot_suggestion(status);
    rows::section(ui, "Slots", false, |ui| {
        use crate::unavailable::Gate;
        let why = suggestion
            .is_none()
            .then_some("No sheath with wires, or Slot Order already sorts them");
        let button = ui
            .gated_ui(why, |ui| rows::button(ui, "Assign Slots"))
            .inner
            .on_hover_text(
                "Sort the wires round each sheath mouth by their exit angle so none cross, \
                 and write that order into Slot Order",
            );
        if button.clicked()
            && let Some(s) = suggestion
        {
            changes.insert("slotOrder".into(), s.into());
        }
    });
}
