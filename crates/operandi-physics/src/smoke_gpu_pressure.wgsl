// The smoke's pressure solve on the graphics card (stage 9;
// smoke_gpu_pressure.rs): conjugate gradients preconditioned with the
// same multigrid V-cycle as smoke_multigrid.rs (aggregation coarsening,
// red-black Gauss-Seidel), all in f32. The host builds the hierarchy and
// sends each level's rows; it reads back two numbers per iteration to know
// when to stop.
//
// Two groups of kernels share this module: the multigrid ones (group
// layout "level": one level and the next coarser) and the CG ones (layout
// "cg": the fine level's vectors and the scalars). Sums go through
// fixed-size workgroup trees in a fixed order, so the same input gives the
// same bits.

const GROUP: u32 = 256u;
const ROW: u32 = 65535u;

struct Params {
    // This level's voxels; w: how many.
    n: vec4<u32>,
    // The next coarser level's voxels; w: how many.
    nc: vec4<u32>,
    // x: the colour of a sweep (0 or 1).
    extra: vec4<u32>,
};

fn index(id: vec3<u32>) -> u32 {
    return id.x + id.y * ROW * GROUP;
}

fn ijk_of(c: u32, n: vec3<u32>) -> vec3<u32> {
    return vec3<u32>(c % n.x, (c / n.x) % n.y, c / (n.x * n.y));
}

// ---- multigrid: one level ----

@group(0) @binding(0) var<uniform> lp: Params;
@group(0) @binding(1) var<storage, read> rows: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> x: array<f32>;
@group(0) @binding(3) var<storage, read_write> b: array<f32>;
@group(0) @binding(4) var<storage, read_write> r: array<f32>;
@group(0) @binding(5) var<storage, read_write> xc: array<f32>;
@group(0) @binding(6) var<storage, read_write> bc: array<f32>;

// Σ weight × x[neighbour] over the six links of voxel `c`.
fn neighbours(c: u32, ijk: vec3<u32>, n: vec3<u32>) -> f32 {
    let sy = n.x;
    let sz = n.x * n.y;
    let row = rows[c];
    var sum = 0.0;
    if (ijk.x > 0u) { sum += rows[c - 1u].y * x[c - 1u]; }
    if (ijk.x + 1u < n.x) { sum += row.y * x[c + 1u]; }
    if (ijk.y > 0u) { sum += rows[c - sy].z * x[c - sy]; }
    if (ijk.y + 1u < n.y) { sum += row.z * x[c + sy]; }
    if (ijk.z > 0u) { sum += rows[c - sz].w * x[c - sz]; }
    if (ijk.z + 1u < n.z) { sum += row.w * x[c + sz]; }
    return sum;
}

@compute @workgroup_size(256)
fn zero_x(@builtin(global_invocation_id) id: vec3<u32>) {
    let c = index(id);
    if (c >= lp.n.w) { return; }
    x[c] = 0.0;
}

// One Gauss-Seidel pass over the voxels of one colour: they only read
// the other colour, so all of them can be worked at once.
@compute @workgroup_size(256)
fn sweep(@builtin(global_invocation_id) id: vec3<u32>) {
    let c = index(id);
    if (c >= lp.n.w) { return; }
    let n = lp.n.xyz;
    let ijk = ijk_of(c, n);
    if ((ijk.x + ijk.y + ijk.z) % 2u != lp.extra.x) { return; }
    let d = rows[c].x;
    if (d > 0.0) {
        x[c] = (b[c] + neighbours(c, ijk, n)) / d;
    }
}

@compute @workgroup_size(256)
fn residual(@builtin(global_invocation_id) id: vec3<u32>) {
    let c = index(id);
    if (c >= lp.n.w) { return; }
    let n = lp.n.xyz;
    let d = rows[c].x;
    if (d > 0.0) {
        r[c] = b[c] - d * x[c] + neighbours(c, ijk_of(c, n), n);
    } else {
        r[c] = 0.0;
    }
}

// Each coarse voxel: the sum of its children's residuals.
@compute @workgroup_size(256)
fn restrict_down(@builtin(global_invocation_id) id: vec3<u32>) {
    let cc = index(id);
    if (cc >= lp.nc.w) { return; }
    let n = lp.n.xyz;
    let I = ijk_of(cc, lp.nc.xyz);
    var sum = 0.0;
    for (var dz = 0u; dz < 2u; dz++) {
        for (var dy = 0u; dy < 2u; dy++) {
            for (var dx = 0u; dx < 2u; dx++) {
                let f = 2u * I + vec3<u32>(dx, dy, dz);
                if (f.x < n.x && f.y < n.y && f.z < n.z) {
                    sum += r[f.x + n.x * (f.y + n.y * f.z)];
                }
            }
        }
    }
    bc[cc] = sum;
}

// Each fine voxel with an unknown gets its parent's correction.
@compute @workgroup_size(256)
fn prolong(@builtin(global_invocation_id) id: vec3<u32>) {
    let c = index(id);
    if (c >= lp.n.w) { return; }
    if (rows[c].x > 0.0) {
        let f = ijk_of(c, lp.n.xyz);
        let nc = lp.nc.xyz;
        let p = f / 2u;
        x[c] = x[c] + xc[p.x + nc.x * (p.y + nc.y * p.z)];
    }
}

// ---- conjugate gradients on the fine level ----

@group(0) @binding(0) var<uniform> cp: Params;
@group(0) @binding(1) var<storage, read> fine: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> sol: array<f32>;
@group(0) @binding(3) var<storage, read_write> res: array<f32>;
@group(0) @binding(4) var<storage, read_write> z: array<f32>;
@group(0) @binding(5) var<storage, read_write> s: array<f32>;
@group(0) @binding(6) var<storage, read_write> az: array<f32>;
@group(0) @binding(7) var<storage, read_write> partial: array<f32>;
// 0 sigma, 1 the next sigma, 2 curvature, 3 the largest residual.
@group(0) @binding(8) var<storage, read_write> scalars: array<f32>;

var<workgroup> tree: array<f32, 256>;

// `az = A s`.
@compute @workgroup_size(256)
fn matvec(@builtin(global_invocation_id) id: vec3<u32>) {
    let c = index(id);
    if (c >= cp.n.w) { return; }
    let n = cp.n.xyz;
    let row = fine[c];
    if (row.x <= 0.0) {
        az[c] = 0.0;
        return;
    }
    let ijk = ijk_of(c, n);
    let sy = n.x;
    let sz = n.x * n.y;
    var sum = row.x * s[c];
    if (ijk.x > 0u) { sum -= fine[c - 1u].y * s[c - 1u]; }
    if (ijk.x + 1u < n.x) { sum -= row.y * s[c + 1u]; }
    if (ijk.y > 0u) { sum -= fine[c - sy].z * s[c - sy]; }
    if (ijk.y + 1u < n.y) { sum -= row.z * s[c + sy]; }
    if (ijk.z > 0u) { sum -= fine[c - sz].w * s[c - sz]; }
    if (ijk.z + 1u < n.z) { sum -= row.w * s[c + sz]; }
    az[c] = sum;
}

// Adds up (or takes the largest of) a workgroup's values in a fixed tree.
fn reduce_tree(t: u32, value: f32, largest: bool) -> f32 {
    tree[t] = value;
    workgroupBarrier();
    for (var step = GROUP / 2u; step > 0u; step = step / 2u) {
        if (t < step) {
            if (largest) {
                tree[t] = max(tree[t], tree[t + step]);
            } else {
                tree[t] = tree[t] + tree[t + step];
            }
        }
        workgroupBarrier();
    }
    return tree[0];
}

fn group_index(wid: vec3<u32>) -> u32 {
    return wid.x + wid.y * ROW;
}

@compute @workgroup_size(256)
fn partial_zr(@builtin(global_invocation_id) id: vec3<u32>, @builtin(local_invocation_index) t: u32, @builtin(workgroup_id) wid: vec3<u32>) {
    let c = index(id);
    var v = 0.0;
    if (c < cp.n.w) { v = z[c] * res[c]; }
    let sum = reduce_tree(t, v, false);
    if (t == 0u) { partial[group_index(wid)] = sum; }
}

@compute @workgroup_size(256)
fn partial_curvature(@builtin(global_invocation_id) id: vec3<u32>, @builtin(local_invocation_index) t: u32, @builtin(workgroup_id) wid: vec3<u32>) {
    let c = index(id);
    var v = 0.0;
    if (c < cp.n.w) { v = az[c] * s[c]; }
    let sum = reduce_tree(t, v, false);
    if (t == 0u) { partial[group_index(wid)] = sum; }
}

@compute @workgroup_size(256)
fn partial_largest(@builtin(global_invocation_id) id: vec3<u32>, @builtin(local_invocation_index) t: u32, @builtin(workgroup_id) wid: vec3<u32>) {
    let c = index(id);
    var v = 0.0;
    if (c < cp.n.w) { v = abs(res[c]); }
    let m = reduce_tree(t, v, true);
    if (t == 0u) { partial[group_index(wid)] = m; }
}

// One workgroup folds the partials (`cp.nc.w` of them) into
// `scalars[cp.extra.x]`; `cp.extra.y` = 1 takes the largest.
@compute @workgroup_size(256)
fn finish(@builtin(local_invocation_index) t: u32) {
    let largest = cp.extra.y == 1u;
    var v = 0.0;
    for (var k = t; k < cp.nc.w; k += GROUP) {
        if (largest) { v = max(v, partial[k]); } else { v += partial[k]; }
    }
    let total = reduce_tree(t, v, largest);
    if (t == 0u) { scalars[cp.extra.x] = total; }
}

// sol += α s, res -= α az with α = sigma / curvature.
@compute @workgroup_size(256)
fn step_solution(@builtin(global_invocation_id) id: vec3<u32>) {
    let c = index(id);
    if (c >= cp.n.w) { return; }
    let curvature = scalars[2];
    if (curvature <= 0.0) { return; }
    let alpha = scalars[0] / curvature;
    sol[c] += alpha * s[c];
    res[c] -= alpha * az[c];
}

// s = z + β s with β = next sigma / sigma (β = 0 at the start).
@compute @workgroup_size(256)
fn step_direction(@builtin(global_invocation_id) id: vec3<u32>) {
    let c = index(id);
    if (c >= cp.n.w) { return; }
    var beta = 0.0;
    if (cp.extra.z == 0u && scalars[0] != 0.0) { beta = scalars[1] / scalars[0]; }
    s[c] = z[c] + beta * s[c];
}

// sigma = next sigma, once every voxel has its new direction.
@compute @workgroup_size(1)
fn advance() {
    scalars[0] = scalars[1];
}
