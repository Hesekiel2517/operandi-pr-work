//! Global Illumination ▸ Fast GI and ▸ Light Paths (Cycles placement spec
//! CP-11..CP-15). Fast GI's rows grey while it is off (UIC-92, UIC-93);
//! Light Paths is folded so nobody trips on its switches.
use crate::form::Unit;
use crate::form::rows::{check_d, number_d, section};
use crate::render::render_rows::RenderRows;
use crate::unavailable::Gate;
use crate::*;
use operandi_core::render_settings::{MAX_FAST_GI_AMOUNT, MAX_FAST_GI_BOUNCES, RenderSettings};

/// Fast GI, folded, after Indirect Illumination (CP-11..CP-14).
pub(crate) fn fast_gi_section(
    ui: &mut Ui,
    s: &mut RenderSettings,
    defaults: &RenderRows<'_>,
    note: &mut impl FnMut(Response),
) {
    let (c, d) = (&mut s.cycles, &defaults.cycles);
    section(ui, "Fast GI", true, |ui| {
        // UIC-87: a checkbox row has no left label.
        defaults.channel("fastGi");
        note(check_d(
            ui,
            "Enable",
            &mut c.fast_gi,
            d.fast_gi,
            "After a few bounces, a quick ambient occlusion guess tinted by the \
             environment stands in for the rest of the bounced light. Faster, less \
             accurate",
        ));
        let off = crate::unavailable::unless(c.fast_gi, "Fast GI is off");
        ui.gated_ui(off, |ui| {
            defaults.channel("fastGiBounces");
            note(number_d(
                ui,
                "Bounces",
                &mut c.fast_gi_bounces,
                d.fast_gi_bounces,
                Unit::Count,
                0..=MAX_FAST_GI_BOUNCES,
                "Full bounces before the guess takes over. 0 turns the guess off",
            ));
            defaults.channel("fastGiAoFactor");
            note(number_d(
                ui,
                "AO Factor",
                &mut c.fast_gi_ao_factor,
                d.fast_gi_ao_factor,
                Unit::Scalar,
                0.0..=MAX_FAST_GI_AMOUNT,
                "How strong the guessed light is",
            ));
            defaults.channel("fastGiAoDistance");
            note(number_d(
                ui,
                "AO Distance",
                &mut c.fast_gi_ao_distance,
                d.fast_gi_ao_distance,
                Unit::Suffix(" m"),
                0.0..=MAX_FAST_GI_AMOUNT,
                "How far away surfaces still shade each other in the guess. An \
                 Ambient Occlusion output uses this distance too while Fast GI is on",
            ));
        });
    });
}

/// Light Paths, folded, last on the tab (CP-15): switch kinds of light
/// off to see what each adds.
pub(crate) fn light_paths_section(
    ui: &mut Ui,
    s: &mut RenderSettings,
    defaults: &RenderRows<'_>,
    note: &mut impl FnMut(Response),
) {
    let (l, d) = (&mut s.cycles.light_paths, &defaults.cycles.light_paths);
    section(ui, "Light Paths", true, |ui| {
        for (channel, label, value, default, tip) in [
            (
                "directLight",
                "Direct Light",
                &mut l.direct,
                d.direct,
                "Light reaching surfaces straight from lights and the environment",
            ),
            (
                "indirectLight",
                "Indirect Light",
                &mut l.indirect,
                d.indirect,
                "Light that has bounced off other surfaces first",
            ),
            (
                "diffuseLight",
                "Diffuse",
                &mut l.diffuse,
                d.diffuse,
                "Matte surfaces' shading",
            ),
            (
                "glossyLight",
                "Glossy",
                &mut l.glossy,
                d.glossy,
                "Reflections and shine",
            ),
            (
                "transmissionLight",
                "Transmission",
                &mut l.transmission,
                d.transmission,
                "Light through glass and other see-through surfaces",
            ),
            (
                "emissionLight",
                "Emission",
                &mut l.emission,
                d.emission,
                "Glowing surfaces and the environment seen directly",
            ),
        ] {
            defaults.channel(channel);
            note(check_d(
                ui,
                label,
                value,
                default,
                &format!("{tip}. Off leaves it out of renders"),
            ));
        }
    });
}
