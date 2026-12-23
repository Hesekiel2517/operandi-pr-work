//! The liquid's pressure solve on the graphics card (stage 10), when
//! Compute is GPU.
//!
//! The CPU builds the liquid's pressure system as before
//! (`flip_pressure.rs`: ghost-fluid surface, partly open faces, surface
//! tension, volume correction). For the card it is laid out over the
//! whole box as the smoke's is, one row per voxel (its diagonal and its
//! weights to the next voxel along x, y and z, zero in the air), and the
//! smoke's multigrid-preconditioned conjugate gradients solve it there
//! (`smoke_multigrid.rs`, `smoke_gpu_pressure.rs`). Aggregation multigrid
//! takes the partly open faces' fractional weights and the surface's
//! large ghost-fluid diagonals as they come: they are all in the fine
//! matrix. The card works in f32; the result is within the solve's
//! tolerance of the CPU's MIC(0) one and the same twice on the same
//! machine.
//!
//! Bodies the liquid pushes (`flip_couple.rs`) add a low-rank term per
//! body that this matrix doesn't hold, so with any of them the CPU solves.
//!
//! [`box_rows`] needs no card: a CPU multigrid solve can take the same
//! rows.

/// The box-wide rows of a liquid pressure system: per voxel its diagonal
/// (zero without an unknown) and its weights to the next voxel along x,
/// y and z (`-A(c, c + axis)`, zero for no link), as
/// [`crate::smoke_multigrid::Multigrid::new`] takes them.
#[cfg_attr(not(feature = "gpu"), allow(dead_code))]
pub(crate) fn box_rows(diag: &[f64], link: &[[f64; 3]]) -> Vec<[f32; 4]> {
    diag.iter()
        .zip(link)
        .map(|(&d, l)| [d as f32, l[0] as f32, l[1] as f32, l[2] as f32])
        .collect()
}

/// Solves the system of `rows` over a box of `n` voxels for the
/// box-wide right-hand side `rhs` (zero where there is no unknown) on the
/// card: the pressure per voxel and the iterations taken, or `None` when
/// the card can't (the CPU then solves).
#[cfg(feature = "gpu")]
pub(crate) fn solve_on_card(
    card: &crate::smoke_gpu::SmokeGpu,
    n: [usize; 3],
    rows: Vec<[f32; 4]>,
    rhs: &[f64],
    iterations: u32,
    tolerance: f64,
) -> Option<(Vec<f64>, u32)> {
    let mg = crate::smoke_multigrid::Multigrid::new(n, rows);
    let (p, taken) = card.solve_pressure(&mg, rhs, iterations, tolerance)?;
    p.iter().all(|v| v.is_finite()).then_some((p, taken))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_keep_the_diagonal_then_the_three_links() {
        let rows = box_rows(&[3.0, 0.0], &[[0.5, 0.25, 1.0], [0.0; 3]]);
        assert_eq!(rows, vec![[3.0, 0.5, 0.25, 1.0], [0.0; 4]]);
    }
}
