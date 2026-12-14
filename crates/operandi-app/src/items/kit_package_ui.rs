//! The saved package and channel driver inventory for the Display tab.
use eframe::egui::Ui;
use operandi_core::editor::kit_edit::{DriverMix, DriverOutput};
use operandi_core::item_common::ItemCommon;

pub(super) fn saved_kit_behavior(ui: &mut Ui, common: &ItemCommon) {
    if common.kit_packages.is_empty() && common.kit_drivers.is_empty() {
        return;
    }
    // UIC-113/117/125: use the same layout as native Properties. These
    // rows describe saved records even when their callbacks are unavailable.
    crate::form::rows::section(ui, "Kit Behavior", false, |ui| {
        for (kind, record) in common.kit_packages.iter() {
            crate::form::rows::value(ui, "Package", &format!("{kind} (v{})", record.version))
                .on_hover_text("The package and schema saved on this item");
        }
        for driver in common.kit_drivers.records() {
            crate::form::rows::value(
                ui,
                "Channel Driver",
                &format!("{} (v{})", driver.kind, driver.version),
            )
            .on_hover_text(
                driver
                    .outputs
                    .iter()
                    .map(driver_output)
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
        }
    });
}

fn driver_output(output: &DriverOutput) -> String {
    let mode = match output.mix {
        DriverMix::Override => "Override".to_owned(),
        DriverMix::Blend { weight } => format!("Blend ({:.0}%)", weight * 100.0),
    };
    format!("{} · {mode}", output.channel)
}
