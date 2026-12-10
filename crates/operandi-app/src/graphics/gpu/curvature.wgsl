// Baselines in pixels. The narrow one keeps polygon creases crisp. The
// wider normal fit averages adjacent polygons on a smooth form.
const GEOMETRIC_RADIUS: i32 = 3;
const NORMAL_RADIUS: i32 = 6;
const NORMAL_FIT: i32 = 4;
// Depth steps much larger than the sample's projected span are silhouettes.
const MAX_SCREEN_SLOPE: f32 = 3.0;
const GEOMETRIC_GAIN: f32 = 7.0;
const NORMAL_GAIN: f32 = 5.0;

fn curvature_delta(p: vec2<i32>, center: vec3<f32>) -> vec4<f32> {
    let d = nearest_depth(p);
    if d >= 1.0 { return vec4<f32>(0.0); }
    let delta = view_position(p, view_z(d)) - center;
    let span = length(view_position(p, center.z).xy - center.xy);
    if abs(delta.z) > MAX_SCREEN_SLOPE * span {
        return vec4<f32>(0.0);
    }
    return vec4<f32>(delta, 1.0);
}

fn curvature_tangent(p: vec2<i32>, center: vec3<f32>, axis: vec2<i32>) -> vec3<f32> {
    let left = curvature_delta(p - axis, center);
    let right = curvature_delta(p + axis, center);
    return right.xyz - left.xyz;
}

fn curvature_normal(p: vec2<i32>, center: vec3<f32>, radius: i32) -> vec3<f32> {
    let x = curvature_tangent(p, center, vec2<i32>(radius, 0));
    let y = curvature_tangent(p, center, vec2<i32>(0, radius));
    let n = cross(x, y);
    let magnitude = length(n);
    if magnitude == 0.0 { return vec3<f32>(0.0); }
    return n / magnitude;
}

fn curvature_geometric(p: vec2<i32>, center: vec3<f32>, axis: vec2<i32>, n: vec3<f32>) -> f32 {
    let left = curvature_delta(p - axis, center);
    let right = curvature_delta(p + axis, center);
    if left.w * right.w == 0.0 { return 0.0; }
    // A ridge falls below the centre tangent plane and a groove rises above it.
    let sag = -dot(n, left.xyz + right.xyz);
    return sag / (length(left.xyz) + length(right.xyz));
}

fn curvature_normals(p: vec2<i32>, center: vec3<f32>, axis: vec2<i32>) -> f32 {
    let left = curvature_delta(p - axis, center);
    let right = curvature_delta(p + axis, center);
    if left.w * right.w == 0.0 { return 0.0; }
    let n_left = curvature_normal(p - axis, center + left.xyz, NORMAL_FIT);
    let n_right = curvature_normal(p + axis, center + right.xyz, NORMAL_FIT);
    if dot(n_left, n_right) <= 0.0 { return 0.0; }
    return dot(n_right - n_left, normalize(right.xyz - left.xyz));
}

fn screen_curvature(p: vec2<i32>, z: f32) -> f32 {
    let center = view_position(p, z);
    if params.curvature.y > 0.5 {
        let x = curvature_normals(p, center, vec2<i32>(NORMAL_RADIUS, 0));
        let y = curvature_normals(p, center, vec2<i32>(0, NORMAL_RADIUS));
        return clamp((x + y) * NORMAL_GAIN, -1.0, 1.0);
    }
    let normal = curvature_normal(p, center, 1);
    let x = curvature_geometric(p, center, vec2<i32>(GEOMETRIC_RADIUS, 0), normal);
    let y = curvature_geometric(p, center, vec2<i32>(0, GEOMETRIC_RADIUS), normal);
    return clamp((x + y) * GEOMETRIC_GAIN, -1.0, 1.0);
}
