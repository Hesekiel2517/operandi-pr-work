//! The Follow Animation section of the Cloth tab (`physics_cloth_ui.rs`):
//! pull the cloth or solid toward its item's own animation (keys, skin,
//! morphs, Mesh Stack) with a damped spring, so flesh moves with the rig
//! and jiggles where its Follow map is weak (core:
//! `physics_cloth_follow.rs`). Every edit is `ClothEdit::Follow`, the
//! same as `operandi.physics.cloth.set
//! attr:follow|followFrequency|followDamping|followMap` (UIC-225).
//! Labels and defaults are provisional (PHYS-Q15).
use crate::physics_force_ui::RowLights;
use crate::unavailable::Gate;
use crate::*;
use operandi_core::physics_cloth::{ClothEdit, ClothSettings};
use operandi_core::physics_cloth_follow::{
    FollowAnimation, FollowEdit, MAX_DAMPING, MAX_FREQUENCY,
};

const FOLLOW_OFF: &str = "Switch Follow Animation on first";

/// Follow Animation, Frequency, Damping, Map. `maps` are the mesh's
/// one-value maps (weight maps) by name.
pub(crate) fn follow_rows(
    ui: &mut Ui,
    next: &mut ClothSettings,
    maps: &[String],
    light: RowLights,
) {
    let new = FollowAnimation::default();
    let f = &mut next.follow;
    light(&["clothFollow"], f.on != new.on);
    crate::option_row::check(ui, "Follow Animation", &mut f.on).on_hover_text(
        "Pull every point toward where the item's own animation puts it (keys, skin, morphs, \
         Mesh Stack): it moves with its rig, and lags and jiggles where the Follow map is weak",
    );
    ui.gated_ui((!f.on).then_some(FOLLOW_OFF), |ui| {
        light(&["clothFollowFrequency"], f.frequency != new.frequency);
        number(
            ui,
            "Frequency",
            &mut f.frequency,
            0.05,
            MAX_FREQUENCY,
            " Hz",
        )
        .on_hover_text("How fast a fully weighted point springs back: higher holds tighter");
        light(&["clothFollowDamping"], f.damping != new.damping);
        number(ui, "Damping", &mut f.damping, 0.01, MAX_DAMPING, "")
            .on_hover_text("0 swings on, 1 settles without overshooting");
        let mut names: Vec<String> = maps.to_vec();
        if !names.contains(&f.map) {
            names.insert(0, f.map.clone());
        }
        let shown: Vec<(String, &str)> = names.iter().map(|n| (n.clone(), n.as_str())).collect();
        crate::option_row::choice(ui, "cloth-follow-map", "Map", &mut f.map, &shown)
            .response
            .on_hover_text(
                "The weight map that says how strongly each point follows: 1 moves exactly with \
                 the animation, lower swings looser, 0 is free. Without the map every point is \
                 pulled by the full spring",
            );
    });
}

/// A number row with a unit, 0 to `max`.
fn number(
    ui: &mut Ui,
    label: &str,
    value: &mut f64,
    speed: f64,
    max: f64,
    unit: &str,
) -> egui::Response {
    crate::option_row::field_row(ui, label, |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(value)
                .speed(speed)
                .range(0.0..=max)
                .max_decimals(2)
                .suffix(unit),
        )
    })
    .inner
}

/// The Follow setting the section changed this frame, as an edit.
pub(crate) fn follow_change(old: &FollowAnimation, new: &FollowAnimation) -> Option<ClothEdit> {
    let edits = [
        (old.on != new.on).then_some(FollowEdit::On(new.on)),
        (old.frequency != new.frequency).then_some(FollowEdit::Frequency(new.frequency)),
        (old.damping != new.damping).then_some(FollowEdit::Damping(new.damping)),
        (old.map != new.map).then(|| FollowEdit::Map(new.map.clone())),
    ];
    edits.into_iter().flatten().next().map(ClothEdit::Follow)
}

/// The names of `mesh`'s one-value maps, the ones Follow can read.
pub(crate) fn weight_maps(mesh: &operandi_core::Mesh) -> Vec<String> {
    (mesh.attributes.typed_maps.iter())
        .filter(|(_, m)| m.dimension == 1)
        .map(|(name, _)| name.clone())
        .collect()
}
