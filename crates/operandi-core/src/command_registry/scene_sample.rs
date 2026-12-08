//! `operandi.scene.sample` (kit API 2): chosen items' world matrices, and
//! a camera's lens and a light's values, on every frame of a range, as one
//! JSON answer. Exporters that bake animation into another program (the
//! After Effects kit) read it instead of moving the document's time once
//! per frame.
//!
//! Each frame is the scene posed at that frame (keys), then its rig
//! (constraints, links, parent spaces), as renders see transforms. Mesh
//! stacks aren't evaluated: only transforms, lenses and lights come back.
use crate::camera_light::{FilmFit, LightKind, Projection};
use glam::DMat4;
use serde_json::{Map, Value, json};

/// Most frames one answer samples.
pub const MAX_FRAMES: i64 = 100_000;

/// The handler behind the registry entry: a query changes nothing.
pub fn run(
    _: &mut crate::Editor,
    _: &str,
    _: &Map<String, Value>,
) -> Result<Option<crate::Command>, String> {
    Ok(None)
}

fn whole(a: &Map<String, Value>, key: &str) -> Result<Option<i64>, String> {
    match a.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_f64()
            .or_else(|| v.as_str().and_then(|t| t.trim().parse().ok()))
            .filter(|f| f.is_finite())
            .map(|f| Some(f.round() as i64))
            .ok_or(format!("{key}: {v} isn't a frame number")),
    }
}

fn ids(e: &crate::Editor, a: &Map<String, Value>) -> Result<Vec<u64>, String> {
    let text = match a.get("items") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Array(list)) => list
            .iter()
            .map(|v| v.to_string().trim_matches('"').to_string())
            .collect::<Vec<_>>()
            .join(","),
        _ => return Err("operandi.scene.sample needs items:<id,id,...>".into()),
    };
    let mut out = Vec::new();
    for part in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let id: u64 = part
            .parse()
            .map_err(|_| format!("items: {part} isn't an item id"))?;
        if e.scene.item(id).is_none() {
            return Err(format!("No item {id}"));
        }
        if !out.contains(&id) {
            out.push(id);
        }
    }
    if out.is_empty() {
        return Err("operandi.scene.sample needs at least one item".into());
    }
    Ok(out)
}

/// `operandi.scene.sample items:<ids> [start:<frame>] [end:<frame>] [step:<n>]`.
pub fn answer(
    e: &crate::Editor,
    name: &str,
    a: &Map<String, Value>,
) -> Option<Result<String, String>> {
    if name != "operandi.scene.sample" {
        return None;
    }
    Some(sample(e, a).map(|v| v.to_string()))
}

fn sample(e: &crate::Editor, a: &Map<String, Value>) -> Result<Value, String> {
    let scene = &e.scene;
    let rate = scene.time.rate;
    let items = ids(e, a)?;
    let start = whole(a, "start")?.unwrap_or_else(|| rate.frame_at(scene.time.start));
    let end = whole(a, "end")?.unwrap_or_else(|| rate.frame_at(scene.time.end));
    let step = whole(a, "step")?.unwrap_or(1);
    if step < 1 {
        return Err("step: must be 1 or more".into());
    }
    if end < start {
        return Err(format!("end ({end}) is before start ({start})"));
    }
    if (end - start) / step + 1 > MAX_FRAMES {
        return Err(format!("At most {MAX_FRAMES} frames per answer"));
    }
    let mut tracks: Vec<Vec<Value>> = vec![Vec::new(); items.len()];
    let mut f = start;
    while f <= end {
        let posed = crate::animation::evaluate_at(scene, rate.tick_of(f));
        let rigged = if posed.animation.rig.pieces.is_empty() {
            None
        } else {
            crate::rig_eval::apply(&posed, &crate::rig_eval::evaluate(&posed), false)
        };
        let s = rigged.as_ref().unwrap_or(&posed);
        for (n, id) in items.iter().enumerate() {
            tracks[n].push(frame_of(s, *id, f));
        }
        f += step;
    }
    let list: Vec<Value> = items
        .iter()
        .zip(tracks)
        .map(|(id, frames)| {
            let item = scene.item(*id).expect("checked above");
            json!({
                "id": id,
                "name": item.name,
                "kind": crate::item_query::kind(item),
                "parent": item.parent,
                "frames": frames,
            })
        })
        .collect();
    Ok(json!({
        "fps": rate.as_f64(),
        "start": start,
        "end": end,
        "step": step,
        "render": {"width": scene.render.frame[0], "height": scene.render.frame[1]},
        "render_camera": scene.render_camera(),
        "items": list,
    }))
}

/// Rows 0-2 the axes, row 3 the position (row-vector convention, as
/// `operandi.scene.snapshot` gives them).
fn rows(m: DMat4) -> Value {
    let c = m.to_cols_array_2d();
    json!([c[0], c[1], c[2], c[3]])
}

fn frame_of(scene: &crate::Scene, id: u64, frame: i64) -> Value {
    let world = scene.world_matrix(id).unwrap_or(DMat4::IDENTITY);
    let mut v = json!({"frame": frame, "world": rows(world)});
    let Some(item) = scene.item(id) else {
        return v;
    };
    let Value::Object(o) = &mut v else {
        unreachable!()
    };
    o.insert("visible".into(), json!(scene.shows(item)));
    if let Some(cam) = item.camera.as_ref() {
        let size = cam.render_size(scene.render.frame);
        let aspect = f64::from(size[0]) / f64::from(size[1].max(1));
        let (half_w, half_h) = cam.half_tangents(aspect);
        let shift = cam.film_shift(aspect);
        let ortho = cam.projection == Projection::Orthographic;
        let mut c = json!({
            "projection": match cam.projection {
                Projection::Orthographic => "orthographic",
                Projection::Perspective => "perspective",
                _ => "other",
            },
            "width": size[0],
            "height": size[1],
            "focal_length_mm": cam.focal_length * 1000.0,
            "film_width_mm": cam.film_width * 1000.0,
            "film_height_mm": cam.film_height * 1000.0,
            "film_fit": match cam.film_fit {
                FilmFit::Fill => "fill",
                FilmFit::Overscan => "overscan",
                FilmFit::Horizontal => "horizontal",
                FilmFit::Vertical => "vertical",
            },
            "fov_h": (2.0 * half_w.atan()).to_degrees(),
            "fov_v": (2.0 * half_h.atan()).to_degrees(),
            "lens_shift": [shift[0] / 2.0, shift[1] / 2.0],
            "focus_distance": scene.camera_focus_distance(id).unwrap_or(cam.focus_distance),
            "f_stop": cam.dof.f_stop,
            "dof": cam.dof.enable,
        });
        if ortho && let Value::Object(co) = &mut c {
            co.insert(
                "ortho_width".into(),
                json!(2.0 * cam.orthographic_half_size(aspect).0),
            );
        }
        o.insert("camera".into(), c);
    }
    if let Some(l) = item.light.as_ref() {
        let kind = match l.kind {
            LightKind::Directional => "directional",
            LightKind::Point => "point",
            LightKind::Spot => "spot",
            LightKind::Area => "area",
            LightKind::Portal => "portal",
            LightKind::Cylinder => "cylinder",
            LightKind::Mesh => "mesh",
            LightKind::Photometric => "photometric",
            LightKind::Dome => "dome",
        };
        o.insert(
            "light".into(),
            json!({
                "kind": kind,
                "intensity": l.intensity * (1.0 - l.dissolve),
                "color": l.color,
                "shadows": l.shadow != crate::camera_light::ShadowType::None,
                "cone_angle": l.cone_angle.to_degrees(),
                "soft_edge": l.soft_edge.to_degrees(),
                "radius": l.radius,
            }),
        );
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(e: &crate::Editor, args: Value) -> Result<Value, String> {
        let Value::Object(a) = args else {
            unreachable!()
        };
        answer(e, "operandi.scene.sample", &a)
            .expect("answers")
            .map(|t| serde_json::from_str(&t).expect("json"))
    }

    fn run(e: &mut crate::Editor, line: &str) {
        crate::command_line::run_line(e, line)
            .expect("a command")
            .unwrap_or_else(|err| panic!("{line}: {err}"));
    }

    fn new_item(e: &mut crate::Editor, line: &str) -> u64 {
        run(e, line);
        e.scene.selection.item.expect("the new item")
    }

    /// A keyed locator moves between frames; the document's time stays.
    #[test]
    fn a_keyed_locator_is_sampled_on_every_frame() {
        let mut e = crate::Editor::default();
        let id = e.scene.add_group_locator().expect("locator");
        run(&mut e, "operandi.time.set frame:0");
        run(
            &mut e,
            &format!("transform.channel name:pos.X value:0 item:{id}"),
        );
        run(&mut e, &format!("operandi.key.set channels:{id}:pos.X"));
        run(&mut e, "operandi.time.set frame:10");
        run(
            &mut e,
            &format!("transform.channel name:pos.X value:2 item:{id}"),
        );
        run(&mut e, &format!("operandi.key.set channels:{id}:pos.X"));
        let before = e.scene.time.current;
        let s = ask(
            &e,
            json!({"items": id.to_string(), "start": 0, "end": 10, "step": 5}),
        )
        .expect("ok");
        assert_eq!(e.scene.time.current, before);
        let frames = s["items"][0]["frames"].as_array().expect("frames");
        assert_eq!(frames.len(), 3);
        assert_eq!(s["items"][0]["kind"], json!("groupLocator"));
        let x = |n: usize| frames[n]["world"][3][0].as_f64().expect("x");
        assert!(x(0).abs() < 1e-9, "{s}");
        assert!((x(2) - 2.0).abs() < 1e-9, "{s}");
        assert!(x(1) > 0.0 && x(1) < 2.0, "{s}");
        assert_eq!(frames[1]["frame"], json!(5));
    }

    /// A camera comes with its lens in millimetres and its field of view.
    #[test]
    fn a_camera_comes_with_its_lens() {
        let mut e = crate::Editor::default();
        let id = new_item(&mut e, "item.create camera");
        let s = ask(&e, json!({"items": id.to_string(), "start": 1, "end": 1})).expect("ok");
        let c = &s["items"][0]["frames"][0]["camera"];
        assert!(
            (c["focal_length_mm"].as_f64().expect("f") - 50.0).abs() < 1e-9,
            "{s}"
        );
        assert!((c["film_width_mm"].as_f64().expect("w") - 36.0).abs() < 1e-9);
        assert!(c["fov_h"].as_f64().expect("fov") > 0.0);
        assert_eq!(s["items"][0]["kind"], json!("camera"));
    }

    #[test]
    fn bad_arguments_are_refused() {
        let mut e = crate::Editor::default();
        let id = e.scene.add_group_locator().expect("locator");
        assert!(ask(&e, json!({})).is_err());
        assert!(ask(&e, json!({"items": "999999"})).is_err());
        assert!(ask(&e, json!({"items": id.to_string(), "start": 5, "end": 1})).is_err());
        assert!(ask(&e, json!({"items": id.to_string(), "step": 0})).is_err());
    }

    /// `operandi.item.list` names the item groups an item is in, so a kit
    /// can export the members of a group such as AE_Export.
    #[test]
    fn the_item_list_names_each_items_groups() {
        let mut e = crate::Editor::default();
        let id = e.scene.add_group_locator().expect("locator");
        let other = e.scene.add_group_locator().expect("locator");
        e.scene.new_group(Some("AE_Export"), &[id]).expect("group");
        let a = Map::new();
        let text = crate::command_exec::answer(&e, "operandi.item.list", &a)
            .expect("answers")
            .expect("ok");
        let list: Value = serde_json::from_str(&text).expect("json");
        let of = |want: u64| {
            list.as_array()
                .expect("list")
                .iter()
                .find(|i| i["id"] == json!(want))
                .expect("listed")["groups"]
                .clone()
        };
        assert_eq!(of(id), json!(["AE_Export"]));
        assert_eq!(of(other), json!([]));
    }

    /// `operandi.itemGroup.add` makes the group from the selection, adds to
    /// it later, and `remove` takes items out; each one undo step.
    #[test]
    fn item_groups_by_name_from_a_script() {
        let mut e = crate::Editor::default();
        let a = new_item(&mut e, "item.create camera");
        let b = e.scene.add_group_locator().expect("locator");
        run(&mut e, "operandi.itemGroup.add name:AE_Export");
        let g = e
            .scene
            .groups
            .iter()
            .find(|g| g.name == "AE_Export")
            .expect("made")
            .id;
        assert_eq!(e.scene.group_members(g), vec![a]);
        run(
            &mut e,
            &format!("operandi.itemGroup.add name:AE_Export items:{b},{a}"),
        );
        assert_eq!(e.scene.group_members(g), vec![a, b]);
        assert_eq!(e.scene.groups.len(), 1);
        // Nothing new to add, or nothing to take out, is refused.
        let again = crate::command_line::run_line(
            &mut e,
            &format!("operandi.itemGroup.add name:AE_Export items:{a}"),
        );
        assert!(matches!(again, Some(Err(_))), "{again:?}");
        run(
            &mut e,
            &format!("operandi.itemGroup.remove name:AE_Export items:{a}"),
        );
        assert_eq!(e.scene.group_members(g), vec![b]);
        let none =
            crate::command_line::run_line(&mut e, "operandi.itemGroup.remove name:Nope items:1");
        assert!(matches!(none, Some(Err(_))), "{none:?}");
        e.dispatch(crate::Command::Undo).expect("undo remove");
        assert_eq!(e.scene.group_members(g), vec![a, b]);
    }
}
