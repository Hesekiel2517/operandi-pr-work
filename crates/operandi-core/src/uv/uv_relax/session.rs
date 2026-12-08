//! UVT-350 controls for the live Relax tool.
use super::{RelaxOptions, UvPin, key, layout, relax_mesh};
use crate::uv_box::BoxTransform;
use crate::uv_symmetry::{UvSymmetry, mirror_edit};
use crate::{ActiveFalloff, Editor, Live, Mesh, MeshSlot, Mode, Parameters, Result, Scene, Tool};
use glam::DVec2;
use std::sync::Arc;

/// UV-Q13 (provisional): Relax's pivot starts at the middle of the unit tile.
pub const RELAX_PIVOT: DVec2 = DVec2::splat(0.5);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RelaxControls {
    pub pause: bool,
    pub save_constraints: bool,
    pub symmetry: UvSymmetry,
    pub show_handles: bool,
    /// The UV view's pin drag reports cursor travel in displayed UVs.
    /// Remove the display transform before passing the pin to the solver.
    pub pin_drag: Option<(usize, DVec2, BoxTransform)>,
}

#[derive(Clone, PartialEq)]
pub(crate) struct SavedConstraints {
    item: u64,
    map: String,
    pins: Vec<UvPin>,
}

#[derive(Clone, PartialEq)]
pub(crate) struct RelaxDisplay {
    solution: Arc<RelaxPreview>,
    transform: BoxTransform,
}

#[derive(Clone, PartialEq)]
struct RelaxPreview {
    base: Scene,
    options: RelaxOptions,
    falloff: Option<ActiveFalloff>,
    symmetry: UvSymmetry,
    solved: MeshSlot,
    plan: Option<TransformPlan>,
}

#[derive(Clone, PartialEq)]
struct TransformPlan {
    map: String,
    corners: Vec<(usize, usize, usize)>,
    positions: Vec<DVec2>,
    attributes: crate::Shared<crate::MeshAttributes>,
    bounds: Option<(DVec2, DVec2)>,
}

fn map_name(mesh: &Mesh, options: &RelaxOptions) -> String {
    crate::uv_tools::target_uv_map(mesh, options.uv_map.as_deref())
}

impl Editor {
    pub(crate) fn start_relax_controls(&self, mut p: Parameters) -> Parameters {
        p.relax_session.symmetry = self.uv_symmetry;
        p.uv_box.pivot = Some(RELAX_PIVOT);
        if let Some(item) = self.scene.active()
            && let Some(saved) = &self.session.relax_constraints
            && saved.item == item.id
            && saved.map == map_name(&item.mesh, &p.uv_relax)
        {
            p.uv_relax.pins = rebase_pins(&item.mesh, &item.mesh, &saved.map, &saved.pins);
        }
        p
    }

    pub(crate) fn remember_relax_constraints(&mut self, live: &Live) {
        self.session.relax_preview = None;
        let (Some(start), Some(end)) = (live.base.active(), self.scene.active()) else {
            return;
        };
        let map = map_name(&start.mesh, &live.params.uv_relax);
        let controls = live.params.relax_session;
        if live.params.uv_relax.interactive && controls.save_constraints {
            let pins = rebase_pins(&start.mesh, &end.mesh, &map, &live.params.uv_relax.pins);
            self.session.relax_constraints = Some(SavedConstraints {
                item: start.id,
                map,
                pins,
            });
        } else if self
            .session
            .relax_constraints
            .as_ref()
            .is_some_and(|saved| saved.item == start.id && saved.map == map)
        {
            self.session.relax_constraints = None;
        }
    }

    pub(crate) fn preview_relax(&mut self, mut p: Parameters) -> Result<()> {
        if let Some((index, from, transform)) = p.relax_session.pin_drag.take()
            && let Some(pin) = p.uv_relax.pins.get_mut(index)
        {
            let delta = pin.to - from;
            let unturn = glam::DMat2::from_angle(-transform.angle.to_radians());
            pin.to = from + (unturn * delta) / transform.scale;
        }
        let live = self.session.live.as_ref().ok_or("No active tool")?;
        p.uv_box.pivot.get_or_insert(RELAX_PIVOT);
        let controls = p.relax_session;
        p.uv_relax.validate()?;
        if p.uv_relax.interactive
            && p.uv_relax
                .pins
                .iter()
                .any(|pin| !pin.at.is_finite() || !pin.to.is_finite())
        {
            return Err("Relax pins must have finite UV coordinates".into());
        }
        controls.symmetry.validate()?;
        p.uv_box.validate()?;
        if controls.pause && p.uv_relax.interactive {
            // Keep the displayed solution while pin and solver edits accumulate.
            if controls.show_handles
                && let Some(display) = self.session.relax_preview.as_mut()
                && display.solution.plan.is_none()
            {
                let solve = Arc::make_mut(&mut display.solution);
                solve.prepare_transform();
            }
            self.session.live.as_mut().unwrap().params = p;
            self.uv_symmetry = controls.symmetry;
            return Ok(());
        }
        let mut scene = live.base.clone();
        let falloff = self.active_falloff();
        let transform = p.uv_box;
        let moved = transform.offset != DVec2::ZERO
            || transform.scale != DVec2::ONE
            || transform.angle != 0.;
        let needs_plan = controls.show_handles || moved || controls.symmetry.axis.is_some();
        let cached = self
            .session
            .relax_preview
            .as_ref()
            .map(|display| &display.solution);
        let cached = cached.filter(|cache| {
            cache.base == scene
                && cache.options == p.uv_relax
                && cache.falloff == falloff
                && cache.symmetry == controls.symmetry
                && (!needs_plan || cache.plan.is_some())
        });
        let cache = match cached {
            Some(cache) => Arc::clone(cache),
            None => Arc::new(RelaxPreview::solve(&scene, &p, falloff, needs_plan)?),
        };
        let mirror = controls.symmetry.axis.is_some() && p.uv_relax.iterations > 0;
        scene.active_mut().unwrap().mesh = if moved || mirror {
            cache.edited_mesh(transform, moved)?
        } else {
            cache.solved.clone()
        };
        self.finish_preview(scene, p, None)?;
        self.session.relax_preview = Some(RelaxDisplay {
            solution: cache,
            transform,
        });
        self.uv_symmetry = controls.symmetry;
        Ok(())
    }

    pub(crate) fn restore_relax_display(&mut self, display: Option<RelaxDisplay>) {
        self.session.relax_preview = display;
        if let Some(live) = self
            .session
            .live
            .as_ref()
            .filter(|l| l.tool == Tool::UvRelax)
        {
            self.uv_symmetry = live.params.relax_session.symmetry;
        }
    }

    /// Bounds of the relaxed area before its handle transform.
    pub fn relax_transform_bounds(&self) -> Option<(DVec2, DVec2)> {
        let live = self.session.live.as_ref()?;
        if live.tool != Tool::UvRelax || !live.params.relax_session.show_handles {
            return None;
        }
        self.session
            .relax_preview
            .as_ref()?
            .solution
            .plan
            .as_ref()?
            .bounds
    }

    pub fn relax_display_transform(&self) -> BoxTransform {
        self.session.relax_preview.as_ref().map_or(
            BoxTransform {
                pivot: Some(RELAX_PIVOT),
                ..Default::default()
            },
            |display| display.transform,
        )
    }
}

fn rebase_pins(start: &Mesh, end: &Mesh, map: &str, pins: &[UvPin]) -> Vec<UvPin> {
    if pins.is_empty() {
        return Vec::new();
    }
    let (Some(before), Some(after)) = (start.uv_maps.get(map), end.uv_maps.get(map)) else {
        return Vec::new();
    };
    let mut by_position = std::collections::HashMap::new();
    for (f, face) in start.faces.iter().enumerate() {
        let (Some(before), Some(after)) = (before.get(f), after.get(f)) else {
            continue;
        };
        for ((&point, &at), &to) in face.vertices.iter().zip(before).zip(after) {
            if let (Some(at), Some(to)) = (at, to) {
                by_position.entry((point, key(at))).or_insert(to);
            }
        }
    }
    pins.iter()
        .filter_map(|pin| {
            let &at = by_position.get(&(pin.point, key(pin.at)))?;
            Some(UvPin { at, to: at, ..*pin })
        })
        .collect()
}

impl RelaxPreview {
    fn solve(
        scene: &Scene,
        p: &Parameters,
        falloff: Option<ActiveFalloff>,
        needs_plan: bool,
    ) -> Result<Self> {
        let item = scene.active().ok_or("Select a mesh")?;
        let weights = falloff
            .as_ref()
            .map(|f| f.weights(scene, item.id))
            .transpose()?;
        let solved = relax_mesh(scene, &p.uv_relax, weights.as_deref())?;
        let solved = MeshSlot::from(solved);
        solved.validate()?;
        let mut preview = Self {
            base: scene.clone(),
            options: p.uv_relax.clone(),
            falloff,
            symmetry: p.relax_session.symmetry,
            solved,
            plan: None,
        };
        if needs_plan {
            preview.prepare_transform();
        }
        Ok(preview)
    }

    fn prepare_transform(&mut self) {
        self.plan = TransformPlan::build(&self.base, &self.solved, &self.options, self.symmetry);
    }

    fn edited_mesh(&self, transform: BoxTransform, moved: bool) -> Result<MeshSlot> {
        let Some(plan) = &self.plan else {
            return Ok(self.solved.clone());
        };
        let Some((lo, hi)) = plan.bounds else {
            return Ok(self.solved.clone());
        };
        let positions: Vec<_> = plan
            .positions
            .iter()
            .map(|&q| if moved { transform.apply(q, lo, hi) } else { q })
            .collect();
        if positions.iter().any(|p| !p.is_finite()) {
            return Err("Relax's transform produces non-finite UVs".into());
        }
        let mut out = (*self.solved).clone();
        let rows = out.uv_maps.get_mut(&plan.map).expect("planned map");
        for &(f, c, i) in &plan.corners {
            rows[f][c] = Some(positions[i]);
        }
        out.attributes = plan.attributes.clone();
        // The source is validated. The plan changes only existing UV
        // coordinates. The cached attributes already split owners whose
        // uses can diverge, so no topology needs checking during a drag.
        let mesh = MeshSlot::from(out);
        mesh.shared().record_checked();
        Ok(mesh)
    }
}

impl TransformPlan {
    fn build(
        scene: &Scene,
        solved: &Mesh,
        options: &RelaxOptions,
        symmetry: UvSymmetry,
    ) -> Option<Self> {
        let item = scene.active()?;
        let mesh = &item.mesh;
        let map = map_name(mesh, options);
        let rows = mesh.uv_maps.get(&map)?;
        let hidden = crate::Protection::of(mesh, &item.elements).map(|p| p.face_hidden);
        let used: Vec<_> = mesh
            .faces
            .iter()
            .zip(rows)
            .enumerate()
            .map(|(f, (face, row))| {
                !hidden.as_ref().is_some_and(|h| h[f])
                    && !mesh.is_polyline(f)
                    && row.len() == face.vertices.len()
                    && row.iter().all(Option::is_some)
            })
            .collect();
        let layout = layout(mesh, rows, &used);
        let mut held = vec![false; layout.islands];
        if !options.ignore_edge_selection && scene.selection.mode == Mode::Edge {
            for corners in layout.corners.iter().filter(|c| !c.is_empty()) {
                let edges = corners.iter().zip(corners.iter().cycle().skip(1));
                if edges.into_iter().any(|(&a, &b)| {
                    let edge = super::edge_key(layout.point[a], layout.point[b]);
                    scene.selection.edges.contains(&edge)
                        || scene.selection.edges.contains(&(edge.1, edge.0))
                }) {
                    held[layout.island[corners[0]]] = true;
                }
            }
        }
        let solved_rows = &solved.uv_maps[&map];
        let mut positions = Vec::new();
        let mut corners = Vec::new();
        let mut start = Vec::new();
        let mut ids = vec![None; layout.uv.len()];
        for (f, row) in layout.corners.iter().enumerate() {
            for (c, &i) in row.iter().enumerate() {
                if held[layout.island[i]] {
                    continue;
                }
                let id = *ids[i].get_or_insert_with(|| {
                    let id = positions.len();
                    positions.push(solved_rows[f][c].expect("relaxed UV"));
                    start.push(layout.uv[i]);
                    id
                });
                corners.push((f, c, id));
            }
        }
        // UVT-22: the active Relax field uses the same setting and
        // partner matching as the shared UV Symmetry layer.
        if symmetry.axis.is_some() && options.iterations > 0 {
            let start: Vec<_> = start.iter().map(|p| p.extend(0.)).collect();
            let mut mirrored: Vec<_> = positions.iter().map(|p| p.extend(0.)).collect();
            mirror_edit(&start, &mut mirrored, &symmetry);
            positions = mirrored.into_iter().map(|p| p.truncate()).collect();
        }
        let bounds = positions.first().map(|&first| {
            positions
                .iter()
                .fold((first, first), |(lo, hi), &q| (lo.min(q), hi.max(q)))
        });
        let attributes = plan_attributes(solved, &map, &corners);
        Some(Self {
            map,
            corners,
            positions,
            attributes,
            bounds,
        })
    }
}

// UV-Q13 (provisional): apply the same affine transform to the relaxed
// area. A corner owner shared with an untouched face must be split once,
// before dragging, so both uses can retain independent UVs.
fn plan_attributes(
    mesh: &Mesh,
    map: &str,
    corners: &[(usize, usize, usize)],
) -> crate::Shared<crate::MeshAttributes> {
    let mut attrs = mesh.attributes.clone();
    if attrs.point_uvs.contains_key(map) {
        attrs.point_uvs.remove(map);
    }
    if attrs.uv_records.contains_key(map) {
        let rows = attrs.uv_records.get_mut(map).unwrap();
        let mut planned = corners.iter().peekable();
        let mut owners = std::collections::HashMap::new();
        for (face, row) in rows.iter_mut().enumerate() {
            for (corner, owner) in row.iter_mut().enumerate() {
                let position = planned
                    .next_if(|&&(f, c, _)| (f, c) == (face, corner))
                    .map(|&(_, _, i)| i);
                if let Some(owner) = owner {
                    let next = owners.len() as u32;
                    *owner = *owners.entry((*owner, position)).or_insert(next);
                }
            }
        }
    }
    attrs
}
