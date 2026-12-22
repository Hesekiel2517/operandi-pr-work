//! Rendering the shot list: one batch run per shot (per matrix
//! combination for a still with several options in a Look), named by the
//! output template. The app's pass batch runner renders them
//! (render_passes.rs `PassRun::shot`).
use super::shot_activate::{frames_of, look_pick, shot};
use super::shot_args::*;
use super::shot_list::{MAX_MATRIX, Shot};
use crate::render_passes::{PassBatch, PassRequest, PassRun, safe_file_part};
use crate::{Editor, Result, Scene};
use std::collections::BTreeSet;

/// The template used when the scene sets none.
pub const DEFAULT_TEMPLATE: &str = "{code}_{looks}_v{take}";

/// Every combination a shot renders: one option per matrix Look (in Look
/// column order) as (look, option), skipped ones left out. A shot with no
/// matrix gives one empty combination.
pub fn combinations(scene: &Scene, sh: &Shot) -> Vec<Vec<(u64, u64)>> {
    let looks = sh.matrix_looks(&scene.shots.looks);
    let mut out: Vec<Vec<(u64, u64)>> = vec![Vec::new()];
    for g in &looks {
        let opts = &sh.looks[g];
        let mut next = Vec::with_capacity(out.len() * opts.len());
        for c in &out {
            for p in opts {
                let mut c = c.clone();
                c.push((*g, *p));
                next.push(c);
            }
            if next.len() > MAX_MATRIX {
                break;
            }
        }
        out = next;
    }
    out.retain(|c| {
        let ids: Vec<u64> = c.iter().map(|(_, p)| *p).collect();
        !sh.skip.contains(&ids)
    });
    out.truncate(MAX_MATRIX);
    out
}

/// The option shot `id` shows for `look` with `combo` applied.
fn option_name(scene: &Scene, id: u64, take: u64, combo: &[(u64, u64)], look: u64) -> String {
    let pick = combo
        .iter()
        .find(|(g, _)| *g == look)
        .map(|(_, p)| *p)
        .or_else(|| look_pick(scene, id, take, look));
    pick.and_then(|p| scene.pass_group(look)?.pass(p).map(|p| p.name.clone()))
        .unwrap_or_default()
}

/// The output name of shot `id`, take `take`, combination `combo`.
pub fn output_name(scene: &Scene, id: u64, take: u64, combo: &[(u64, u64)]) -> String {
    let Some(sh) = shot(scene, id) else {
        return String::new();
    };
    let template = if scene.shots.template.trim().is_empty() {
        DEFAULT_TEMPLATE
    } else {
        scene.shots.template.trim()
    };
    let seq = scene
        .shots
        .sequences
        .iter()
        .find(|q| q.shots.iter().any(|s| s.id == id))
        .map(|q| q.name.clone())
        .unwrap_or_default();
    let take_name = sh.take(take).map(|t| t.name.clone()).unwrap_or_default();
    let looks: Vec<String> = scene
        .shots
        .looks
        .iter()
        .map(|g| option_name(scene, id, take, combo, *g))
        .filter(|n| !n.is_empty())
        .collect();
    let token = |name: &str| -> Option<String> {
        let lower = name.to_ascii_lowercase();
        let fixed = match lower.as_str() {
            "code" => Some(sh.code.clone()),
            "name" => Some(sh.name.clone()),
            "sequence" => Some(seq.clone()),
            "take" => Some(take_name.clone()),
            "status" => Some(sh.status.clone()),
            "looks" => Some(looks.join("_")),
            _ => None,
        };
        fixed
            .or_else(|| {
                scene.shots.looks.iter().find_map(|g| {
                    let grp = scene.pass_group(*g)?;
                    grp.name
                        .eq_ignore_ascii_case(name)
                        .then(|| option_name(scene, id, take, combo, *g))
                })
            })
            .or_else(|| {
                sh.extra
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(name))
                    .map(|(_, v)| v.clone())
            })
    };
    tidy(&fill(template, token))
}

/// `template` with each `{token}` replaced (unknown tokens stay as typed).
pub fn fill(template: &str, token: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(close) => {
                let name = &after[..close];
                match token(name.trim()) {
                    Some(v) => out.push_str(&v),
                    None => {
                        out.push('{');
                        out.push_str(name);
                        out.push('}');
                    }
                }
                rest = &after[close + 1..];
            }
            None => {
                out.push_str(&rest[open..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// Empty tokens leave no doubled or dangling separators.
fn tidy(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        let sep = matches!(c, '_' | '-' | '.' | ' ');
        if sep
            && out
                .chars()
                .last()
                .is_some_and(|l| matches!(l, '_' | '-' | '.' | ' '))
        {
            continue;
        }
        out.push(c);
    }
    let t = out.trim_matches(['_', '-', '.', ' ']).to_owned();
    safe_file_part(&t)
}

/// The batch runs for `ids` (every shot when `None`; with `marked`, only
/// ticked ones).
pub fn runs(scene: &Scene, ids: Option<&[u64]>, marked: bool) -> Result<Vec<PassRun>> {
    let mut runs = Vec::new();
    let mut names = BTreeSet::new();
    for q in &scene.shots.sequences {
        for sh in &q.shots {
            if ids.is_some_and(|ids| !ids.contains(&sh.id)) || (marked && !sh.render) {
                continue;
            }
            let take = sh.current_take().map_or(sh.active_take, |t| t.id);
            let frames: Vec<i64> = match frames_of(scene, sh.id, take) {
                Some((a, b)) if b - a <= 100_000 => (a..=b).collect(),
                Some(_) => return Err(format!("Shot {} is too long to render", sh.code)),
                None => vec![
                    crate::animation::frames(scene.time.rate, scene.time.current).round() as i64,
                ],
            };
            for combo in combinations(scene, sh) {
                let label = output_name(scene, sh.id, take, &combo);
                if !names.insert(label.clone()) {
                    return Err(format!(
                        "Two pictures would be called {label}: add {{code}} or a Look to the name template"
                    ));
                }
                runs.push(PassRun {
                    label,
                    activate: combo,
                    shot: Some((sh.id, take)),
                    frames: Some(frames.clone()),
                });
            }
        }
    }
    Ok(runs)
}

/// `operandi.shot.render`: queues the batch (the app renders it).
pub fn render(e: &mut Editor, a: &Args) -> Result<()> {
    if opt_bool(a, "cancel")?.unwrap_or(false) {
        e.anim.pass_requests.push(PassRequest::Cancel);
        return Ok(());
    }
    let ids = match opt_text(a, "shots") {
        Some(t) => Some(
            t.split(',')
                .filter(|x| !x.trim().is_empty())
                .map(|x| find_shot(&e.scene, x).ok_or_else(|| format!("No shot {x}")))
                .collect::<Result<Vec<u64>>>()?,
        ),
        None => None,
    };
    let marked = opt_bool(a, "marked")?.unwrap_or(ids.is_none());
    let runs = runs(&e.scene, ids.as_deref(), marked)?;
    if runs.is_empty() {
        return Err("Nothing to render: tick Render on a shot".into());
    }
    let format = opt_text(a, "format")
        .unwrap_or_else(|| "png".into())
        .to_ascii_lowercase();
    if !["png", "exr"].contains(&format.as_str()) {
        return Err(format!("format is png or exr, not {format}"));
    }
    let whole = |k: &str| -> Result<Option<u32>> {
        Ok(opt_f64(a, k)?.map(|f| f.round().clamp(1., 1e6) as u32))
    };
    let size = match (whole("width")?, whole("height")?) {
        (Some(w), Some(h)) => Some([w, h]),
        (None, None) => None,
        _ => return Err("Give both width and height, or neither".into()),
    };
    e.anim.pass_requests.push(PassRequest::Render(PassBatch {
        runs,
        folder: opt_text(a, "folder"),
        name: "Shots".into(),
        format,
        samples: whole("samples")?,
        size,
        camera: None,
        frames: Vec::new(),
    }));
    Ok(())
}
