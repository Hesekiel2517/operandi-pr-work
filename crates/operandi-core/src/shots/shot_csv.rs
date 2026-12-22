//! The shot list as CSV (one row per shot), both ways, so a production's
//! own spreadsheet can name and fill the list.
//!
//! Columns (any order, any case): `code` (the key rows are matched by),
//! `sequence`, `name`, `frames` (`1-120` or one frame), `camera`, `clip`,
//! `status`, `note`, `render`, and one column per Look named like its
//! pass group (`Material`). A Look cell holds an option name, or several
//! (`oak|walnut`, or `oak,walnut` in a `;` file) for a product matrix.
//! Any other column is kept on the shot for name templates (`{client}`).
//! Fields are separated by `,` or `;` (what a spreadsheet set to German
//! saves); `#` lines are comments.
use super::shot_activate::shot_mut;
use super::shot_args::*;
use super::shot_commands::{add_sequence, add_shot};
use crate::render_passes::{csv_rows_by, csv_separator};
use crate::{Editor, Result, Scene};
use std::collections::BTreeMap;

/// The columns with a fixed meaning.
const FIXED: [&str; 9] = [
    "code", "sequence", "name", "frames", "camera", "clip", "status", "note", "render",
];

/// Returns whether `name` was a CSV command.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<bool> {
    match name {
        "operandi.shot.exportCsv" => {
            let path = req_text(a, "path")?;
            let semicolon = opt_bool(a, "semicolon")?.unwrap_or(false);
            let text = export(&e.scene, semicolon);
            std::fs::write(&path, text).map_err(|err| format!("{path}: {err}"))?;
            e.anim.note = Some(format!("Exported the shot list to {path}"));
        }
        "operandi.shot.importCsv" => {
            let text = match opt_text(a, "text") {
                Some(t) => t,
                None => {
                    let path = req_text(a, "path")?;
                    std::fs::read_to_string(&path).map_err(|err| format!("{path}: {err}"))?
                }
            };
            let create = opt_bool(a, "create")?.unwrap_or(false);
            let dry = opt_bool(a, "dryRun")?.unwrap_or(false);
            let report = import(e, &text, create, dry)?;
            e.anim.note = Some(report);
        }
        "operandi.shot.render" => super::shot_render::render(e, a)?,
        _ => return Ok(false),
    }
    Ok(true)
}

fn field(s: &str, sep: char) -> String {
    if s.contains([sep, '"', '\n', '\r']) || s.starts_with(' ') || s.ends_with(' ') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}

/// The shot list as CSV text.
pub fn export(scene: &Scene, semicolon: bool) -> String {
    let sep = if semicolon { ';' } else { ',' };
    let list_sep = if semicolon { "," } else { "|" };
    let looks: Vec<(u64, String)> = scene
        .shots
        .looks
        .iter()
        .filter_map(|g| scene.pass_group(*g).map(|grp| (*g, grp.name.clone())))
        .collect();
    let mut extra: Vec<String> = Vec::new();
    for q in &scene.shots.sequences {
        for sh in &q.shots {
            for k in sh.extra.keys() {
                if !extra.contains(k) {
                    extra.push(k.clone());
                }
            }
        }
    }
    let mut head: Vec<String> = FIXED.iter().map(|s| s.to_string()).collect();
    head.extend(looks.iter().map(|(_, n)| n.clone()));
    head.extend(extra.iter().cloned());
    let mut out = String::new();
    let line = |cells: Vec<String>, out: &mut String| {
        let row: Vec<String> = cells.iter().map(|c| field(c, sep)).collect();
        out.push_str(&row.join(&sep.to_string()));
        out.push('\n');
    };
    line(head, &mut out);
    for q in &scene.shots.sequences {
        for sh in &q.shots {
            let clip = sh
                .current_take()
                .and_then(|t| t.strips.first())
                .and_then(|s| scene.shots.clips.iter().find(|c| c.id == s.clip))
                .map(|c| c.name.clone())
                .unwrap_or_default();
            let camera = sh
                .camera
                .and_then(|c| scene.item(c))
                .map(|i| i.name.clone())
                .unwrap_or_default();
            let mut cells = vec![
                sh.code.clone(),
                q.name.clone(),
                sh.name.clone(),
                frames_text(sh.frames),
                camera,
                clip,
                sh.status.clone(),
                sh.note.clone(),
                if sh.render { "yes".into() } else { "no".into() },
            ];
            for (g, _) in &looks {
                let names: Vec<String> = sh
                    .looks
                    .get(g)
                    .into_iter()
                    .flatten()
                    .filter_map(|p| scene.pass_group(*g)?.pass(*p).map(|p| p.name.clone()))
                    .collect();
                cells.push(names.join(list_sep));
            }
            for k in &extra {
                cells.push(sh.extra.get(k).cloned().unwrap_or_default());
            }
            line(cells, &mut out);
        }
    }
    out
}

/// What one column means.
#[derive(Clone, Debug, PartialEq)]
enum Column {
    Fixed(&'static str),
    Look(u64),
    /// A Look column whose pass group doesn't exist yet (`create` makes it).
    NewLook(String),
    Extra(String),
}

fn columns(scene: &Scene, head: &[String], create: bool) -> Vec<Column> {
    head.iter()
        .map(|h| {
            let t = h.trim();
            if let Some(f) = FIXED.iter().find(|f| f.eq_ignore_ascii_case(t)) {
                return Column::Fixed(f);
            }
            let named = t.strip_prefix("look:").map(str::trim);
            let name = named.unwrap_or(t);
            match scene
                .render_passes
                .groups
                .iter()
                .find(|g| g.name.eq_ignore_ascii_case(name))
            {
                Some(g) => Column::Look(g.id),
                None if named.is_some() && create => Column::NewLook(name.to_owned()),
                None => Column::Extra(t.to_owned()),
            }
        })
        .collect()
}

/// Reads `text` into the shot list as one undo step (or only reports
/// with `dry`). Rows are matched by code; new codes make new shots. With
/// `create`, missing sequences, Look options and `look:` columns are made.
pub fn import(e: &mut Editor, text: &str, create: bool, dry: bool) -> Result<String> {
    let sep = csv_separator(text);
    let rows: Vec<Vec<String>> = csv_rows_by(text, sep)
        .into_iter()
        .filter(|r| !r.iter().all(|c| c.trim().is_empty()))
        .filter(|r| !r.first().is_some_and(|c| c.trim_start().starts_with('#')))
        .collect();
    let Some((head, body)) = rows.split_first() else {
        return Err("The CSV has no header row".into());
    };
    if !head.iter().any(|h| h.trim().eq_ignore_ascii_case("code")) {
        return Err("The CSV needs a code column (the key each shot is matched by)".into());
    }
    let mut scene = e.scene.clone();
    let mut report = Report::default();
    let cols = columns(&scene, head, create);
    for col in &cols {
        if let Column::NewLook(n) = col {
            report.created.push(format!("Look {n}"));
        }
    }
    make_new_looks(&mut scene, &cols)?;
    let cols = columns(&scene, head, create);
    for row in body {
        import_row(&mut scene, &cols, row, sep, create, &mut report)?;
    }
    let text = report.text(dry);
    if dry {
        return Ok(text);
    }
    let new = scene;
    step(e, "Import Shot List", move |s| {
        *s = new;
        Ok(())
    })?;
    Ok(text)
}

fn make_new_looks(scene: &mut Scene, cols: &[Column]) -> Result<()> {
    for c in cols {
        let Column::NewLook(n) = c else {
            continue;
        };
        if scene.render_passes.groups.len() >= crate::render_passes::MAX_GROUPS {
            return Err("Too many pass groups".into());
        }
        let id = new_id(scene)?;
        scene
            .render_passes
            .groups
            .push(crate::render_passes::PassGroup {
                id,
                name: n.clone(),
                channels: Vec::new(),
                items: Vec::new(),
                passes: Vec::new(),
                active: None,
                base: BTreeMap::new(),
                output: false,
            });
        scene.shots.looks.push(id);
    }
    Ok(())
}

#[derive(Default)]
struct Report {
    added: usize,
    changed: usize,
    created: Vec<String>,
    unknown: Vec<String>,
}

impl Report {
    fn text(&self, dry: bool) -> String {
        let verb = if dry { "Would add" } else { "Added" };
        let mut t = format!("{verb} {} shots, updated {}", self.added, self.changed);
        if !self.created.is_empty() {
            t.push_str(&format!("; made {}", self.created.join(", ")));
        }
        if !self.unknown.is_empty() {
            t.push_str(&format!(
                "; not found (import with create to make them): {}",
                self.unknown.join(", ")
            ));
        }
        t
    }
}

fn cell<'a>(cols: &[Column], row: &'a [String], name: &str) -> Option<&'a str> {
    cols.iter()
        .position(|c| matches!(c, Column::Fixed(f) if *f == name))
        .and_then(|i| row.get(i))
        .map(|s| s.trim())
}

fn import_row(
    s: &mut Scene,
    cols: &[Column],
    row: &[String],
    sep: char,
    create: bool,
    report: &mut Report,
) -> Result<()> {
    let Some(code) = cell(cols, row, "code").filter(|c| !c.is_empty()) else {
        return Ok(());
    };
    let seq_name = cell(cols, row, "sequence").unwrap_or("").to_owned();
    let id = match find_shot(s, code) {
        Some(id) => {
            report.changed += 1;
            id
        }
        None => {
            let q = sequence_for(s, &seq_name)?;
            report.added += 1;
            add_shot(s, q, code, "", None)?
        }
    };
    if !seq_name.is_empty() {
        let q = sequence_for(s, &seq_name)?;
        let (cur, i) = super::shot_activate::locate(s, id).ok_or("shot gone")?;
        if s.shots.sequences[cur].id != q {
            let shot = s.shots.sequences[cur].shots.remove(i);
            if let Some(dest) = s.shots.sequences.iter_mut().find(|x| x.id == q) {
                dest.shots.push(shot);
            }
        }
    }
    for (i, col) in cols.iter().enumerate() {
        let value = row.get(i).map(|v| v.trim()).unwrap_or("");
        match col {
            Column::Fixed(f) => fixed_cell(s, id, f, value, create, report)?,
            Column::Look(g) => look_cell(s, id, *g, value, sep, create, report)?,
            Column::Extra(k) => {
                let sh = shot_mut(s, id)?;
                if value.is_empty() {
                    sh.extra.remove(k);
                } else {
                    sh.extra.insert(k.clone(), value.to_owned());
                }
            }
            Column::NewLook(_) => {}
        }
    }
    Ok(())
}

/// The sequence called `name` (the first one, or a new one, when empty
/// or missing).
fn sequence_for(s: &mut Scene, name: &str) -> Result<u64> {
    if let Some(q) = s
        .shots
        .sequences
        .iter()
        .find(|q| q.name == name || (name.is_empty()))
    {
        return Ok(q.id);
    }
    add_sequence(s, name)
}

fn fixed_cell(
    s: &mut Scene,
    id: u64,
    f: &str,
    value: &str,
    create: bool,
    report: &mut Report,
) -> Result<()> {
    let code = super::shot_activate::shot(s, id)
        .map(|x| x.code.clone())
        .unwrap_or_default();
    match f {
        "name" => shot_mut(s, id)?.name = value.to_owned(),
        "status" => shot_mut(s, id)?.status = value.to_owned(),
        "note" => shot_mut(s, id)?.note = value.to_owned(),
        "frames" => {
            shot_mut(s, id)?.frames =
                parse_frames(value).map_err(|err| format!("Shot {code}: {err}"))?;
        }
        "render" => {
            shot_mut(s, id)?.render = !matches!(
                value.to_ascii_lowercase().as_str(),
                "no" | "0" | "false" | "off" | "nein"
            );
        }
        "camera" => {
            let cam = s
                .items
                .iter()
                .find(|i| i.camera.is_some() && (i.name == value || i.id.to_string() == value))
                .map(|i| i.id);
            if cam.is_none() && !value.is_empty() {
                report.unknown.push(format!("camera {value}"));
            }
            shot_mut(s, id)?.camera = cam;
        }
        "clip" if !value.is_empty() => clip_cell(s, id, value, create, report)?,
        _ => {}
    }
    Ok(())
}

/// A clip named in the CSV: the shot's take plays it when it plays
/// nothing yet.
fn clip_cell(s: &mut Scene, id: u64, name: &str, _create: bool, report: &mut Report) -> Result<()> {
    let Some(clip) = s.shots.clips.iter().find(|c| c.name == name).map(|c| c.id) else {
        report.unknown.push(format!("clip {name}"));
        return Ok(());
    };
    let sh = super::shot_activate::shot(s, id).ok_or("shot gone")?;
    let take = sh.current_take().ok_or("shot has no take")?;
    if take.strips.iter().any(|x| x.clip == clip) {
        return Ok(());
    }
    let (tid, empty) = (take.id, take.strips.is_empty());
    if !empty {
        return Ok(());
    }
    let start = sh.frames.map(|(a, _)| a as f64);
    let rate = s.time.rate;
    let extent = s
        .shots
        .clips
        .iter()
        .find(|c| c.id == clip)
        .and_then(|c| c.extent(rate));
    let start = start.or(extent.map(|e| e.0)).unwrap_or(0.);
    super::clip_commands::add_strip(s, id, tid, clip, start, Some(0))?;
    Ok(())
}

fn look_cell(
    s: &mut Scene,
    id: u64,
    g: u64,
    value: &str,
    sep: char,
    create: bool,
    report: &mut Report,
) -> Result<()> {
    if !s.shots.looks.contains(&g) {
        s.shots.looks.push(g);
    }
    let splitters: &[char] = if sep == ';' { &[',', '|'] } else { &['|'] };
    let mut picks = Vec::new();
    for name in value
        .split(splitters)
        .map(str::trim)
        .filter(|n| !n.is_empty())
    {
        let found = s
            .pass_group(g)
            .and_then(|grp| grp.passes.iter().find(|p| p.name == name))
            .map(|p| p.id);
        let p = match found {
            Some(p) => p,
            None if create => {
                let p = new_option(s, g, name)?;
                let look = s.pass_group(g).map(|x| x.name.clone()).unwrap_or_default();
                report.created.push(format!("{look} {name}"));
                p
            }
            None => {
                let look = s.pass_group(g).map(|x| x.name.clone()).unwrap_or_default();
                report.unknown.push(format!("{look} {name}"));
                continue;
            }
        };
        picks.push(p);
    }
    let sh = shot_mut(s, id)?;
    let old = sh.looks.get(&g).cloned().unwrap_or_default();
    if picks.is_empty() {
        sh.looks.remove(&g);
    } else {
        sh.looks.insert(g, picks.clone());
    }
    if old != picks {
        sh.skip.clear();
    }
    Ok(())
}

/// An empty pass called `name` in group `g` (it inherits every value).
fn new_option(s: &mut Scene, g: u64, name: &str) -> Result<u64> {
    let id = new_id(s)?;
    let grp = s
        .render_passes
        .groups
        .iter_mut()
        .find(|x| x.id == g)
        .ok_or("Look gone")?;
    if grp.passes.len() >= crate::render_passes::MAX_PASSES {
        return Err(format!("{} has too many options", grp.name));
    }
    grp.passes.push(crate::render_passes::RenderPass {
        id,
        name: name.to_owned(),
        render: true,
        values: BTreeMap::new(),
    });
    Ok(id)
}
