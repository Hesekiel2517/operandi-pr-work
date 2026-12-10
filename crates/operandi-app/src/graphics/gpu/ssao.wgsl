// Reconstruct eye-relative positions from the opaque viewport depth buffer.
// The view axes are +right, +up, +forward, in scene metres.
struct Params {
    projection: vec4<f32>,
    tuning: vec4<f32>, // orthographic depth offset, radius, intensity, blur radius
    curvature: vec4<f32>, // curvature strength, smooth normals mode, sample shift (x/y)
};
@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var depth: {depth_type};
@group(0) @binding(2) var opaque: {color_type};
@group(0) @binding(3) var occlusion: texture_2d<f32>;

@vertex fn fullscreen(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4<f32> {
    let xy = vec2<f32>(f32((vertex << 1u) & 2u), f32(vertex & 2u));
    return vec4<f32>(xy * 2.0 - 1.0, 0.0, 1.0);
}

fn inside(p: vec2<i32>) -> bool {
    return all(p >= vec2<i32>(0)) && all(p < vec2<i32>(textureDimensions(depth)));
}

fn view_z(d: f32) -> f32 {
    let scale = params.projection.w;
    if params.projection.z > 0.5 { return scale / max(1.0 - d, 1e-7); }
    return d * scale - params.tuning.x;
}

fn view_position(p: vec2<i32>, z: f32) -> vec3<f32> {
    let uv = (vec2<f32>(p) + 0.5) / vec2<f32>(textureDimensions(depth));
    let xy = (uv * 2.0 - 1.0) * vec2<f32>(1.0, -1.0);
    let w = select(1.0, z, params.projection.z > 0.5);
    return vec3<f32>((xy - params.curvature.zw) * w / params.projection.xy, z);
}

fn nearest_depth(p: vec2<i32>) -> f32 {
    if !inside(p) { return 1.0; }
    var d = 1.0;
    for (var sample = 0; sample < {samples}; sample++) {
        let z = textureLoad(depth, p, sample);
        // A backdrop claimed in front of the meshes writes zero depth.
        if z > 0.0 { d = min(d, z); }
    }
    return d;
}

// Pick the neighbouring slope on the same side of each depth break.
fn tangent(p: vec2<i32>, center: vec3<f32>, axis: vec2<i32>) -> vec3<f32> {
    let a = nearest_depth(p - axis);
    let b = nearest_depth(p + axis);
    let za = view_z(a);
    let zb = view_z(b);
    if a < 1.0 && (b >= 1.0 || abs(za - center.z) < abs(zb - center.z)) {
        return center - view_position(p - axis, za);
    }
    return view_position(p + axis, select(center.z, zb, b < 1.0)) - center;
}

// A fixed spiral keeps cost independent of projected radius. The small
// screen-space rotation breaks up bands without needing a noise texture.
const TAPS: u32 = 24u;
// A 137.5 degree turn (the golden angle) between taps.
const SPIRAL_TURN: mat2x2<f32> = mat2x2<f32>(
    vec2<f32>(-0.737369, 0.675490), vec2<f32>(-0.675490, -0.737369));
const CONTACT_GAIN: f32 = 4.0;
const BLUR_DEPTH_SHARE: f32 = 0.2;
const BLUR_NEIGHBOR_WEIGHT: f32 = 0.5;
const GRAZING_BIAS: f32 = 0.08;
fn gather_occlusion(p: vec2<i32>, center: vec3<f32>, position: vec2<f32>) -> f32 {
    let normal = normalize(cross(tangent(p, center, vec2<i32>(1, 0)),
                                 tangent(p, center, vec2<i32>(0, 1))));
    let radius = params.tuning.y;
    let w = select(1.0, center.z, params.projection.z > 0.5);
    let extent = vec2<f32>(textureDimensions(depth));
    let pixel_radius = min(radius * params.projection.xy * extent / (2.0 * w), extent);
    let rotation = 6.2831853 * fract(52.9829189 * fract(dot(floor(position),
        vec2<f32>(0.06711056, 0.00583715))));
    var direction = vec2<f32>(cos(rotation), sin(rotation));
    var sum = 0.0;
    for (var i = 0u; i < TAPS; i++) {
        let r = (f32(i) + 0.5) / f32(TAPS);
        let offset = vec2<i32>(round(pixel_radius * r * direction));
        direction = SPIRAL_TURN * direction;
        if all(offset == vec2<i32>(0)) { continue; }
        let q = p + offset;
        let tap = nearest_depth(q);
        if tap >= 1.0 { continue; }
        let delta = view_position(q, view_z(tap)) - center;
        let distance = length(delta);
        if distance > 0.0 && distance < radius {
            let above = clamp(dot(normal, delta) / distance - GRAZING_BIAS, 0.0, 1.0);
            sum += above * (1.0 - distance / radius);
        }
    }
    // A visible contact occupies only part of the sampling disc.
    return clamp(sum * (CONTACT_GAIN / f32(TAPS)), 0.0, 1.0);
}

fn filtered(p: vec2<i32>, z: f32) -> f32 {
    let blur = params.tuning.w;
    let base = textureLoad(occlusion, p, 0).r;
    let depth_range = params.tuning.y * BLUR_DEPTH_SHARE;
    let nearest = view_z(nearest_depth(p));
    // AO is evaluated at the nearest sample. Keep it from leaking across
    // a depth discontinuity onto another surface in the same MSAA pixel.
    if abs(nearest - z) >= depth_range { return 0.0; }
    if blur < 1.0 { return base; }
    var sum = base;
    var total = 1.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            if x == 0 && y == 0 { continue; }
            let q = p + vec2<i32>(vec2<f32>(f32(x), f32(y)) * blur);
            let d = nearest_depth(q);
            if d >= 1.0 { continue; }
            let w = max(0.0, 1.0 - abs(view_z(d) - z) / depth_range) * BLUR_NEIGHBOR_WEIGHT;
            sum += w * textureLoad(occlusion, q, 0).r;
            total += w;
        }
    }
    return sum / total;
}

//{curvature}

// A signed field in an unorm byte, with exact zero after quantization.
const CURVATURE_ZERO: f32 = 128.0;
const CURVATURE_STEPS: f32 = 127.0;

@fragment fn gather(@builtin(position) position: vec4<f32>) -> @location(0) vec2<f32> {
    let p = vec2<i32>(position.xy);
    let d = nearest_depth(p);
    var ao = 0.0;
    var curvature = 0.0;
    if d < 1.0 {
        let z = view_z(d);
        if params.tuning.z > 0.0 {
            ao = gather_occlusion(p, view_position(p, z), position.xy);
        }
        if params.curvature.x > 0.0 {
            curvature = screen_curvature(p, z);
        }
    }
    return vec2<f32>(ao, (curvature * CURVATURE_STEPS + CURVATURE_ZERO) / 255.0);
}

@fragment fn composite(@builtin(position) position: vec4<f32>{sample_arg}) -> @location(0) vec4<f32> {
    let p = vec2<i32>(position.xy);
    let src = textureLoad(opaque, p, {sample_index});
    let d = textureLoad(depth, p, {sample_index});
    // The opaque pass uses the first three alpha codes as receiver markers.
    let marker = u32(round(src.a * 255.0));
    if marker > 2u || d <= 0.0 || d >= 1.0 { return src; }
    let z = view_z(d);
    var rgb = src.rgb;
    if marker != 1u && params.tuning.z > 0.0 {
        rgb *= 1.0 - filtered(p, z) * params.tuning.z;
    }
    if marker != 0u && params.curvature.x > 0.0 {
        // The field represents the nearest surface in a multisample pixel.
        let center = view_position(p, z);
        let span = length(view_position(p + vec2<i32>(1, 1), z).xy - center.xy);
        let nearest = view_z(nearest_depth(p));
        let encoded = textureLoad(occlusion, p, 0).g;
        let curve = (round(encoded * 255.0) - CURVATURE_ZERO) / CURVATURE_STEPS;
        let amount = select(0.0, curve * params.curvature.x, abs(nearest - z) <= span);
        let tone = select(vec3<f32>(0.0), vec3<f32>(1.0), amount > 0.0);
        rgb = mix(rgb, tone, abs(amount));
    }
    return vec4<f32>(rgb, 1.0);
}
