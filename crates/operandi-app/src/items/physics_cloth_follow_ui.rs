//! The Follow Animation section of the Cloth tab (`physics_cloth_ui.rs`):
//! pull the cloth or solid toward its item's own animation (keys, skin,
//! morphs, Mesh Stack) with a damped spring, so flesh moves with the rig
//! and jiggles where its Follow map is weak (core:
//! `physics_cloth_follow.rs`). Bones are closed meshes inside the flesh
//! that hold the points round them exactly. Every edit is
//! `ClothEdit::Follow`, the same as `operandi.physics.cloth.set
//! attr:follow|followFrequency|followDamping|followMap|followBones|followBoneMargin|followSlide|followFibres|followSurface`
//! (UIC-225).
//! Labels and defaults are provisional (PHYS-Q15).
use crate::physics_force_ui::RowLights;
use crate::unavailable::Gate;
use crate::*;
use operandi_core::physics_cloth::{ClothEdit, ClothSettings};
use operandi_core::physics_cloth_follow::{
    FollowAnimation, FollowEdit, MAX_BONE_MARGIN, MAX_DAMPING, MAX_FIBRES, MAX_FREQUENCY,
};

const FOLLOW_OFF: &str = "Switch Follow Animation on first";

/// What the Follow rows choose from: the mesh's one-value maps (weight
/// maps) by name, and the other mesh items that can be bones.
pub(crate) struct FollowChoices {
    pub maps: Vec<String>,
    pub meshes: Vec<(u64, String)>,
    /// The other cloth items, whose simulated surface it can follow.
    pub cloths: Vec<(u64, String)>,
}

/// Follow Animation, Frequency, Damping, Map, then the bones.
pub(crate) fn follow_rows(
    ui: &mut Ui,
    next: &mut ClothSettings,
    choices: &FollowChoices,
    light: RowLights,
) {
    let maps = &choices.maps;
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
        surface_row(ui, f, &choices.cloths);
        number(ui, "Slide", &mut f.slide, 0.01, 1.0, "").on_hover_text(
            "How freely the mesh slides along its animated surface: 0 keeps every point to its \
             place, 1 only keeps it on the surface, so a skin layer rides out and in with the \
             flesh and muscles under it but slides over them",
        );
        bone_rows(ui, f, &choices.meshes);
    });
}

/// Follow: the item's own animation, or another cloth's simulated
/// surface (a skin on a body of flesh).
fn surface_row(ui: &mut Ui, f: &mut FollowAnimation, cloths: &[(u64, String)]) {
    let own = "Own Animation".to_string();
    let mut shown: Vec<(u64, &str)> = vec![(0, own.as_str())];
    shown.extend(cloths.iter().map(|(id, name)| (*id, name.as_str())));
    if !shown.iter().any(|c| c.0 == f.surface) {
        shown.push((f.surface, "(gone)"));
    }
    crate::option_row::choice(ui, "cloth-follow-surface", "Follow", &mut f.surface, &shown)
        .response
        .on_hover_text(
            "What the points follow: the item's own animation, or another cloth's simulated \
             surface, such as skin on a solid body of flesh. With Slide the skin slides over it",
        );
}

/// Each bone with Remove, a mesh to add as a bone, Muscle Fibres and
/// Bone Margin.
fn bone_rows(ui: &mut Ui, f: &mut FollowAnimation, meshes: &[(u64, String)]) {
    let name = |id: u64| {
        (meshes.iter().find(|m| m.0 == id)).map_or_else(|| "(gone)".into(), |m| m.1.clone())
    };
    let mut gone = None;
    for &bone in &f.bones {
        ui.horizontal(|ui| {
            ui.label(format!("Bone: {}", name(bone)));
            if ui.small_button("Remove").clicked() {
                gone = Some(bone);
            }
        });
    }
    if let Some(bone) = gone {
        f.bones.retain(|b| *b != bone);
    }
    let free: Vec<&(u64, String)> = meshes.iter().filter(|m| !f.bones.contains(&m.0)).collect();
    if let Some(first) = free.first() {
        let key = ui.id().with("cloth-follow-bone");
        let mut pick: u64 = ui.data(|d| d.get_temp(key)).unwrap_or(first.0);
        if !free.iter().any(|m| m.0 == pick) {
            pick = first.0;
        }
        ui.horizontal(|ui| {
            crate::controls::dropdown::ComboBox::from_id_salt("cloth-follow-bone")
                .selected_text(name(pick))
                .width(120.)
                .show_ui(ui, |ui| {
                    for (id, label) in &free {
                        ui.selectable_value(&mut pick, *id, label);
                    }
                });
            if ui
                .button("Add Bone")
                .on_hover_text(
                    "A closed mesh inside the flesh, such as a bone or a skull: the points in it \
                     or near it move exactly with it, the rest is carried along",
                )
                .clicked()
            {
                f.bones.push(pick);
            }
        });
        ui.data_mut(|d| d.insert_temp(key, pick));
    }
    number(ui, "Muscle Fibres", &mut f.fibres, 0.01, MAX_FIBRES, "").on_hover_text(
        "How much a fully tensed Muscle bone shortens the flesh round it along its length: the \
         flesh gathers toward the muscle's middle and swells. 0 is off",
    );
    number(
        ui,
        "Bone Margin",
        &mut f.bone_margin,
        0.002,
        MAX_BONE_MARGIN,
        " m",
    )
    .on_hover_text("Points this close outside a bone are held by it too");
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
        (old.bones != new.bones).then(|| FollowEdit::Bones(new.bones.clone())),
        (old.bone_margin != new.bone_margin).then_some(FollowEdit::BoneMargin(new.bone_margin)),
        (old.slide != new.slide).then_some(FollowEdit::Slide(new.slide)),
        (old.fibres != new.fibres).then_some(FollowEdit::Fibres(new.fibres)),
        (old.surface != new.surface).then_some(FollowEdit::Surface(new.surface)),
    ];
    edits.into_iter().flatten().next().map(ClothEdit::Follow)
}

/// The mesh items other than `own` with polygons, the ones that can be
/// bones, by id and name.
pub(crate) fn bone_meshes(scene: &operandi_core::Scene, own: u64) -> Vec<(u64, String)> {
    (scene.items.iter())
        .filter(|i| i.id != own && !i.mesh.faces.is_empty())
        .map(|i| (i.id, i.name.clone()))
        .collect()
}

/// The cloth items other than `own`, by id and name.
pub(crate) fn other_cloths(scene: &operandi_core::Scene, own: u64) -> Vec<(u64, String)> {
    (scene.cloths())
        .filter(|i| i.id != own)
        .map(|i| (i.id, i.name.clone()))
        .collect()
}

/// The names of `mesh`'s one-value maps, the ones Follow can read.
pub(crate) fn weight_maps(mesh: &operandi_core::Mesh) -> Vec<String> {
    (mesh.attributes.typed_maps.iter())
        .filter(|(_, m)| m.dimension == 1)
        .map(|(name, _)| name.clone())
        .collect()
}
