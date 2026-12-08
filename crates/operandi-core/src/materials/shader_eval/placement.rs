//! Where a texture lands on a polygon: contexts, placements and projections.
use super::*;

/// The polygon a surface is evaluated for.
#[derive(Clone, Debug, PartialEq)]
pub struct Context<'a> {
    pub item: u64,
    /// The item and every item group above it.
    pub ancestors: &'a [u64],
    pub material: &'a str,
    pub part: Option<&'a str>,
    /// Every selection set the polygon is in (G-01).
    pub sets: &'a [&'a str],
    /// The Texture Locators as seen from this item
    /// (`Scene::locator_frames`). A layer whose locator isn't here renders
    /// as UV Map with repeat 1.
    pub locators: &'a [LocatorFrame],
}

/// Where a texture layer lands on the surface (texture_locator.rs).
#[derive(Clone, Debug, PartialEq)]
pub enum Placement {
    /// Solid: a 3D locator-space point. Images show nothing; procedurals
    /// read the point, their 2D patterns in the plane perpendicular to
    /// `axis` (the Projection Axis).
    Solid { point: Expr, axis: u8 },
    /// One 2D coordinate vector (Planar, Cylindrical, Spherical, UV Map):
    /// `image` for images (centred, repeated; tiled per axis), `procedural`
    /// for procedurals (depth 0, no repeat or tiling).
    Coords {
        image: Expr,
        procedural: Expr,
        tiling: [Tiling; 2],
    },
    /// Several planar faces mixed by weights (Cubic, Box, Triplanar).
    Faces {
        faces: Vec<Face>,
        tiling: [Tiling; 2],
    },
}

/// How one face reads an image: vector, extension, weight and Reset
/// coverage.
type FaceLookup = (Expr, Tiling, Expr, Option<Expr>);

/// One face of a Cubic, Box or Triplanar projection.
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub image: Expr,
    pub procedural: Expr,
    pub weight: Expr,
}

/// A 4×4 matrix's top three rows, row-major.
pub(super) fn rows3x4(m: &glam::DMat4) -> [f64; 12] {
    let mut out = [0.; 12];
    for r in 0..3 {
        out[r * 4..r * 4 + 4].copy_from_slice(&m.row(r).to_array());
    }
    out
}
fn rows3x3(m: &glam::DMat3) -> [f64; 9] {
    let mut out = [0.; 9];
    for r in 0..3 {
        out[r * 3..r * 3 + 3].copy_from_slice(&m.row(r).to_array());
    }
    out
}

fn planar_expr(of: &Expr, axis: u8, mirror: u8, centre: f64, repeat: [f64; 2]) -> Expr {
    Expr::Planar {
        of: Box::new(of.clone()),
        axis,
        centre,
        repeat,
        mirror,
    }
}

impl Placement {
    /// A layer's placement for this context.
    pub fn of(t: &TextureLayer, ctx: &Context) -> Placement {
        use crate::shader_tree::Projection as P;
        let Some(frame) = t
            .locator
            .and_then(|id| ctx.locators.iter().find(|f| f.id == id))
        else {
            let uv = Expr::mesh_uv(None, [1., 1.], 0.);
            return Placement::Coords {
                image: uv.clone(),
                procedural: uv,
                tiling: [Tiling::Repeat; 2],
            };
        };
        let l = &frame.settings;
        let axis = l.axis.min(2);
        let locator = Expr::Locator(Box::new(rows3x4(&frame.world_to_locator)));
        let normal = || Expr::Normal(Box::new(rows3x3(&frame.normal_to_locator)));
        let faces = |of: &Expr, n: Expr, list: &[(u8, u8, u8)], kind: FaceKind| Placement::Faces {
            faces: list
                .iter()
                .map(|&(axis, mirror, face)| Face {
                    image: planar_expr(of, axis, mirror, 0.5, l.repeat),
                    procedural: planar_expr(of, axis, mirror, 0., [1., 1.]),
                    weight: Expr::FaceWeight {
                        normal: Box::new(n.clone()),
                        face,
                        kind,
                    },
                })
                .collect(),
            tiling: l.tiling,
        };
        match l.rendered_projection() {
            P::Solid => Placement::Solid {
                point: locator,
                axis,
            },
            P::Planar => {
                let mut image = planar_expr(&locator, axis, 0, 0.5, l.repeat);
                let mut procedural = planar_expr(&locator, axis, 0, 0., [1., 1.]);
                use crate::texture_locator::FrontCulling as C;
                let flip = match l.front_culling {
                    C::FlipBackfacing => 3,
                    C::FlipUBackfacing => 1,
                    C::FlipVBackfacing => 2,
                    C::ProjectThrough | C::CullBackfacing => 0,
                };
                if flip != 0 {
                    // Back faces read the projection mirrored.
                    let back = Expr::one_minus(Expr::Facing(Box::new(normal()), axis));
                    image = Expr::mix(
                        Mix::Blend,
                        back.clone(),
                        image,
                        planar_expr(&locator, axis, flip, 0.5, l.repeat),
                    );
                    procedural = Expr::mix(
                        Mix::Blend,
                        back,
                        procedural,
                        planar_expr(&locator, axis, flip, 0., [1., 1.]),
                    );
                }
                Placement::Coords {
                    image,
                    procedural,
                    tiling: l.tiling,
                }
            }
            p @ (P::Cylindrical | P::Spherical) => {
                let wrap = |centre, repeat| Expr::Wrap {
                    of: Box::new(locator.clone()),
                    axis,
                    spherical: p == P::Spherical,
                    centre,
                    repeat,
                };
                Placement::Coords {
                    image: wrap(0.5, l.repeat),
                    procedural: wrap(0., [1., 1.]),
                    tiling: l.tiling,
                }
            }
            P::Cubic => faces(
                &locator,
                normal(),
                &[(0, 0, 0), (1, 0, 1), (2, 0, 2)],
                FaceKind::Dominant,
            ),
            P::Triplanar => faces(
                &locator,
                normal(),
                &[(0, 0, 0), (1, 0, 1), (2, 0, 2)],
                FaceKind::Power(l.triplanar_exponent()),
            ),
            P::Box => {
                // World aligned: the locator's position and Size only; each
                // negative face mirrors u so it reads right way round.
                let boxed = Expr::Locator(Box::new(rows3x4(&frame.world_to_box)));
                let n = Expr::Normal(Box::new(rows3x3(&frame.normal_to_space)));
                faces(
                    &boxed,
                    n,
                    &[
                        (0, 0, 0),
                        (1, 0, 1),
                        (2, 0, 2),
                        (0, 1, 3),
                        (1, 1, 4),
                        (2, 1, 5),
                    ],
                    FaceKind::Signed,
                )
            }
            P::LightProbe => Placement::Coords {
                image: Expr::Probe {
                    of: Box::new(locator.clone()),
                    axis,
                    repeat: l.repeat,
                },
                procedural: Expr::Probe {
                    of: Box::new(locator),
                    axis,
                    repeat: [1., 1.],
                },
                tiling: l.tiling,
            },
            P::Front if frame.front.is_some() => {
                // (u·w, v·w, w) / w, then Planar Z keeps (u, v) × repeat.
                let m = frame.front.as_ref().map_or([0.; 12], rows3x4);
                let h = Expr::Locator(Box::new(m));
                let uvw = Expr::mix(
                    Mix::Divide,
                    Expr::scalar(1.),
                    h.clone(),
                    Expr::channel(h, 2),
                );
                Placement::Coords {
                    image: planar_expr(&uvw, 2, 0, 0., l.repeat),
                    procedural: planar_expr(&uvw, 2, 0, 0., [1., 1.]),
                    tiling: l.tiling,
                }
            }
            P::ImplicitUv => {
                let map = Some(crate::texture_locator::IMPLICIT_UV_MAP.to_owned());
                Placement::Coords {
                    image: Expr::mesh_uv(map.clone(), l.repeat, l.uv_rotation),
                    procedural: Expr::mesh_uv(map, l.repeat, 0.),
                    tiling: l.tiling,
                }
            }
            // UV Map, and Front without a usable camera.
            _ => Placement::Coords {
                image: Expr::mesh_uv(l.uv_map.clone(), l.repeat, l.uv_rotation),
                procedural: Expr::mesh_uv(l.uv_map.clone(), l.repeat, 0.),
                tiling: l.tiling,
            },
        }
    }
    /// The coordinates a procedural texture reads (the first face's for
    /// Cubic, Box and Triplanar).
    pub fn procedural_vector(&self) -> Expr {
        self.procedural_coords()
            .into_iter()
            .next()
            .map(|(v, _, _)| v)
            .unwrap_or(Expr::scalar(0.))
    }
    /// What a procedural reads: (vector, the axis 2D patterns are
    /// perpendicular to, weight) per face. Solid gives L with the
    /// Projection Axis; the flat projections give depth-0 vectors (axis Z).
    /// Tiling and UV Rotation don't apply to procedurals.
    pub fn procedural_coords(&self) -> Vec<(Expr, u8, Expr)> {
        match self {
            Placement::Solid { point, axis } => vec![(point.clone(), *axis, Expr::scalar(1.))],
            Placement::Coords { procedural, .. } => vec![(procedural.clone(), 2, Expr::scalar(1.))],
            Placement::Faces { faces, .. } => faces
                .iter()
                .map(|f| (f.procedural.clone(), 2, f.weight.clone()))
                .collect(),
        }
    }
    /// How an image is read here: per face its vector, extension, weight
    /// and Reset coverage. `None` for Solid.
    pub(super) fn image_lookups(&self) -> Option<Vec<FaceLookup>> {
        let (list, tiling): (Vec<(Expr, Expr)>, [Tiling; 2]) = match self {
            Placement::Solid { .. } => return None,
            Placement::Coords { image, tiling, .. } => {
                (vec![(image.clone(), Expr::scalar(1.))], *tiling)
            }
            Placement::Faces { faces, tiling } => (
                faces
                    .iter()
                    .map(|f| (f.image.clone(), f.weight.clone()))
                    .collect(),
                *tiling,
            ),
        };
        let clip = tiling.map(|t| t == Tiling::Reset);
        Some(
            list.into_iter()
                .map(|(vector, weight)| {
                    let reset = clip
                        .contains(&true)
                        .then(|| Expr::Inside(Box::new(vector.clone()), clip));
                    // One mode on both axes is the image's own extension;
                    // mixed modes tile the vector first (Reset clips, so
                    // the image clips too).
                    let (vector, ext) = if tiling[0] == tiling[1] {
                        (vector, tiling[0])
                    } else {
                        let ext = if clip.contains(&true) {
                            Tiling::Reset
                        } else {
                            Tiling::Edge
                        };
                        (Expr::Tile(Box::new(vector), tiling), ext)
                    };
                    (vector, ext, weight, reset)
                })
                .collect(),
        )
    }
}

/// The locator's coverage besides the pattern: Falloff, and Front
/// Culling's Cull Backfacing (Planar). `None` when neither applies.
pub(super) fn locator_mask(t: &TextureLayer, ctx: &Context) -> Option<Expr> {
    let frame = t
        .locator
        .and_then(|id| ctx.locators.iter().find(|f| f.id == id))?;
    let l = &frame.settings;
    let locator = || Expr::Locator(Box::new(rows3x4(&frame.world_to_locator)));
    let mut mask: Option<Expr> = None;
    if falloff_on(l.falloff_type, l.falloff) {
        mask = Some(Expr::Falloff {
            of: Box::new(locator()),
            kind: l.falloff_type,
            amount: l.falloff,
        });
    }
    if l.front_culling == crate::texture_locator::FrontCulling::CullBackfacing
        && l.rendered_projection() == crate::shader_tree::Projection::Planar
    {
        let facing = Expr::Facing(
            Box::new(Expr::Normal(Box::new(rows3x3(&frame.normal_to_locator)))),
            l.axis.min(2),
        );
        mask = Some(match mask {
            Some(m) => Expr::times(m, facing),
            None => facing,
        });
    }
    mask
}

/// Σ weight × value, folding a single full-weight term to the value.
pub(super) fn weighted_sum(terms: Vec<(Expr, Expr)>) -> Expr {
    let mut out: Option<Expr> = None;
    for (weight, value) in terms {
        let term = Expr::times(weight, value);
        out = Some(match out {
            Some(acc) => Expr::plus(acc, term),
            None => term,
        });
    }
    out.unwrap_or(Expr::scalar(0.))
}
